//! The fixes in the game's own code, for the Default renderer: see [`mod@fixes`].
#![cfg(windows)]

pub(crate) use larp_loader as loader;

mod fixes;
pub mod menus;

pub use fixes::*;
