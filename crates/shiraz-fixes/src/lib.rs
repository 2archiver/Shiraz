//! The fixes in the game's own code, for the Default renderer: see [`mod@fixes`].
#![cfg(windows)]

pub(crate) use larp_loader as loader;

pub mod beat;
pub mod beside;
pub mod careful;
pub mod drive;
pub mod early;
pub mod empty_jobs;
mod fixes;
pub mod held_reads;
pub mod look;
pub mod menu_button;
pub mod menus;
pub mod mesh_room;
pub mod patience;
pub mod playing;
pub mod rain;
pub mod reads;
pub mod saving;
pub mod settings_pages;
pub mod shapes;
pub mod slow_motion;
pub mod texture_band;
mod trial;
pub mod warm;
pub mod workers;
pub mod xess_queue;

pub use fixes::*;
use fixes::{mem, switch};
