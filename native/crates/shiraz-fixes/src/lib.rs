//! The fixes in the game's own code, for the Native renderer. The code is the Default renderer's (`crates/shiraz-fixes/src/fixes`), over this one's
//! loader, so that a fix goes into both at once.
#![cfg(windows)]

pub(crate) use darner_loader as loader;

#[path = "../../../../crates/shiraz-fixes/src/fixes/mod.rs"]
mod fixes;
#[path = "../../../../crates/shiraz-fixes/src/beat.rs"]
pub mod beat;
#[path = "../../../../crates/shiraz-fixes/src/beside.rs"]
pub mod beside;
#[path = "../../../../crates/shiraz-fixes/src/careful.rs"]
pub mod careful;
#[path = "../../../../crates/shiraz-fixes/src/drive.rs"]
pub mod drive;
#[path = "../../../../crates/shiraz-fixes/src/early.rs"]
pub mod early;
#[path = "../../../../crates/shiraz-fixes/src/empty_jobs.rs"]
pub mod empty_jobs;
#[path = "../../../../crates/shiraz-fixes/src/held_reads.rs"]
pub mod held_reads;
#[path = "../../../../crates/shiraz-fixes/src/look.rs"]
pub mod look;
#[path = "../../../../crates/shiraz-fixes/src/warm.rs"]
pub mod warm;
#[path = "../../../../crates/shiraz-fixes/src/workers.rs"]
pub mod workers;
#[path = "../../../../crates/shiraz-fixes/src/menu_button.rs"]
pub mod menu_button;
#[path = "../../../../crates/shiraz-fixes/src/patience.rs"]
pub mod patience;
#[path = "../../../../crates/shiraz-fixes/src/playing.rs"]
pub mod playing;
#[path = "../../../../crates/shiraz-fixes/src/rain.rs"]
pub mod rain;
#[path = "../../../../crates/shiraz-fixes/src/reads.rs"]
pub mod reads;
#[path = "../../../../crates/shiraz-fixes/src/saving.rs"]
pub mod saving;
#[path = "../../../../crates/shiraz-fixes/src/settings_pages.rs"]
pub mod settings_pages;
#[path = "../../../../crates/shiraz-fixes/src/shapes.rs"]
pub mod shapes;
#[path = "../../../../crates/shiraz-fixes/src/trial.rs"]
mod trial;
#[path = "../../../../crates/shiraz-fixes/src/slow_motion.rs"]
pub mod slow_motion;
#[path = "../../../../crates/shiraz-fixes/src/texture_band.rs"]
pub mod texture_band;
#[path = "../../../../crates/shiraz-fixes/src/mesh_room.rs"]
pub mod mesh_room;
#[path = "../../../../crates/shiraz-fixes/src/menus.rs"]
pub mod menus;
#[path = "../../../../crates/shiraz-fixes/src/xess_queue.rs"]
pub mod xess_queue;

pub use fixes::*;
use fixes::{mem, switch};
