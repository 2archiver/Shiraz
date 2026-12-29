//! Shiraz's own menu (F10) and performance panel (F9), as Shiraz 3.5 had them, over the native renderer's settings and numbers.
mod font;
pub(crate) mod menu_look;
pub(crate) mod panel;
#[path = "../../../../../../crates/shiraz-fixes/src/palette.rs"]
mod palette;
#[path = "../../../../../../crates/shiraz-fixes/src/f9.rs"]
pub(crate) mod perf_look;
