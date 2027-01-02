//! Fixes in the game's own code (build 1.0.2.1) for where it stops itself, reads what is gone, or stands still. The console seldom gets there; a PC
//! with a slow disk, a full card or another number of cores does. Both renderers use them: this folder is compiled into `shiraz-fixes` for Default
//! (`crates/shiraz-fixes`) and into the crate of the same name for Native (`native/crates/shiraz-fixes`), each over its own loader.
//!
//! Each names the code it changes by length and sum ([`code::Code`]) and leaves it alone where it is other code: another build, or a place that
//! something else in Shiraz changed first. Each has a switch in the environment to leave it out (docs/SWITCHES.md), and none is a setting.
//!
//! From Mandy classic (`apps/leonida`, 2026-12-27, GPL-3.0-or-later; docs/CREDITS.md): the finds, the places and most of the code are its authors'.
//! Shiraz put them into one crate, made the order one place ([`install`]) and left out what changes the look. Those of [`guard`] are from Bedrock.

mod broken_halves;
pub mod cars_in_view;
mod child_guard;
pub(crate) mod code;
mod constant_room;
mod detail_points;
mod draw_records;
mod drawn_beside;
mod from_native;
mod give_back_room;
mod gone_things;
mod guard;
mod in_place;
mod job_room;
mod jobpool;
mod known_faults;
mod late_mark;
mod late_pass;
mod light_cache;
mod late_unsubscribe;
mod list_search;
mod loading;
mod many_doors;
pub(crate) mod mem;
mod menu_pages;
mod missing_part;
mod more_room;
mod nearest_vehicle;
mod no_model;
mod no_type;
mod no_write_back;
mod nobody_there;
pub(crate) mod place;
mod pool_take;
mod record_sets;
mod reset_pass;
mod save_wait;
mod script_end;
mod script_reads;
mod slot_pools;
mod sound_effects;
mod spare_jobs;
mod step_locks;
pub(crate) mod switch;
mod tables;
mod task_end;
mod texture_room;
mod vehicle_buffers;
mod water_clock;
mod wheel_contacts;
mod world_clear;

/// The BLAKE3 of the one program the places are known in (1.0.2.1).
pub const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// What the program that installs the fixes already does itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Has {
    /// Nothing of them (Default).
    None,
    /// Room of its own for what a frame draws with: the draw records, the materials' constants and the lists of textures (Native).
    DrawRoom,
}

/// Puts the fixes in their places in the program mapped at `base`, whose file has the BLAKE3 `blake3_hex`; none in another build. Last of all that
/// changes the program, before any of its code runs.
pub fn install(blake3_hex: &str, base: usize, has: Has) {
    if blake3_hex != BUILD {
        tracing::warn!("the fixes in the game's own code are for build 1.0.2.1: none is placed in this one");
        return;
    }
    let mut fixes: Vec<(&str, fn(&str, usize))> = vec![
        ("jobpool", jobpool::install),
        ("job_room", job_room::install),
        ("in_place", in_place::install),
        ("known_faults", known_faults::install),
        ("script_reads", script_reads::install),
        ("gone_things", gone_things::install),
        ("nobody_there", nobody_there::install),
        ("menu_pages", menu_pages::install),
        ("give_back_room", give_back_room::install),
        ("more_room", more_room::install),
        ("vehicle_buffers", vehicle_buffers::install),
        ("save_wait", save_wait::install),
        ("pool_take", pool_take::install),
        ("child_guard", child_guard::install),
        ("late_unsubscribe", late_unsubscribe::install),
        ("slot_pools", slot_pools::install),
        ("list_search", list_search::install),
        ("detail_points", detail_points::install),
        ("spare_jobs", spare_jobs::install),
        ("late_mark", late_mark::install),
        ("world_clear", world_clear::install),
        ("wheel_contacts", wheel_contacts::install),
        ("late_pass", late_pass::install),
        ("light_cache", light_cache::install),
        ("texture_room", texture_room::install),
        ("reset_pass", reset_pass::install),
        ("broken_halves", broken_halves::install),
        ("missing_part", missing_part::install),
        ("script_end", script_end::install),
        ("many_doors", many_doors::install),
        ("nearest_vehicle", nearest_vehicle::install),
        ("no_model", no_model::install),
        ("no_type", no_type::install),
        ("task_end", task_end::install),
        ("step_locks", step_locks::install),
        ("sound_effects", sound_effects::install),
        ("loading", loading::install),
        ("water_clock", water_clock::install),
        ("cars_in_view", cars_in_view::install),
        ("menu_button", crate::menu_button::install),
        ("saving", crate::saving::install),
        ("workers", crate::workers::install),
    ];
    if has == Has::None {
        fixes.extend([
            ("draw_records", draw_records::install as fn(&str, usize)),
            ("constant_room", constant_room::install),
            ("record_sets", record_sets::install),
            ("from_native", from_native::install),
            ("no_write_back", no_write_back::install),
        ]);
    }
    if has == Has::DrawRoom {
        // (It changes how the light around a shop's shelves looks: Default's stays as it is.)
        fixes.push(("drawn_beside", drawn_beside::install));
    }
    crate::look::install(blake3_hex, base);
    for (_, install) in &fixes {
        install(blake3_hex, base);
    }
    tracing::info!("fixes in the game's own code: {} looked for their places ({})", fixes.len(), names(&fixes));
    if let Err(e) = std::thread::Builder::new().name("shiraz fixes".into()).spawn(tell) {
        tracing::warn!("the fixes in the game's own code: what they did is not told: {e}");
    }
}

fn names(fixes: &[(&str, fn(&str, usize))]) -> String {
    fixes.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
}

/// Writes in the log, now and then, what those did that cannot write it where they stand.
fn tell() {
    let notices =
        [list_search::notice, detail_points::notice, spare_jobs::notice, known_faults::notice, script_reads::notice, gone_things::notice, give_back_room::notice];
    let mut frames = None;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        save_wait::look(&mut frames);
        for line in notices.iter().filter_map(|notice| notice()) {
            tracing::warn!("{line}");
        }
    }
}
