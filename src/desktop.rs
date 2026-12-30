use crate::control::Front;
use anyhow::{Context, Result, ensure};
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

#[cxx_qt::bridge]
mod ffi {
    // SAFETY: CXX-Qt supplies the by-value QString ABI. launch retains no
    // references to its arguments beyond the synchronous GUI event loop.
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("window.h");
        fn launch(proof: &QString, width: i32, height: i32) -> i32;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type Bridge = super::BridgeRust;
        #[qinvokable]
        fn snapshot(self: &Bridge) -> QString;
        #[qinvokable]
        fn page(self: &Bridge) -> QString;
        #[qinvokable]
        fn license(self: &Bridge) -> QString;
        #[qinvokable]
        fn wave(self: &Bridge, deck: i32) -> QString;
        #[qinvokable]
        fn command(self: &Bridge, name: &QString, deck: i32, value: f64, text: &QString);
    }
}
thread_local! {static ACTIVE:RefCell<Option<Front>>=const{RefCell::new(None)};}
#[derive(Default)]
pub struct BridgeRust;
fn gui<T: Default>(f: impl FnOnce(&Front) -> T) -> T {
    catch_unwind(AssertUnwindSafe(|| {
        ACTIVE.with(|cell| cell.borrow().as_ref().map(f).unwrap_or_default())
    }))
    .unwrap_or_default()
}
impl ffi::Bridge {
    fn license(&self) -> QString {
        gui(|_| QString::from(crate::LICENSE_NOTICE))
    }
    fn snapshot(&self) -> QString {
        let _ = self.rust();
        gui(|front| QString::from(front.read().json.as_str()))
    }
    fn page(&self) -> QString {
        gui(|front| QString::from(front.presented().page.as_str()))
    }
    fn wave(&self, deck: i32) -> QString {
        gui(|front| {
            QString::from(
                front
                    .presented()
                    .waves
                    .get(deck as usize)
                    .map(|w| w.as_str())
                    .unwrap_or("[]"),
            )
        })
    }
    fn command(&self, name: &QString, deck: i32, value: f64, text: &QString) {
        gui(|front| front.send(name.to_string(), deck as usize, value, text.to_string()));
    }
}
pub fn diagnostic() -> Result<()> {
    launch_session(false, None, None, true)
}
pub fn run(
    demo: bool,
    proof: Option<(&Path, [i32; 2])>,
    midi: Option<crate::control::MidiOptions>,
) -> Result<()> {
    launch_session(demo, proof, midi, false)
}
fn launch_session(
    demo: bool,
    proof: Option<(&Path, [i32; 2])>,
    midi: Option<crate::control::MidiOptions>,
    diagnostic: bool,
) -> Result<()> {
    let (path, [width, height]) = match proof {
        None => ("", [0, 0]),
        Some((path, size)) => (path.to_str().context("Nom de capture non UTF-8")?, size),
    };
    cxx_qt::init_crate!(genvirtual_dj);
    cxx_qt::init_qml_module!("GenVirtual");
    let stats = proof.is_some() && std::env::var_os("GVDJ_SNAPSHOT_STATS").is_some();
    if stats {
        snapshot_stats("start");
    }
    let front = Front::launch(demo, proof.is_some(), midi, diagnostic)?;
    ACTIVE.with(|c| c.replace(Some(front)));
    let status = ffi::launch(&QString::from(path), width, height);
    ACTIVE.with(|c| c.take());
    if stats {
        snapshot_stats("end");
    }
    ensure!(status == 0, "Échec de la fenêtre Qt (code {status})");
    Ok(())
}

// Linux process metrics only, outside the UI loop. The open directory is
// included in the enumeration, so subtract its own descriptor.
fn snapshot_stats(phase: &str) {
    if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
        let mut count = 0usize;
        let mut eventfds = 0;
        for entry in entries.flatten() {
            count += 1;
            if std::fs::read_link(entry.path())
                .is_ok_and(|target| target.as_os_str() == "anon_inode:[eventfd]")
            {
                eventfds += 1;
            }
        }
        eprintln!(
            "SNAPSHOT_FDS {phase} {} {eventfds}",
            count.saturating_sub(1)
        );
    }
}
