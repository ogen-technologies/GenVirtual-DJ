//! Single JACK client. No SDK or server needed for the offline profile.
//! The client and library live on the owning control thread. After activation
//! JACK alone can access the process context until synchronous deactivation.
#[cfg(test)]
mod bench;
mod diagnostic;
mod ports;
mod routing;
mod watch;
use crate::runtime::{MAX_QUANTUM, Processor};
use anyhow::{Context, Result, bail, ensure};
use diagnostic::{Probe, Timing};
use gv_core::Frame;
use libloading::Library;
pub(crate) use ports::check_ports;
pub use ports::{group, preferred, stereo_pairs};
use routing::Routing;
use serde_json::{Value, json};
use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char, c_int, c_ulong, c_void},
    mem::ManuallyDrop,
    path::Path,
    ptr::{self, null_mut},
    sync::atomic::{
        AtomicBool, AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    },
    time::Instant,
};
use watch::Watch;

type Ptr = *mut c_void;
type Process = unsafe extern "C" fn(u32, Ptr) -> c_int;
type Name = *const c_char;
type Flag = unsafe extern "C" fn(Ptr) -> c_int;
type GetBuffer = unsafe extern "C" fn(Ptr, u32) -> Ptr;
type FrameTime = unsafe extern "C" fn(Ptr) -> u32;
type PortId = unsafe extern "C" fn(Ptr, u32) -> Ptr;
type Change = unsafe extern "C" fn(u32, u32, c_int, Ptr);

macro_rules! api {
    ($($name:ident:$ty:ty),* $(,)?)=>{
        struct Api { $($name:$ty,)* _lib:Library, backend: &'static str }
        impl Api {
            fn load(path: &Path)->Result<Self>{
                // SAFETY: JACK ABI on Linux. Only fixed system paths in
                // production, a trusted fixture in unit tests. Resolution and
                // teardown run on the owner thread. Pointers stay in this Api.
                unsafe {
                    let lib=Library::new(path).context("Bibliothèque JACK introuvable")?;
                    let backend = identify_backend(&lib);
                    Ok(Self{$($name:*lib.get::<$ty>(concat!("jack_",stringify!($name),"\0").as_bytes())?,)* _lib:lib, backend})
                }
            }
        }
    }
}
api! {
    client_open:unsafe extern "C" fn(Name,u32,*mut u32,...)->Ptr,
    client_close: Flag, activate: Flag, deactivate:Flag,
    get_sample_rate:unsafe extern "C" fn(Ptr)->u32,
    get_buffer_size:unsafe extern "C" fn(Ptr)->u32,
    get_ports:unsafe extern "C" fn(Ptr,Name,Name,c_ulong)->*mut Name,
    free:unsafe extern "C" fn(Ptr),
    port_register: unsafe extern "C" fn(Ptr,Name,Name,c_ulong,c_ulong)->Ptr,
    port_connected:Flag,
    port_connected_to:unsafe extern "C" fn(Ptr,Name)->c_int,
    port_by_name:unsafe extern "C" fn(Ptr,Name)->Ptr,
    port_uuid:unsafe extern "C" fn(Ptr)->u64,
    port_by_id:PortId,
    frame_time:FrameTime, last_frame_time:FrameTime,
    port_name:unsafe extern "C" fn(Ptr)->Name,
    port_disconnect:unsafe extern "C" fn(Ptr,Ptr)->c_int,
    connect:unsafe extern "C" fn(Ptr,Name,Name)->c_int,
    port_get_buffer:GetBuffer,
    set_process_callback:unsafe extern "C" fn(Ptr,Process,Ptr)->c_int,
    on_shutdown:unsafe extern "C" fn(Ptr,unsafe extern "C" fn(Ptr),Ptr),
    set_sample_rate_callback:unsafe extern "C" fn(Ptr,Process,Ptr)->c_int,
    set_xrun_callback:unsafe extern "C" fn(Ptr,Flag,Ptr)->c_int,
    set_port_connect_callback:unsafe extern "C" fn(Ptr,Change,Ptr)->c_int,
}
const PIPEWIRE: &str = "PipeWire-JACK";
const NATIVE: &str = "JACK";

fn identify_backend(lib: &Library) -> &'static str {
    // SAFETY: JACK returns an immutable, NUL-terminated version string owned by
    // the library. It is inspected on the loading thread and never retained.
    unsafe {
        if let Ok(version) = lib.get::<unsafe extern "C" fn() -> Name>(b"jack_get_version_string\0")
        {
            let text = version();
            if !text.is_null()
                && CStr::from_ptr(text)
                    .to_bytes()
                    .windows(8)
                    .any(|s| s.eq_ignore_ascii_case(b"pipewire"))
            {
                return PIPEWIRE;
            }
        }
    }
    NATIVE
}

impl Api {
    fn open() -> Result<Self> {
        let native = std::env::var_os("GVDJ_JACK").is_some_and(|s| s == "native");
        #[cfg(test)]
        if let Some(path) = std::env::var_os("GVDJ_MOCK_LIBRARY") {
            let path = Path::new(&path);
            ensure!(
                path.is_absolute(),
                "Le pilote de test exige un chemin absolu"
            );
            let api = Self::load(path)?;
            ensure!(
                !native || api.backend == NATIVE,
                "Pilote JACK natif indisponible"
            );
            return Ok(api);
        }
        // glibc expands the multiarch token. Desktop and terminal launches
        // share this preference without requiring a pw-jack wrapper.
        let preferred = if native {
            "/usr/${LIB}/libjack.so.0"
        } else {
            "/usr/${LIB}/pipewire-0.3/jack/libjack.so.0"
        };
        let api =
            Self::load(Path::new(preferred)).or_else(|_| Self::load(Path::new("libjack.so.0")))?;
        ensure!(
            !native || api.backend == NATIVE,
            "Pilote JACK natif indisponible"
        );
        Ok(api)
    }
}

/// Resolves the same ABI as Client::open without creating a JACK client.
pub fn backend_info() -> Result<&'static str> {
    Ok(Api::open()?.backend)
}

fn serial_from_uuid(uuid: u64) -> Option<u32> {
    // PipeWire encodes the port's object.serial plus one in the lower
    // word. jack_uuid_to_index would discard the high 8 bits of this word.
    (uuid >> 32 == 1).then_some(uuid as u32)?.checked_sub(1)
}

const AUDIO: Name = c"32 bit float mono audio".as_ptr();

#[derive(Copy, Clone, PartialEq, Eq, Default, Debug)]
pub enum Profile {
    #[default]
    Komplete,
    Standard,
    Desktop,
    Stereo,
}
impl Profile {
    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "komplete" => Ok(Self::Komplete),
            "standard" => Ok(Self::Standard),
            "desktop" => Ok(Self::Desktop),
            "stereo" => Ok(Self::Stereo),
            _ => bail!("Profil audio inconnu"),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Komplete => "komplete",
            Self::Standard => "standard",
            Self::Desktop => "desktop",
            Self::Stereo => "stereo",
        }
    }
    fn line_returns(self) -> bool {
        matches!(self, Self::Komplete | Self::Standard)
    }
    pub fn channels(self) -> usize {
        if self == Self::Stereo { 2 } else { 4 }
    }
    /// Physical output in the selected list for a logical bus channel.
    fn physical(self, n: usize) -> usize {
        if self == Self::Komplete { n ^ 2 } else { n }
    }
}

const SILENT: u8 = 0;
const ARMED: u8 = 1;
const TEST: u8 = 2;
const LOOPBACK: u8 = 6;
const COMPLETE: u8 = 7;
const LISTEN: u8 = 8;
struct Signals {
    rate: u32,
    client: Ptr,
    by_id: PortId,
    ports: [Ptr; 4],
    xruns: AtomicU64,
    graph_generation: AtomicU64,
    observed_quantum: AtomicU64,
    failed: AtomicBool,
    routing: Routing,
    inputs: [Ptr; 2],
    calls: AtomicU64,
    output: diagnostic::Output,
    timing: Timing,
    trial: AtomicBool,
    trial_timing: Timing,
    cycle: diagnostic::Cycle,
    frame_time: Option<FrameTime>,
    probe: Probe,
    phones_lost: AtomicBool,
    load: AtomicU64,
}
impl Signals {
    fn new(client: Ptr, rate: u32, by_id: PortId, frame_time: Option<FrameTime>) -> Self {
        Self {
            client,
            rate,
            by_id,
            ports: [null_mut(); 4],
            failed: false.into(),
            routing: Routing::default(),
            inputs: [null_mut(); 2],
            timing: Timing::new(),
            calls: 0.into(),
            output: Default::default(),
            trial: false.into(),
            trial_timing: Timing::new(),
            cycle: Default::default(),
            frame_time,
            probe: Probe::new(rate.clamp(8000, 192000)),
            load: 0.into(),
            phones_lost: false.into(),
            graph_generation: 0.into(),
            observed_quantum: 0.into(),
            xruns: 0.into(),
        }
    }
}
struct Callback {
    processor: Processor,
    frames: Box<[Frame]>,
    profile: Profile,
    signals: *const Signals,
    get_buffer: GetBuffer,
    test_pos: usize,
    test_revision: u64,
}
unsafe extern "C" fn shutdown(user: Ptr) {
    // SAFETY: stable Box<Signals> retained by Client until jack_client_close.
    unsafe {
        (*user.cast::<Signals>()).failed.store(true, Release);
    }
}
unsafe extern "C" fn rate_changed(rate: u32, user: Ptr) -> c_int {
    // SAFETY: same binding as shutdown. Only lock-free flags are modified.
    let s = unsafe { &*user.cast::<Signals>() };
    if rate != s.rate {
        s.failed.store(true, Release);
    }
    0
}
unsafe extern "C" fn xrun(user: Ptr) -> c_int {
    // SAFETY: same binding as shutdown, no access to the engine.
    unsafe {
        (*user.cast::<Signals>()).xruns.fetch_add(1, Relaxed);
    }
    0
}
unsafe extern "C" fn connected(src: u32, dst: u32, _state: c_int, user: Ptr) {
    // SAFETY: JACK graph notification, not its process callback. Pointers are only
    // compared to our registered source ports while the client remains open.
    let s = unsafe { &*user.cast::<Signals>() };
    let port = unsafe { (s.by_id)(s.client, src) };
    if !port.is_null()
        && let Some(n) = s.ports.iter().position(|p| *p == port)
    {
        s.graph_generation.fetch_add(1, Release);
        s.routing.invalidate(1 << n);
    }
    // SAFETY: compare registered input pointers only, as for outputs above.
    let destination = unsafe { (s.by_id)(s.client, dst) };
    if !destination.is_null() && s.inputs.contains(&destination) {
        s.graph_generation.fetch_add(1, Release);
        s.routing.invalidate(16);
    }
}
unsafe extern "C" fn process(n: u32, user: Ptr) -> c_int {
    // SAFETY: JACK serializes process calls for one client. This allocation
    // remains exclusively accessible here until deactivation has completed.
    let rt = unsafe { &mut *user.cast::<Callback>() };
    let s = unsafe { &*rt.signals };
    let start = std::time::Instant::now();
    let trial = s.trial.load(Acquire);
    s.calls.fetch_add(1, Release);
    let previous = s.observed_quantum.swap(n as u64, Relaxed);
    if previous != 0 && previous != n as u64 {
        s.graph_generation.fetch_add(1, Release);
    }
    let n = n as usize;
    let mut buffers = [null_mut(); 4];
    // SAFETY: each registered output is a separate JACK mono f32 buffer of n
    // frames whose lifetime ends on return. Do not retain any buffer pointers.
    unsafe {
        for (i, p) in buffers.iter_mut().enumerate().take(rt.profile.channels()) {
            *p = (rt.get_buffer)(s.ports[i], n as u32).cast::<f32>();
            if p.is_null() {
                s.failed.store(true, Release);
            } else {
                ptr::write_bytes(*p, 0, n);
            }
        }
    }
    if n == 0 || n > MAX_QUANTUM {
        s.failed.store(true, Release);
    }
    if s.failed.load(Acquire) {
        return 0;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let route = s.routing.get();
        let mode = route.mode();
        let dirty = route.dirty();
        // The controller prohibits playback while disarmed. Still adopt
        // stopped loads and retire them so editing cannot fill the plan queue.
        // Leave all physical buffers zero, including on the arming boundary.
        if mode == SILENT && dirty == 0 {
            rt.processor.process(&mut rt.frames[..n]);
            return;
        }
        if mode == SILENT
            || mode == COMPLETE
            || dirty & 3 != 0
            || (!route.armed() && s.phones_lost.load(Acquire))
        {
            return;
        }
        if rt.test_revision != route.revision() {
            rt.test_revision = route.revision();
            rt.test_pos = 0;
        }
        if mode == LOOPBACK {
            if dirty != 0 || !rt.profile.line_returns() {
                return;
            }
            // SAFETY: inputs are read only inside this callback. No captured
            // signal is ever copied to the output or submitted to the mixer.
            let inputs = s
                .inputs
                .map(|p| unsafe { (rt.get_buffer)(p, n as u32).cast::<f32>() });
            if inputs.iter().any(|p| p.is_null()) {
                s.failed.store(true, Release);
                return;
            }
            for i in 0..n {
                // SAFETY: all six mono buffers cover n samples for this cycle.
                let samples = inputs.map(|p| unsafe { *p.add(i) });
                let (channel, x) = s.probe.step(rt.test_pos, samples);
                unsafe {
                    *buffers[rt.profile.physical(channel)].add(i) = x;
                }
                rt.test_pos += 1;
                if rt.test_pos == s.probe.len() {
                    s.routing.finish(route);
                    break;
                }
            }
            return;
        }
        if (TEST..LOOPBACK).contains(&mode) {
            let channel = (mode - TEST) as usize;
            if dirty != 0 || channel >= rt.profile.channels() {
                return;
            }
            let rate = s.rate as usize;
            let duration = rate / 3;
            for i in 0..n {
                let x = rt.test_pos as f32;
                let gain = (rt.test_pos.min(duration - rt.test_pos) as f32 / (rate as f32 * 0.015))
                    .min(1.)
                    * 0.01;
                let y = (x * std::f32::consts::TAU * (330. + channel as f32 * 110.) / rate as f32)
                    .sin()
                    * gain;
                // SAFETY: validated non-null and unique for the process duration.
                unsafe {
                    *buffers[rt.profile.physical(channel)].add(i) = y;
                }
                rt.test_pos += 1;
                if rt.test_pos >= duration {
                    s.routing.finish(route);
                    break;
                }
            }
            return;
        }
        if !route.armed() || mode == LISTEN && rt.profile != Profile::Stereo {
            return;
        }
        if let Some(first) = s.frame_time {
            // SAFETY: JACK's cycle frame is queried inside its own active
            // process callback. No client access survives deactivation.
            let frame = unsafe { first(s.client) };
            s.cycle.publish(frame, rt.processor.frame());
        }
        if s.phones_lost.load(Acquire) {
            rt.processor.lose_phones();
        }
        rt.processor.process(&mut rt.frames[..n]);
        let mask = s.routing.get().dirty();
        if mask & 3 != 0 || s.failed.load(Acquire) {
            return;
        }
        let mut peaks = [0f32; 4];
        let ramp = (s.rate as usize / 4).saturating_sub(1).max(1);
        for (i, f) in rt.frames[..n].iter().enumerate() {
            // Listen starts at absolute zero even on a previously playing
            // transport. Diagnostic tones and the live path are unchanged.
            let mut master = f.master;
            if mode == LISTEN && rt.test_pos < ramp {
                let gain = rt.test_pos as f32 / ramp as f32;
                rt.test_pos += 1;
                master = master.map(|x| x * gain);
            }
            // SAFETY: allocation and lifetime as above. Logical ports 0–1
            // always carry master, independent of the physical permutation.
            unsafe {
                *buffers[0].add(i) = master[0];
                *buffers[1].add(i) = master[1];
                peaks[0] = peaks[0].max(master[0].abs());
                peaks[1] = peaks[1].max(master[1].abs());
                if rt.profile != Profile::Stereo && mask & 12 == 0 && !s.phones_lost.load(Relaxed) {
                    *buffers[2].add(i) = f.phones[0];
                    *buffers[3].add(i) = f.phones[1];
                    peaks[2] = peaks[2].max(f.phones[0].abs());
                    peaks[3] = peaks[3].max(f.phones[1].abs());
                }
            }
        }
        s.output
            .publish(n, std::array::from_fn(|i| peaks[rt.profile.physical(i)]));
        let timing = if trial { &s.trial_timing } else { &s.timing };
        s.load.store(
            timing.push(start.elapsed().as_nanos() as u64, s.rate, n),
            Relaxed,
        );
    }));
    if let Err(payload) = result {
        s.failed.store(true, Release);
        // No unwinding or arbitrary final destructor across the JACK boundary.
        std::mem::forget(payload);
        for p in buffers.iter().filter(|p| !p.is_null()) {
            // SAFETY: same buffers, still inside this callback.
            unsafe {
                ptr::write_bytes(*p, 0, n);
            }
        }
    }
    0
}

#[derive(PartialEq, Debug)]
enum RoutePolicy {
    Unchanged,
    IsolatePhones,
    Stop,
}
fn route_policy(channel: usize, exact: bool, armed: bool, changed: u8) -> RoutePolicy {
    if exact && (!armed || changed & (1 << channel) == 0) {
        RoutePolicy::Unchanged
    } else if armed && channel >= 2 {
        RoutePolicy::IsolatePhones
    } else {
        RoutePolicy::Stop
    }
}

pub struct Client {
    api: ManuallyDrop<Api>,
    client: Ptr,
    signals: ManuallyDrop<Box<Signals>>,
    rt: *mut Callback,
    destinations: Vec<CString>,
    identities: Vec<Option<u64>>,
    active: bool,
    watch: Cell<Watch>,
    pub available: Vec<String>,
    pub inputs: Vec<String>,
    discovered: Vec<Option<u64>>,
    return_ports: Vec<CString>,
    pair: usize,
    measurements: [Option<Value>; 2],
    measured_config: Option<(u64, u32, u64)>,
    probe_xruns: u64,
    awaiting_probe: std::cell::Cell<bool>,
    pending_probe: Cell<bool>,
    pub profile: Profile,
}
impl Client {
    pub fn open(profile: Profile) -> Result<Self> {
        let api = Api::open()?;
        ensure!(
            profile != Profile::Desktop || api.backend == PIPEWIRE,
            "Deux périphériques nécessitent PipeWire-JACK"
        );
        let mut status = 0;
        // SAFETY: static, NUL-terminated name. JackNoStartServer takes no varargs.
        let client = unsafe { (api.client_open)(c"GenVirtualDJ".as_ptr(), 1, &mut status) };
        ensure!(
            !client.is_null(),
            "Serveur {} indisponible (code {status}). Vérifiez le serveur audio",
            api.backend
        );
        // SAFETY: live client, owned on the control thread, still inactive.
        let rate = unsafe { (api.get_sample_rate)(client) };
        let signals = Box::new(Signals::new(
            client,
            rate,
            api.port_by_id,
            Some(api.last_frame_time),
        ));
        let mut this = Self {
            api: ManuallyDrop::new(api),
            client,
            signals: ManuallyDrop::new(signals),
            rt: null_mut(),
            destinations: vec![],
            identities: vec![],
            active: false,
            watch: Cell::new(Watch::new(Instant::now(), 0)),
            available: vec![],
            inputs: vec![],
            discovered: vec![],
            return_ports: vec![],
            pair: 0,
            measurements: [None, None],
            measured_config: None,
            probe_xruns: 0,
            awaiting_probe: std::cell::Cell::new(false),
            pending_probe: Cell::new(false),
            profile,
        };
        ensure!(
            (8_000..=192_000).contains(&rate) && (1..=MAX_QUANTUM).contains(&this.quantum()),
            "Fréquence ou bloc audio non pris en charge"
        );
        // SAFETY: JACK returns a null-terminated list of borrowed port names.
        // Copy each immediately, then release the list with JACK's allocator.
        unsafe {
            for (flags, names) in [(5, &mut this.available), (6, &mut this.inputs)] {
                let list = (this.api.get_ports)(client, ptr::null(), AUDIO, flags);
                if !list.is_null() {
                    for i in 0..256 {
                        let p = *list.add(i);
                        if p.is_null() {
                            break;
                        }
                        if let Ok(name) = CStr::from_ptr(p).to_str() {
                            names.push(name.to_owned());
                        }
                    }
                    (this.api.free)(list.cast());
                }
            }
        }
        ensure!(
            this.available.len() >= profile.channels(),
            "Nombre de sorties physiques insuffisant. Essayez le profil stéréo ou Pro Audio"
        );
        this.discovered = this
            .available
            .iter()
            .chain(&this.inputs)
            .map(|name| this.serial_now(&CString::new(name.as_str()).ok()?))
            .collect();
        Ok(this)
    }
    pub fn backend(&self) -> &'static str {
        self.api.backend
    }

    fn serial_now(&self, name: &CStr) -> Option<u64> {
        if self.backend() != PIPEWIRE || self.failed() {
            return None;
        }
        // SAFETY: JACK owns these ports. The owning thread compares live
        // handles within this query only. No handle survives the client.
        unsafe {
            let port = (self.api.port_by_name)(self.client, name.as_ptr());
            if port.is_null() {
                return None;
            }
            let serial = serial_from_uuid((self.api.port_uuid)(port))?;
            ((self.api.port_by_id)(self.client, serial) == port).then_some(u64::from(serial))
        }
    }

    /// pw-dump's Port object.serial, not the volatile global registry ID.
    /// Reject disappearance and reuse of a name since initial enumeration.
    pub fn port_serial(&self, name: &str) -> Option<u64> {
        let index = self
            .available
            .iter()
            .chain(&self.inputs)
            .position(|n| n == name)?;
        let expected = self.discovered.get(index).copied().flatten()?;
        (self.serial_now(&CString::new(name).ok()?) == Some(expected)).then_some(expected)
    }

    pub fn graph_generation(&self) -> u64 {
        self.signals.graph_generation.load(Acquire)
    }
    pub fn settled(&self) -> bool {
        self.active
            && !self.failed()
            && self.watch.get().ready(self.graph_generation())
            && self.signals.routing.get().dirty() == 0
    }

    /// One endurance trial per session. Never clear a histogram which is in
    /// use by the audio thread, switch to a pristine, preallocated one.
    pub fn begin_trial(&self) {
        self.signals.trial.store(true, Release);
    }
    pub fn request_frame(&self) -> Option<u64> {
        if !self.armed() || self.failed() {
            return None;
        }
        // SAFETY: estimated JACK time on the owning control thread. Closing
        // the client requires exclusive access on this same thread.
        let now = unsafe { (self.api.frame_time)(self.client) };
        self.signals.cycle.convert(now)
    }
    pub fn rate(&self) -> u32 {
        self.signals.rate
    }
    pub fn quantum(&self) -> usize {
        // SAFETY: queried on the owning thread before teardown.
        unsafe { (self.api.get_buffer_size)(self.client) as usize }
    }
    pub fn activate(&mut self, processor: Processor, ports: &[String]) -> Result<()> {
        ensure!(
            !self.active && self.rt.is_null() && self.destinations.is_empty(),
            "Client déjà configuré"
        );
        check_ports(ports, self.profile)?;
        if self.profile == Profile::Desktop {
            ensure!(
                self.backend() == PIPEWIRE,
                "Deux périphériques nécessitent PipeWire-JACK"
            );
            ensure!(
                ports
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|p| ports::available_pair(&self.available, p)),
                "Paire de sorties ambiguë ou disparue"
            );
        }
        let mut identities = Vec::with_capacity(self.profile.channels());
        let mut destinations = Vec::with_capacity(self.profile.channels());
        for i in 0..self.profile.channels() {
            let dst = &ports[self.profile.physical(i)];
            ensure!(self.available.contains(dst), "Port inconnu");
            let serial = self.port_serial(dst);
            if self.backend() == PIPEWIRE {
                ensure!(
                    serial.is_some() && !identities.contains(&serial),
                    "Port PipeWire remplacé ou ambigu. Relancez la détection"
                );
            }
            identities.push(serial);
            destinations.push(CString::new(dst.as_str())?);
        }
        self.identities = identities;
        self.destinations = destinations;
        let a = &self.api;
        let s = &mut *self.signals;
        let c = self.client;
        let names = [c"master_L", c"master_R", c"casque_L", c"casque_R"];
        // SAFETY: names live for the duration of registration. Client remains
        // inactive until the context and all callback registrations are valid.
        unsafe {
            for (i, name) in names.iter().enumerate().take(self.profile.channels()) {
                s.ports[i] = (a.port_register)(c, name.as_ptr(), AUDIO, 2, 0);
                ensure!(!s.ports[i].is_null(), "Création de port JACK impossible");
            }
            if self.profile.line_returns() && self.inputs.len() >= 2 {
                for (i, name) in [c"retour_L", c"retour_R"].into_iter().enumerate() {
                    s.inputs[i] = (a.port_register)(c, name.as_ptr(), AUDIO, 1, 0);
                    ensure!(
                        !s.inputs[i].is_null(),
                        "Création du retour ligne impossible"
                    );
                }
            }
            let user = ptr::from_ref(&**s).cast_mut().cast();
            self.rt = Box::into_raw(Box::new(Callback {
                processor,
                frames: vec![Frame::default(); MAX_QUANTUM].into_boxed_slice(),
                profile: self.profile,
                signals: ptr::from_ref(&**s),
                get_buffer: a.port_get_buffer,
                test_pos: 0,
                test_revision: 0,
            }));
            (a.on_shutdown)(c, shutdown, user);
            ensure!(
                (a.set_sample_rate_callback)(c, rate_changed, user) == 0
                    && (a.set_xrun_callback)(c, xrun, user) == 0
                    && (a.set_port_connect_callback)(c, connected, user) == 0
                    && (a.set_process_callback)(c, process, self.rt.cast()) == 0,
                "Enregistrement des rappels JACK impossible"
            );
            ensure!((a.activate)(c) == 0, "Activation du pilote impossible");
            self.active = true;
            for (i, dst) in self.destinations.iter().enumerate() {
                let name = (a.port_name)(s.ports[i]);
                ensure!(
                    !name.is_null() && (a.connect)(c, name, dst.as_ptr()) == 0,
                    "Connexion audio refusée"
                );
            }
        }
        self.watch
            .set(Watch::new(Instant::now(), self.signals.calls.load(Acquire)));
        Ok(())
    }
    pub fn tests(&self) -> u8 {
        self.signals.routing.get().emitted()
    }
    pub fn armed(&self) -> bool {
        self.signals.routing.get().armed()
    }
    pub fn xruns(&self) -> u64 {
        self.signals.xruns.load(Relaxed)
    }
    pub fn load(&self) -> f64 {
        self.signals.load.load(Relaxed) as f64 / 100.
    }
    pub fn lost(&self) -> bool {
        self.signals.phones_lost.load(Acquire)
    }
    pub fn failed(&self) -> bool {
        self.signals.failed.load(Acquire)
    }
    pub fn test(&self, n: usize) -> Result<()> {
        ensure!(
            n < self.profile.channels() && !self.measuring(),
            "Canal indisponible"
        );
        self.require_settled()?;
        self.signals
            .routing
            .begin(TEST + n as u8, self.profile.channels())
    }
    pub fn hear(&self, n: usize) -> Result<()> {
        self.require_settled()?;
        self.signals.routing.hear(n, self.profile.channels())
    }
    pub fn heard(&self) -> u8 {
        self.signals.routing.get().heard()
    }
    pub fn testing(&self) -> i32 {
        let mode = self.signals.routing.get().mode();
        if (TEST..LOOPBACK).contains(&mode) {
            (mode - TEST) as i32
        } else {
            -1
        }
    }
    pub fn cancel_test(&self) {
        self.pending_probe.set(false);
        self.awaiting_probe.set(false);
        self.signals.routing.cancel();
    }
    pub fn arm(&self) -> Result<()> {
        self.require_settled()?;
        ensure!(!self.measuring(), "Mesure en cours");
        self.signals.routing.begin(ARMED, self.profile.channels())
    }
    /// This opt-in path is restricted to one recognized stereo master.
    /// It never exposes a private channel or acknowledges a hearing test.
    pub fn listen(&self) -> Result<()> {
        ensure!(
            self.profile == Profile::Stereo && self.destinations.len() == 2,
            "L’écoute directe exige une paire stéréo"
        );
        self.require_settled()?;
        ensure!(
            stereo_pairs(&self.available).iter().any(|pair| pair
                .iter()
                .zip(&self.destinations)
                .all(|(port, dest)| port.as_bytes() == dest.as_bytes())),
            "Sélectionnez une paire stéréo gauche puis droite non ambiguë"
        );
        self.signals.routing.begin(LISTEN, 2)
    }

    fn require_settled(&self) -> Result<()> {
        ensure!(self.settled(), "Attendez la stabilisation des sorties");
        self.check_routes()?;
        ensure!(
            self.settled() && !self.lost(),
            "Routage modifié. Vérifiez les sorties"
        );
        Ok(())
    }
    pub fn measuring(&self) -> bool {
        self.awaiting_probe.get()
    }
    pub fn loopback(&mut self, ports: [String; 2], pair: usize) -> Result<()> {
        ensure!(
            self.active
                && !self.failed()
                && self.profile.line_returns()
                && !self.armed()
                && !self.measuring()
                && self.testing() < 0
                && pair < 2,
            "Configurez quatre sorties et terminez les tests en cours"
        );
        // A first measurement may be requested immediately after activation.
        // Only install the returns here. collect() gates the actual burst on
        // the stability of the complete graph, including both new inputs.
        ensure!(
            ports[0] != ports[1]
                && !group(&ports[0]).is_empty()
                && group(&ports[0]) == group(&ports[1])
                && ports.iter().all(|n| self.inputs.contains(n)),
            "Deux entrées ligne distinctes sont requises"
        );
        if self.backend() == PIPEWIRE {
            let [left, right] = ports.each_ref().map(|name| self.port_serial(name));
            ensure!(
                left.is_some() && right.is_some() && left != right,
                "Entrée PipeWire remplacée ou ambiguë. Relancez la détection"
            );
        }
        self.cancel_test();
        if self
            .return_ports
            .iter()
            .map(|p| p.as_bytes())
            .ne(ports.iter().map(|p| p.as_bytes()))
        {
            self.measurements = [None, None];
            self.measured_config = None;
        }
        self.return_ports.clear();
        let s = &self.signals;
        for (i, name) in ports.into_iter().enumerate() {
            let src = CString::new(name)?;
            let input = s.inputs[i];
            ensure!(!input.is_null(), "Entrée ligne indisponible");
            // SAFETY: only our registered input ports are disconnected.
            // JACK copies names synchronously on this owner thread.
            unsafe {
                let connections = (self.api.port_connected)(input);
                if connections == 1 && (self.api.port_connected_to)(input, src.as_ptr()) == 1 {
                    self.return_ports.push(src);
                    continue;
                }
                if connections > 0 {
                    ensure!(
                        (self.api.port_disconnect)(self.client, input) == 0,
                        "Retour déjà connecté"
                    );
                }
                let dst = (self.api.port_name)(input);
                ensure!(
                    !dst.is_null() && (self.api.connect)(self.client, src.as_ptr(), dst) == 0,
                    "Connexion du retour refusée"
                );
            }
            self.return_ports.push(src);
        }
        self.pair = pair;
        self.measurements[pair] = None;
        // The graph notification for the new inputs can arrive after
        // jack_connect returns. Keep every output silent until it settles.
        self.watch
            .set(Watch::new(Instant::now(), self.signals.calls.load(Acquire)));
        self.pending_probe.set(true);
        self.awaiting_probe.set(true);
        Ok(())
    }
    fn check_inputs(&self) -> Result<()> {
        ensure!(self.return_ports.len() == 2, "Aucune paire de retour");
        for (i, p) in self.return_ports.iter().enumerate() {
            let input = self.signals.inputs[i];
            // SAFETY: registered inputs and copied names live until close.
            ensure!(
                unsafe {
                    (self.api.port_connected)(input) == 1
                        && (self.api.port_connected_to)(input, p.as_ptr()) == 1
                },
                "Routage des retours modifié"
            );
        }
        Ok(())
    }
    fn measurement_configuration(&self) -> (u64, u32, u64) {
        (
            self.signals.graph_generation.load(Acquire),
            self.rate(),
            self.signals.observed_quantum.load(Acquire),
        )
    }
    pub fn collect(&mut self) -> Result<Option<String>> {
        if self.pending_probe.get() {
            if !self.settled() {
                return Ok(None);
            }
            self.require_settled()?;
            self.check_inputs()?;
            let current = self.measurement_configuration();
            if self.measured_config != Some(current) {
                self.measured_config = Some(current);
                self.measurements = [None, None];
            }
            self.probe_xruns = self.xruns();
            self.signals.routing.begin(LOOPBACK, 4)?;
            self.pending_probe.set(false);
            return Ok(None);
        }
        let rev = self.signals.routing.get();
        if rev.mode() == LOOPBACK {
            return Ok(None);
        }
        self.awaiting_probe.set(false);
        ensure!(
            rev.mode() == COMPLETE,
            "Retours modifiés · relancez la mesure"
        );
        self.check_inputs()?;
        let config = self.measurement_configuration();
        ensure!(
            self.measured_config == Some(config),
            "Configuration modifiée · reprenez les deux mesures"
        );
        let mut result = self.signals.probe.analyze(self.pair);
        result["configuration"] = json!({"generation":config.0,"rate":config.1,"quantum":config.2});
        ensure!(self.signals.routing.collect(rev), "Mesure périmée");
        if self.xruns() != self.probe_xruns {
            result["status"] = json!("non concluant · xrun");
        }
        let status = format!(
            "Retour {} · {} · retestez chaque sortie avant armement",
            ["1–2", "3–4"][self.pair],
            result["status"].as_str().unwrap_or_default()
        );
        self.measurements[self.pair] = Some(result);
        Ok(Some(status))
    }
    // Only read retained counters here. The server may already have stopped.
    pub fn report(&self, last_quantum: usize) -> Value {
        let rev = self.signals.routing.get();
        let config = self.measurement_configuration();
        let same = self.measured_config == Some(config)
            && !self.failed()
            && !self.lost()
            && (last_quantum == 0 || last_quantum as u64 == config.2);
        let evidence = if same {
            &self.measurements
        } else {
            &[None, None]
        };
        let trial = self.signals.trial.load(Acquire);
        let timing = if trial {
            &self.signals.trial_timing
        } else {
            &self.signals.timing
        };
        json!({"graphGeneration":config.0,"profile":self.profile.label(),"rate":self.rate(),"quantum":(last_quantum>0).then_some(last_quantum),
            "routingRevision":rev.revision(),"emittedMask":rev.emitted(),"heardMask":rev.heard(),
            "backend":self.backend(),"settled":self.settled(),"listening":rev.mode()==LISTEN,
            "calls":self.signals.calls.load(Acquire),"output":self.signals.output.report(self.profile.channels()),
            "failed":self.failed(),"armed":rev.armed(),"phonesLost":self.lost(),"xruns":self.xruns(),
            "callback":timing.report(),"trialTiming":trial,"lineReturns":evidence})
    }
    pub fn poll(&self) -> Result<()> {
        if self.failed() {
            bail!("Pilote arrêté, fréquence modifiée ou bloc hors capacité");
        }
        if !self.active {
            return Ok(());
        }
        let now = Instant::now();
        let mut watch = self.watch.get();
        if let Err(reason) = watch.tick(now, self.signals.calls.load(Acquire)) {
            self.signals.failed.store(true, Release);
            bail!(reason);
        }
        let generation = self.graph_generation();
        let rev = self.signals.routing.get();
        if rev.dirty() != 0 || !watch.ready(generation) {
            let exact = if rev.armed() {
                // In live use a repatched master immediately fails closed.
                // Isolating a lost PFL must not interrupt the other bus.
                self.check_routes()?;
                true
            } else {
                self.destinations
                    .iter()
                    .enumerate()
                    .all(|(i, dst)| self.exact_route(i, dst))
                    && self.signals.routing.acknowledge(rev)
            };
            let coherent = exact
                && self.graph_generation() == generation
                && self.signals.routing.get().dirty() == 0;
            if let Err(reason) = watch.observe(now, generation, coherent, rev.armed()) {
                self.signals.failed.store(true, Release);
                bail!(reason);
            }
        }
        self.watch.set(watch);
        Ok(())
    }
    fn exact_route(&self, i: usize, dst: &CStr) -> bool {
        // SAFETY: ports are client-owned until jack_client_close. Graph queries
        // run exclusively outside the RT callback. Also guard against a new
        // PipeWire endpoint reusing a disappeared destination's display name.
        let port = self.signals.ports[i];
        let good = unsafe {
            (self.api.port_connected)(port) == 1
                && (self.api.port_connected_to)(port, dst.as_ptr()) == 1
        };
        good && self.identities[i].is_none_or(|serial| self.serial_now(dst) == Some(serial))
    }
    fn check_routes(&self) -> Result<()> {
        let s = &self.signals;
        ensure!(self.active && !self.failed(), "Client audio inactif");
        let rev = s.routing.get();
        let changed = rev.dirty();
        for (i, dst) in self.destinations.iter().enumerate() {
            let good = self.exact_route(i, dst);
            match route_policy(i, good, rev.armed(), changed) {
                RoutePolicy::Unchanged => (),
                RoutePolicy::IsolatePhones => s.phones_lost.store(true, Release),
                RoutePolicy::Stop => {
                    s.failed.store(true, Release);
                    bail!("Destination modifiée. Reconfigurez les sorties");
                }
            }
        }
        if !s.routing.acknowledge(rev) && !self.armed() {
            bail!("Routage en cours de modification, reconfigurez les sorties");
        }
        Ok(())
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.signals.failed.store(true, Release);
        // SAFETY: first quiesce callbacks and close the JACK client, then and
        // only then reclaim the unique context and drop the dynamic library.
        unsafe {
            if self.active {
                (self.api.deactivate)(self.client);
            }
            if (self.api.client_close)(self.client) != 0 && !self.rt.is_null() {
                // In the exceptional case where JACK cannot confirm teardown,
                // callbacks may still hold both pointers and function addresses.
                // Keep them alive until process exit, already silenced.
                self.signals.failed.store(true, Release);
                return;
            }
            if !self.rt.is_null() {
                drop(Box::from_raw(self.rt));
            }
            ManuallyDrop::drop(&mut self.signals);
            ManuallyDrop::drop(&mut self.api);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pipewire_serial_is_never_truncated_to_24_bits() {
        assert_eq!(
            serial_from_uuid((1u64 << 32) + 0x01000005),
            Some(0x01000004)
        );
        assert_eq!(serial_from_uuid(1u64 << 32), None);
        assert_eq!(serial_from_uuid((2u64 << 32) | 9), None);
        assert_eq!(serial_from_uuid(15), None);
    }

    #[test]
    fn direct_monitoring_ramps_only_stereo_and_accounts_trial_separately() -> Result<()> {
        use crate::record::Recorder;
        use crate::runtime::{self, Epoch, Event, Generation, Plan, Revision, Stamp};
        use gv_core::{Action, Source};
        unsafe extern "C" fn buffer(port: Ptr, _: u32) -> Ptr {
            port
        }
        for rate in [44_100, 48_000] {
            let mut lines = [[0f32; 257]; 2];
            let [l, r] = lines.each_mut().map(|line| line.as_mut_ptr().cast());
            let signals = Signals {
                ports: [l, r, null_mut(), null_mut()],
                ..Signals::new(null_mut(), rate, buffer, None)
            };
            let (_rec, tap) = Recorder::new(rate)?;
            let (mut client, processor) = runtime::pair(rate, Epoch(1), false, tap);
            let mut rt = Callback {
                processor,
                frames: vec![Frame::default(); 257].into_boxed_slice(),
                profile: Profile::Stereo,
                signals: &signals,
                get_buffer: buffer,
                test_pos: 0,
                test_revision: 0,
            };
            let block = |rt: &mut Callback| {
                // SAFETY: this test is single-threaded, the stereo context
                // outlives each invocation and both buffers hold 257 frames.
                unsafe { process(257, ptr::from_mut(rt).cast()) };
            };
            let stamp = Stamp {
                deck: 0,
                epoch: Epoch(1),
                generation: Generation(1),
                grid: Revision(1),
            };
            client
                .load(Plan {
                    deck: 0,
                    epoch: stamp.epoch,
                    generation: stamp.generation,
                    replace: None,
                    source: Source::from_samples(vec![[0.25, -0.5]; rate as usize], rate, 120.),
                })
                .unwrap();
            for action in [Action::Master(0.25), Action::Play(true)] {
                client
                    .send(Event {
                        stamp,
                        action,
                        reference: None,
                        protect: true,
                    })
                    .unwrap();
            }
            block(&mut rt);
            assert_ne!(rt.frames[256].master, [0.; 2]);
            assert_eq!(lines, [[0.; 257]; 2]);
            assert!(!client.latest().unwrap().state.independent);
            assert!(signals.routing.begin(LISTEN, 4).is_err());
            assert!(signals.routing.begin(ARMED, 2).is_err());
            signals.routing.begin(LISTEN, 2)?;
            assert_eq!(signals.routing.get().heard(), 0);
            assert_eq!(signals.routing.get().emitted(), 0);
            signals.routing.cancel();
            assert!(signals.routing.get().armed());

            let last = rate as usize / 4 - 1;
            let count = last.div_ceil(257) + 1;
            for b in 0..count {
                if b == 3 {
                    signals.trial.store(true, Release);
                }
                block(&mut rt);
                for (i, f) in rt.frames.iter().enumerate() {
                    let gain = (b * 257 + i).min(last) as f32 / last as f32;
                    assert_eq!([lines[0][i], lines[1][i]], f.master.map(|v| v * gain));
                    assert_eq!(f.phones, [0.; 2]);
                }
            }
            assert_eq!(signals.calls.load(Acquire), count as u64 + 1);
            assert_eq!(signals.timing.report()["blocks"], 3);
            assert_eq!(signals.trial_timing.report()["blocks"], count - 3);
            let output = signals.output.report(2);
            assert_eq!(output["frames"], count * 257);
            assert_eq!(output["nonzeroBlocks"], json!([count, count]));
            signals.routing.invalidate(2);
            block(&mut rt);
            assert_eq!(lines, [[0.; 257]; 2]);
            assert_eq!(signals.output.report(2)["frames"], count * 257);
        }
        Ok(())
    }
    #[test]
    fn extra_phone_destination_forbids_disarmed_tones_but_preserves_live_master() {
        assert_eq!(route_policy(2, false, false, 4), RoutePolicy::Stop);
        assert_eq!(route_policy(3, false, true, 8), RoutePolicy::IsolatePhones);
        assert_eq!(route_policy(0, true, true, 1), RoutePolicy::Stop);
        assert_eq!(route_policy(2, true, true, 4), RoutePolicy::IsolatePhones);
    }
    #[test]
    fn topology_and_permutation() {
        let ports = ["KA6:AUX0", "KA6:AUX1", "KA6:AUX2", "KA6:AUX3"].map(String::from);
        assert!(check_ports(&ports, Profile::Komplete).is_ok());
        let mut reversed = ports.clone();
        reversed.reverse();
        assert_eq!(preferred(&reversed, Profile::Komplete), ports);
        let mut multiple = ports.to_vec();
        multiple.extend(ports.iter().map(|name| name.replace("KA6", "Other")));
        assert!(preferred(&multiple, Profile::Komplete).is_empty());
        assert!(preferred(&["KA6:unknown".into(), "KA6:out".into()], Profile::Stereo).is_empty());
        assert_eq!(
            [0, 1, 2, 3].map(|i| Profile::Komplete.physical(i)),
            [2, 3, 0, 1]
        );
        for bad in ["Other:AUX3", "KA6:AUX1", "KA6:playback_LFE"] {
            let mut list = ports.clone();
            list[3] = bad.into();
            assert!(check_ports(&list, Profile::Komplete).is_err());
        }
    }

    #[test]
    fn four_buffers_use_the_real_callback_and_silence_on_failure() -> Result<()> {
        use crate::record::Recorder;
        use crate::runtime::{self, Epoch, Event, Generation, Plan, Revision, Stamp};
        use gv_core::{Action, Source};
        unsafe extern "C" fn buffer(port: Ptr, _: u32) -> Ptr {
            port
        }
        let mut lines = [[0f32; 512]; 4];
        let ports = lines.each_mut().map(|line| line.as_mut_ptr().cast());
        let mut inputs = [[0f32; 512]; 2];
        let rate = 48000u32;
        let signals = Signals {
            ports,
            inputs: inputs.each_mut().map(|line| line.as_mut_ptr().cast()),
            ..Signals::new(null_mut(), rate, buffer, None)
        };
        let (_rec, tap) = Recorder::new(48000)?;
        let (mut client, processor) = runtime::pair(48000, Epoch(1), true, tap);
        let mut rt = Callback {
            processor,
            frames: vec![Frame::default(); 512].into_boxed_slice(),
            profile: Profile::Komplete,
            signals: &signals,
            get_buffer: buffer,
            test_pos: 0,
            test_revision: 0,
        };
        let run = |callback: &mut Callback| {
            // SAFETY: this test is single-threaded, the four distinct test
            // buffers and the callback context outlive every synchronous call.
            unsafe { process(512, ptr::from_mut(callback).cast()) };
        };
        run(&mut rt);
        assert!(client.latest().is_some());
        assert_eq!(lines, [[0.; 512]; 4]);
        for pair in 0..2 {
            signals.routing.begin(LOOPBACK, 4)?;
            // Each simulated return cable delays the corresponding physical
            // output by exactly one JACK block. No input monitoring.
            for _ in 0..signals.probe.len().div_ceil(512) {
                run(&mut rt);
                for (i, input) in inputs.iter_mut().enumerate() {
                    input.copy_from_slice(&lines[Profile::Komplete.physical(2 * pair + i)]);
                }
            }
            assert!(signals.routing.collect(signals.routing.get()));
            let report = signals.probe.analyze(pair);
            assert_eq!(report["status"], "conforme");
            assert_eq!(report["channels"][0]["medianMs"], 512.0 * 1000. / 48000.);
            assert_eq!(signals.routing.get().heard(), 0);
            run(&mut rt);
            assert_eq!(lines, [[0.; 512]; 4]);
        }
        for channel in 0..4 {
            signals.routing.begin(TEST + channel as u8, 4)?;
            for block in 0..32 {
                run(&mut rt);
                for (i, samples) in lines.iter().enumerate() {
                    if i == Profile::Komplete.physical(channel) {
                        // Block 31 contains the final 128 frames of the fade.
                        let floor = if block == 31 { 0. } else { 0.005 };
                        assert!(samples.iter().any(|v| v.abs() > floor));
                        assert!(samples.iter().all(|v| v.abs() <= 0.01));
                    } else {
                        assert_eq!(samples, &[0.; 512]);
                    }
                }
            }
            assert_eq!(signals.routing.get().mode(), SILENT);
            signals.routing.hear(channel, 4)?;
        }
        assert_eq!(signals.routing.get().emitted(), 15);
        for i in 0..2 {
            let frame = [[0.25, 0.], [0., -0.25]][i];
            client
                .load(Plan {
                    deck: i,
                    epoch: Epoch(1),
                    generation: Generation(1),
                    replace: None,
                    source: Source::from_samples(vec![frame; 48000], 48000, 120.),
                })
                .unwrap();
            for action in [Action::Play(true), Action::Pfl(i == 1)] {
                client
                    .send(Event {
                        stamp: Stamp {
                            epoch: Epoch(1),
                            generation: Generation(1),
                            deck: i,
                            grid: Revision(1),
                        },
                        action,
                        reference: None,
                        protect: true,
                    })
                    .unwrap();
            }
        }
        signals.routing.begin(ARMED, 4)?;
        run(&mut rt);
        // Ports 0/1 are the master connected to physical 3/4, ports 2/3 are PFL.
        assert!(lines[0][511] > 0. && lines[3][511] < 0.);
        assert_eq!(lines[1], [0.; 512]);
        assert_eq!(lines[2], [0.; 512]);
        assert_eq!(
            signals.output.report(4)["nonzeroBlocks"],
            json!([0, 1, 1, 0])
        );
        signals.routing.invalidate(4);
        run(&mut rt);
        assert!(lines[0][511] > 0.);
        assert_eq!(lines[3], [0.; 512]);
        assert_eq!(
            signals.output.report(4)["nonzeroBlocks"],
            json!([0, 1, 2, 0])
        );
        signals.routing.invalidate(1);
        run(&mut rt);
        assert_eq!(lines, [[0.; 512]; 4]);
        signals.routing.acknowledge(signals.routing.get());
        // SAFETY: same synchronous lifetime as the process calls above.
        unsafe {
            rate_changed(44100, ptr::from_ref(&signals).cast_mut().cast());
        }
        run(&mut rt);
        assert!(signals.failed.load(Acquire));
        assert_eq!(lines, [[0.; 512]; 4]);
        Ok(())
    }
}
