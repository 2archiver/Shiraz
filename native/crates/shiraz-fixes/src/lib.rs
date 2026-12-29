//! The fixes in the game's own code, for the Native renderer. The code is the Default renderer's (`crates/shiraz-fixes/src/fixes`), over this one's
//! loader, so that a fix goes into both at once.
#![cfg(windows)]

pub(crate) use darner_loader as loader;

#[path = "../../../../crates/shiraz-fixes/src/fixes/mod.rs"]
mod fixes;
#[path = "../../../../crates/shiraz-fixes/src/menus.rs"]
pub mod menus;

pub use fixes::*;
