//! Shiraz 3.9: the two renderers' settings kept alike. Each has a `settings.ini` of its own, which its F10 menu writes. The launcher's Settings write
//! the Default renderer's, and until 3.8 the native one was given that file once, before its first start, and never again: nothing picked in the
//! launcher after that day reached it, and nothing picked in its F10 reached the launcher.
//!
//! Now both files are brought together whenever the launcher reads or saves settings and before each start ([`bring_together`]). What each side had
//! after the last time is kept beside the native file ([`KEPT`]), so a change is known by its side: it goes to the other one. Where both changed the
//! same option, the file written last wins. An option or a value only one renderer has stays where it is.
//!
//! Three options are the launcher's own for the Default renderer (it passes them on at the start) and lines of the native file: the resolution,
//! skipping the intro, and the texture LOD bias. They take part in the same way.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;

use crate::config::{Config, LaunchOptions};
use crate::settings::{self, DEFAULT, Values};

#[allow(dead_code)]
#[path = "../../../native/crates/darner-game/src/settings.rs"]
mod native;

/// Beside the native `settings.ini`: what both sides had when they were last brought together.
const KEPT: &str = "shared-settings.json";
/// The launcher's own options with a line in the native file.
const LAUNCH: [&str; 3] = ["resolution", "skip_intro", "mip_bias"];

/// An option both renderers have.
struct Shared {
    /// Its key in the Default renderer's file (or its name in [`LAUNCH`]).
    key: &'static str,
    theirs: &'static native::Setting,
}

fn shared() -> Vec<Shared> {
    let of = |key: &'static str| {
        let now = native::renamed_key(key).unwrap_or(key);
        native::SETTINGS.iter().find(|s| s.key == now).map(|theirs| Shared { key, theirs })
    };
    let files = settings::SETTINGS.iter().filter(|s| !s.at_launch() && !s.ini_only()).map(|s| s.key);
    files.chain(LAUNCH).filter_map(of).collect()
}

/// The native choice with this text.
fn choice(of: &native::Setting, text: &str) -> Option<&'static str> {
    of.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text)).map(|c| c.text)
}

/// What the launcher's `value` is in the native file; none: the native renderer has nothing like it.
fn to_native(of: &Shared, value: &str) -> Option<&'static str> {
    if value == DEFAULT {
        return Some(DEFAULT);
    }
    let value = match (of.key, value) {
        ("exposure", "off") => "0.0",
        _ => native::carried_value(of.theirs.key, value).unwrap_or(value),
    };
    choice(of.theirs, value)
}

/// What the native file's `value` is in the launcher; none: only the native renderer has it.
fn to_launcher(of: &Shared, value: &str) -> Option<&'static str> {
    if of.key == "skip_intro" {
        // (Nothing chosen leaves the films in there. `all` leaves out more than the launcher has a word for.)
        return Some(if value == "on" || value == "all" { "on" } else { "off" });
    }
    if value == DEFAULT {
        return Some(DEFAULT);
    }
    match (of.key, value) {
        ("exposure", "0.0") => return Some("off"),
        ("mip_bias", "off") => return Some(DEFAULT),
        // (A number, and not what follows the upscaler.)
        ("mip_bias", _) => return choice(of.theirs, value).filter(|v| v.parse::<f32>().is_ok()),
        _ => {}
    }
    let ours = settings::SETTINGS.iter().find(|s| s.key == of.key)?;
    ours.choices.iter().find(|c| c.text.eq_ignore_ascii_case(value)).map(|c| c.text)
}

/// The launcher's own three, as they would stand in a file.
fn launch_values(launch: &LaunchOptions) -> [(&'static str, String); 3] {
    let bias = launch.mip_bias.map_or(0.0, |b| (b.clamp(-3.0, 3.0) * 4.0).round() / 4.0);
    let bias = if bias == 0.0 { DEFAULT.to_owned() } else { bias.to_string() };
    let intro = if launch.skip_intro { "on" } else { "off" };
    [("resolution", launch.resolution.clone()), ("skip_intro", intro.to_owned()), ("mip_bias", bias)]
}

fn set_launch(launch: &mut LaunchOptions, key: &str, value: &str) {
    match key {
        "resolution" => value.clone_into(&mut launch.resolution),
        "skip_intro" => launch.skip_intro = value == "on",
        _ => launch.mip_bias = value.parse().ok(),
    }
}

/// The native renderer's folder for saves and settings, as its programs find it (`native/crates/darner-core/src/config.rs`): `native` is the folder
/// they lie in.
pub fn native_data(native: &Path) -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("SHIRAZ_NATIVE_DATA_DIR")
        .or_else(|| Some(native.join("data")).filter(|dir| dir.is_dir()))
        .or_else(|| Some(set("LOCALAPPDATA")?.join("Shiraz").join("native").join("data")))
}

/// A line's key and value.
fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    Some((native::renamed_key(key).unwrap_or(key), value.split([';', '#']).next()?.trim()))
}

/// The native file's values of its known options; what is not there is at its default.
fn native_values(text: &str) -> BTreeMap<&'static str, &'static str> {
    let mut all = BTreeMap::new();
    for (key, value) in text.trim_start_matches('\u{feff}').lines().filter_map(entry) {
        let Some(of) = native::SETTINGS.iter().find(|s| s.key == key) else { continue };
        let value = native::carried_value(key, value).unwrap_or(value);
        let number = || value.parse::<f64>().ok().and_then(|n| of.choices.iter().find(|c| (c.value - n).abs() < 1e-4)).map(|c| c.text);
        if value.eq_ignore_ascii_case(DEFAULT) {
            all.remove(of.key);
        } else if let Some(value) = choice(of, value).or_else(number) {
            all.insert(of.key, value);
        }
    }
    all
}

/// `text` with each of `changes` in the place of the option's last line, or at the end of its section. All else stays.
fn with(text: &str, changes: &[(&'static native::Setting, &str)]) -> String {
    let (bom, source) = text.strip_prefix('\u{feff}').map_or(("", text), |source| ("\u{feff}", source));
    let newline = if source.contains("\r\n") || source.is_empty() { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    for (of, value) in changes {
        let line = format!("{} = {value}", of.key);
        if let Some(at) = lines.iter().rposition(|l| entry(l).is_some_and(|(key, _)| key == of.key)) {
            lines[at] = line;
            continue;
        }
        let header = if of.page == native::Page::Picture { "[picture]" } else { "[untested]" };
        let Some(start) = lines.iter().position(|l| l.trim().eq_ignore_ascii_case(header)) else {
            if lines.last().is_some_and(|l| !l.is_empty()) {
                lines.push(String::new());
            }
            lines.extend([header.to_owned(), line]);
            continue;
        };
        let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |n| start + 1 + n);
        let after = (start + 1..end).rev().find(|&i| entry(&lines[i]).is_some()).unwrap_or(start);
        lines.insert(after + 1, line);
    }
    format!("{bom}{}{newline}", lines.join(newline))
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct Kept {
    launcher: BTreeMap<String, String>,
    native: BTreeMap<String, String>,
}

fn written(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Brings the settings of the launcher (the Default renderer's file in `data`, and `config`, which is kept in `base`) and the native renderer's (in
/// `theirs`) together. Without a native file there is nothing to do, unless `create`: then the native renderer is about to start and gets one, the
/// Default renderer's with these values. The file of the config is written here where it changed.
pub fn bring_together(config: &mut Config, base: &Path, data: &Path, theirs: &Path, create: bool) -> Result<()> {
    let native_file = settings::path(theirs);
    if native_file == settings::path(data) || (!create && !native_file.is_file()) {
        return Ok(());
    }
    let is_new = !native_file.is_file();
    let before = settings::read_optional(&settings::path(if is_new { data } else { theirs }))?;
    let mut mine: BTreeMap<String, String> = settings::load(data)?;
    mine.extend(launch_values(&config.launch).map(|(key, value)| (key.to_owned(), value)));
    let native = native_values(&before);
    // Optical flow is the Default renderer's alone. Its line in the native file is FSR's, the nearest there, but no generator takes the place of the
    // one that was picked: the native renderer starts without generated frames and the log says why (`process/native.rs`).
    let is = |key: &str| mine.get(key).map_or(DEFAULT, String::as_str);
    config.flow_picked = matches!(is("frame_generator"), "flow" | "neural") && !matches!(is("frame_generation"), "off" | DEFAULT);

    let kept_at = native_file.with_file_name(KEPT);
    let kept: Option<Kept> = std::fs::read(&kept_at).ok().filter(|_| !is_new).and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let ours_written = |key: &str| {
        let file = if LAUNCH.contains(&key) { base.join("launcher-config.json") } else { settings::path(data) };
        written(&file)
    };
    let their_time = written(&native_file);
    // (With no time for one of them the launcher's counts.)
    let native_is_newer = |key: &str| ours_written(key).zip(their_time).is_some_and(|(ours, theirs)| theirs > ours);

    let (mut to_them, mut to_us, mut launch_changed) = (Vec::new(), Values::new(), false);
    let mut now = Kept::default();
    for of in shared() {
        let ours = mine.get(of.key).map_or(DEFAULT, String::as_str);
        let there = native.get(of.theirs.key).copied().unwrap_or(DEFAULT);
        let was = |side: fn(&Kept) -> &BTreeMap<String, String>| kept.as_ref().map(|k| side(k).get(of.key).map_or(DEFAULT, String::as_str));
        let native_wins = match (was(|k| &k.launcher), was(|k| &k.native)) {
            (Some(ours_was), Some(there_was)) => match (ours != ours_was, there != there_was) {
                (false, false) => None,
                (true, false) => Some(false),
                (false, true) => Some(true),
                (true, true) => Some(native_is_newer(of.key)),
            },
            // The first time: what is set in the launcher counts. The native file has old copies of it, so its own word counts only where the
            // launcher has none and it was written last.
            _ => Some(!is_new && ours == DEFAULT && native_is_newer(of.key)),
        };
        let (mut ours_now, mut there_now) = (ours.to_owned(), there);
        match native_wins {
            Some(false) if to_launcher(&of, there) != Some(ours) => {
                if let Some(value) = to_native(&of, ours).filter(|v| *v != there) {
                    to_them.push((of.theirs, value));
                    there_now = value;
                }
            }
            Some(true) if to_native(&of, ours) != Some(there) => {
                if let Some(value) = to_launcher(&of, there).filter(|v| *v != ours) {
                    if LAUNCH.contains(&of.key) {
                        set_launch(&mut config.launch, of.key, value);
                        launch_changed = true;
                    } else {
                        to_us.insert(of.key.to_owned(), value.to_owned());
                    }
                    value.clone_into(&mut ours_now);
                }
            }
            _ => {}
        }
        now.launcher.insert(of.key.to_owned(), ours_now);
        now.native.insert(of.key.to_owned(), there_now.to_owned());
    }
    if is_new || !to_them.is_empty() {
        settings::atomic_write(&native_file, with(&before, &to_them).as_bytes())?;
    }
    if !to_us.is_empty() {
        settings::save(data, &to_us)?;
    }
    if launch_changed {
        config.save(base)?;
    }
    let now = serde_json::to_vec_pretty(&now)?;
    if std::fs::read(&kept_at).ok().as_ref() != Some(&now) {
        settings::atomic_write(&kept_at, &now)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pc {
        _dir: tempfile::TempDir,
        base: PathBuf,
        data: PathBuf,
        theirs: PathBuf,
        config: Config,
    }

    impl Pc {
        fn new() -> Pc {
            let dir = tempfile::tempdir().unwrap();
            let at = |name: &str| dir.path().join(name);
            let config = Config { launch: LaunchOptions { skip_intro: false, ..Default::default() }, ..Default::default() };
            Pc { base: at("base"), data: at("data"), theirs: at("native data"), config, _dir: dir }
        }

        fn pick(&mut self, key: &str, value: &str) {
            settings::save(&self.data, &Values::from([(key.into(), value.into())])).unwrap();
        }

        /// F10 on Native: only that line is another.
        fn f10(&self, key: &str, value: &str) {
            let of = native::SETTINGS.iter().find(|s| s.key == key).unwrap();
            let path = settings::path(&self.theirs);
            let text = std::fs::read_to_string(&path).unwrap();
            settings::atomic_write(&path, with(&text, &[(of, value)]).as_bytes()).unwrap();
        }

        fn together(&mut self, create: bool) {
            bring_together(&mut self.config, &self.base, &self.data, &self.theirs, create).unwrap();
        }

        fn native(&self, key: &str) -> String {
            let text = std::fs::read_to_string(settings::path(&self.theirs)).unwrap();
            native_values(&text).get(key).copied().unwrap_or(DEFAULT).to_owned()
        }

        fn launcher(&self, key: &str) -> String {
            settings::load(&self.data).unwrap().get(key).cloned().unwrap_or(DEFAULT.to_owned())
        }

        fn at(&self, native: bool, secs: u64) {
            let path = settings::path(if native { &self.theirs } else { &self.data });
            let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000 + secs);
            std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
        }
    }

    /// Every choice of every setting the launcher offers has its line in the native file, and means the same when it comes back.
    #[test]
    fn each_choice_of_the_launcher_reaches_the_native_file_and_comes_back() {
        let all = shared();
        for def in settings::SETTINGS.iter().filter(|s| !s.at_launch() && !s.ini_only()) {
            let Some(of) = all.iter().find(|of| of.key == def.key) else {
                assert_eq!(def.key, "bounce_light", "{} has no counterpart in the native renderer", def.key);
                continue;
            };
            for c in def.choices {
                let there = to_native(of, c.text).unwrap_or_else(|| panic!("{} = {} has none", def.key, c.text));
                // (The optical flow is the Default renderer's own; FSR's takes its place.)
                let back = if (def.key, c.text) == ("frame_generator", "flow") { "fsr" } else { c.text };
                assert_eq!(to_launcher(of, there), Some(back), "{} = {}", def.key, c.text);
            }
        }
        let resolution = settings::SETTINGS.iter().find(|s| s.key == "resolution").unwrap();
        let of = all.iter().find(|of| of.key == "resolution").unwrap();
        assert!(resolution.choices.iter().all(|c| to_native(of, c.text) == Some(c.text)));
    }

    /// Auto is a line in neither file, so each renderer goes by its own. 3.9 drew two thirds in one and half in the other, which is what the launcher
    /// shows beside it (`renderScales` in `controls.ts`).
    #[test]
    fn nothing_picked_is_the_same_upscaler_mode_in_both() {
        let ours = settings::SETTINGS.iter().find(|s| s.key == "upscaler_mode").unwrap().target.layer_default();
        let theirs = native::SETTINGS.iter().find(|s| s.key == "upscaler_mode").unwrap().target.layer_default();
        assert_eq!((ours, theirs), (Some("performance"), Some("performance")));
        assert!(include_str!("../../src/controls.ts").contains("['default', 0.5]"));
    }

    /// 3.8 on the user's PC: the native file is an old copy, and the launcher's picks since never reached it.
    #[test]
    fn what_is_set_in_the_launcher_counts_the_first_time() {
        let mut pc = Pc::new();
        pc.pick("upscaler", "xess");
        pc.pick("frame_generator", "xess");
        std::fs::create_dir_all(settings::path(&pc.theirs).parent().unwrap()).unwrap();
        std::fs::copy(settings::path(&pc.data), settings::path(&pc.theirs)).unwrap();
        pc.pick("upscaler", "off");
        pc.pick("frame_generator", "ditto");
        pc.pick("frame_generation", "2x");
        pc.config.launch.skip_intro = true;
        // (Also with the native file written last.)
        pc.at(true, 9);
        pc.at(false, 5);
        pc.together(false);
        assert_eq!(["upscaler", "frame_generator", "frame_generation", "skip_intro"].map(|k| pc.native(k)), ["off", "ditto", "2x", "on"]);
        assert_eq!(["upscaler", "frame_generator", "frame_generation"].map(|k| pc.launcher(k)), ["off", "ditto", "2x"]);
    }

    #[test]
    fn a_change_goes_to_the_other_side_whichever_side_it_is_made_on() {
        let mut pc = Pc::new();
        pc.pick("upscaler_mode", "balanced");
        pc.together(false);
        assert!(!settings::path(&pc.theirs).exists(), "no native renderer in use");
        pc.together(true);
        assert_eq!(pc.native("upscaler_mode"), "balanced");
        // F10 on Native.
        pc.f10("upscaler_mode", "performance");
        pc.f10("draw_distance", "50%");
        pc.f10("resolution", "1600x900");
        pc.f10("resolution", "1280x720");
        pc.f10("skip_intro", "all");
        pc.together(false);
        assert_eq!((pc.launcher("upscaler_mode"), pc.launcher("draw_scale")), ("performance".to_owned(), "50%".to_owned()));
        assert_eq!((pc.config.launch.resolution.as_str(), pc.config.launch.skip_intro), ("1280x720", true));
        assert_eq!(Config::load(&pc.base).unwrap().launch.resolution, "1280x720");
        // The launcher, back to the default: that is a change too.
        pc.pick("upscaler_mode", DEFAULT);
        pc.config.launch.resolution = "1920x1080".into();
        pc.together(false);
        assert_eq!([pc.native("upscaler_mode"), pc.native("resolution"), pc.native("skip_intro")], ["default", "1920x1080", "all"]);
        assert_eq!(pc.native("draw_distance"), "50%");
    }

    #[test]
    fn of_two_changes_of_one_option_the_last_one_counts() {
        for (native_last, want) in [(true, "fsr"), (false, "xess")] {
            let mut pc = Pc::new();
            pc.together(true);
            pc.pick("upscaler", "xess");
            pc.f10("upscaler", "fsr");
            pc.at(true, if native_last { 9 } else { 5 });
            pc.at(false, if native_last { 5 } else { 9 });
            pc.together(false);
            assert_eq!([pc.native("upscaler"), pc.launcher("upscaler")], [want, want]);
        }
    }

    #[test]
    fn what_only_one_renderer_has_stays_and_moves_nothing() {
        let mut pc = Pc::new();
        pc.pick("upscaler", "fsr");
        pc.together(true);
        pc.f10("frame_generation", "5x");
        pc.f10("frame_generator", "dlss");
        for _ in 0..2 {
            pc.together(false);
            assert_eq!([pc.native("frame_generation"), pc.launcher("frame_generation")], ["5x", "default"]);
            assert_eq!([pc.native("frame_generator"), pc.launcher("frame_generator")], ["dlss", "default"]);
        }
        // A pick in the launcher afterwards is the newest again.
        pc.pick("frame_generation", "2x");
        pc.together(false);
        assert_eq!(pc.native("frame_generation"), "2x");
        // The optical flow is not the native renderer's: FSR's there, and the pick stays.
        pc.pick("frame_generator", "flow");
        for _ in 0..2 {
            pc.together(false);
            assert_eq!([pc.native("frame_generator"), pc.launcher("frame_generator")], ["fsr", "flow"]);
            assert!(pc.config.flow_picked, "and Native is told to make none");
        }
        pc.pick("frame_generator", "ditto");
        pc.together(false);
        assert!(!pc.config.flow_picked);
    }

    #[test]
    fn lines_nobody_shares_and_comments_stay_as_they_are() {
        let mut pc = Pc::new();
        let text = "; mine\n[picture]\nupscaler = fsr ; note\nbind_a = b\nlod_scale = 0.5\n\n[untested]\nwater_quality = low\n";
        settings::atomic_write(&settings::path(&pc.theirs), text.as_bytes()).unwrap();
        pc.pick("upscaler", "xess");
        pc.pick("tree_quality", "low");
        pc.together(false);
        let text = std::fs::read_to_string(settings::path(&pc.theirs)).unwrap();
        assert!(text.starts_with("; mine\n[picture]\nupscaler = xess\nbind_a = b\n"), "{text}");
        assert!(text.ends_with("tree_quality = low\n") && !text.contains('\r'), "{text}");
    }
}
