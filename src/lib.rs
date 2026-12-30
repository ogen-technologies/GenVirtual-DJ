#![recursion_limit = "256"]
//! GenVirtual DJ. The offline simulator and desktop use the same Rust engine.
pub mod backup;
pub mod catalog;
pub mod control;
pub mod corpus;
pub mod demo;
#[cfg(feature = "desktop")]
pub mod desktop;
pub mod driver;
pub mod jack;
pub mod midi;
pub mod outputs;
pub mod pitch;
pub mod record;
pub mod runtime;
pub mod simulation;

/// One copy of the complete grant, available offline in Qt and in the CLI.
pub const LICENSE_NOTICE: &str = concat!(
    "GenVirtual DJ ",
    env!("CARGO_PKG_VERSION"),
    "\n",
    "© 2026 Les contributeurs de GenVirtual DJ\n\n",
    "Ce logiciel libre peut être modifié et redistribué selon la licence publique générale GNU, ",
    "version 3 ou toute version ultérieure (GPL-3.0-or-later). Il est fourni sans garantie.\n\n",
    include_str!("../LICENSE")
);
