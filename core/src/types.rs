//! Boundary between preheated readers, transport and the audio callback.
use std::sync::Arc;
pub type Stereo = [f32; 2];
#[derive(Clone, Copy, Default, Debug)]
pub struct Frame {
    pub master: Stereo,
    pub phones: Stereo,
}
/// All methods are bounded and non-blocking. Only the worker may allocate.
pub trait Pcm: Send + Sync {
    fn get(&self, frame: usize) -> Option<Stereo>;
    fn hint(&self, _frame: usize) {}
    /// Persistent reader failure, queried by the control thread.
    fn read_error(&self) -> Option<&'static str> {
        None
    }
    /// Ask the reader to keep interpolation windows at both endpoints
    /// of [start, end). A refusal must leave an active reservation intact.
    /// The caller can retry explicitly. None releases the reservation.
    fn reserve_loop(&self, _range: Option<(usize, usize)>) -> bool {
        true
    }
}
pub struct Memory(pub Vec<Stereo>);
impl Pcm for Memory {
    fn get(&self, frame: usize) -> Option<Stereo> {
        self.0.as_slice().get(frame).copied()
    }
}
#[derive(Clone)]
pub struct Source {
    pub pcm: Arc<dyn Pcm>,
    pub len: usize,
    pub rate: u32,
    pub bpm: f64,
    pub first: f64,
    /// Version immuable, préparée avec ce chargement. None pour une grille constante.
    pub map: Option<Arc<crate::BeatMap>>,
    pub cues: [Option<f64>; 8],
}
impl Source {
    pub fn from_samples(samples: Vec<Stereo>, rate: u32, bpm: f64) -> Self {
        Self {
            len: samples.len(),
            pcm: Arc::new(Memory(samples)),
            rate,
            bpm,
            first: 0.,
            map: None,
            cues: [None; 8],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Play(bool),
    Cue(bool),
    Pfl(bool),
    /// Résolu à l'exécution pour préserver l'ordre de deux appuis rapprochés.
    TogglePfl,
    Gain(f32),
    Fader(f32),
    Speed(f64),
    Seek(f64),
    Loop(f64),
    LoopIn,
    LoopOut,
    /// Rappel d’une région enregistrée [start, end[ en trames source.
    Range {
        start: f64,
        end: f64,
    },
    /// Reinstall the active loop around a restored source position without jumping to IN.
    RestoreRange {
        manual: bool,
        start: f64,
        end: f64,
    },
    PreviewStop,
    Hot(u8),
    SetHot(u8),
    ClearHot(u8),
    Jump(f64),
    Slip(bool),
    Nudge(f64),
    Scratch(f64),
    Grid {
        bpm: f64,
        first: f64,
    },
    Recall {
        bpm: f64,
        first: f64,
        cues: [Option<f64>; 8],
    },
    Tempo,
    Phase,
    /// One-shot tempo match. Align phase only while both transports run.
    Sync,
    /// Start at the current, stationary source position on a reference beat
    /// or, for a bar, a beat with an index divisible by four.
    Launch {
        bar: bool,
    },
    /// Scheduler-only command. Never changes an already running transport.
    CancelLaunch,
    Lock(bool),
    KeyLock(bool),
    Eq(u8, f32),
    Filter(f32),
    Fx(u8, f32),
    SelectFx(u8),
    Wet(f32),
    Cross(f32),
    Curve(bool),
    /// Silent distance from either edge of a scratch fader, 0 to 25%.
    CutIn(f64),
    Blend(f32),
    Headphones(f32),
    Master(f32),
    Independent(bool),
    Stop,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct DeckState {
    pub pos: f64,
    pub playing: bool,
    pub speed: f64,
    pub bpm: f64,
    pub first: f64,
    /// Position musicale, absente en dehors de la plage de grille validée.
    pub beat: Option<f64>,
    pub pfl: bool,
    pub gain: f32,
    pub fader: f32,
    pub peak: Stereo,
    pub loop_beats: f64,
    /// Trame source du point IN manuel. En attente de OUT si loop_beats vaut zéro.
    pub loop_in: Option<f64>,
    /// Bornes source effectives, pour les boucles automatiques et manuelles.
    pub loop_range: Option<(f64, f64)>,
    pub cues: [Option<f64>; 8],
    pub cue: f64,
    pub slip: bool,
    pub lock: bool,
    /// Request, audible processing, and validation are separate states.
    pub key_lock: bool,
    pub key_active: bool,
    pub key_ready: bool,
    pub key_buffer: u32,
    pub key_fallbacks: u64,
    pub key_status: &'static str,
    pub eq: [f32; 3],
    pub filter: f32,
    pub fx: u8,
    pub wet: f32,
    pub underruns: u64,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub decks: [DeckState; 2],
    pub preview: DeckState,
    pub frame: u64,
    pub cross: f32,
    /// Courbe de coupe pour le scratch. Faux pour la loi à puissance constante.
    pub sharp: bool,
    pub cut_in: f64,
    pub blend: f32,
    pub headphones: f32,
    pub master: f32,
    pub independent: bool,
    pub reduction: f32,
}
