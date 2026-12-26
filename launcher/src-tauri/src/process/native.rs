//! Shiraz 3.6: Play starts the native renderer, `native\shiraz-native-start.exe` (native/apps/start/README.md), and only where it cannot start at
//! all on this PC (no card that can draw it, another build of the game, a part missing) Shiraz's other renderer, vodka.exe, with a plain line that
//! says why. `SHIRAZ_RENDERER=current` starts the other renderer at once (docs/SWITCHES.md).

use std::path::Path;
use std::process::{Command, Stdio};

/// What the start ends with where the native renderer cannot start (`native/apps/start/src/main.rs`).
const CANNOT: i32 = 75;
const START: &str = "native/shiraz-native-start.exe";
/// What the start's lines begin with.
const LINE: &str = "shiraz-native ";
/// The message while the shader pack is made.
pub const MAKING: &str = "Preparing Shiraz's shaders for this card (once)";

/// The start of the native renderer in Shiraz's folder `root`, for the game of `config`; `None` where there is none or the switch asks for the other.
pub fn start(root: &Path, config: &crate::config::Config) -> Option<Command> {
    let mut start = start_with(
        root,
        &config.paths.game_dir,
        std::env::var("SHIRAZ_RENDERER").ok().as_deref(),
    )?;
    start.envs(carried(config));
    Some(start)
}

/// What the launcher's settings mean for the native renderer: the console it plays as, the cap on unpacked textures kept on the disk, and the data
/// folder of the other renderer, whose saves and in-game settings the native start copies in once (native/apps/start/src/import.rs).
fn carried(config: &crate::config::Config) -> Vec<(&'static str, String)> {
    let mut all = vec![
        (
            "SHIRAZ_NATIVE_IMPORT_FROM",
            config.paths.data_dir.to_string_lossy().into_owned(),
        ),
        ("DARNER_CONSOLE", config.launch.console.clone()),
    ];
    if let Some(cap) = config.launch.dstorage_cache_gb {
        all.push(("DARNER_DSTORAGE_CACHE_GB", cap.to_string()));
    }
    all
}

fn start_with(root: &Path, game: &Path, asked: Option<&str>) -> Option<Command> {
    if asked.is_some_and(|asked| asked.trim().eq_ignore_ascii_case("current")) {
        return None;
    }
    let exe = root.join(START);
    if !exe.is_file() {
        return None;
    }
    let mut start = super::command(&exe);
    start
        .current_dir(exe.parent()?)
        .arg(game)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Some(start)
}

/// What a line of the start means for the launcher's status.
#[derive(Debug, PartialEq)]
pub enum News {
    /// The shader pack: so many of so many.
    Pack(u64, u64),
    /// The game program runs.
    Started,
    /// Something to show as it is.
    Said(String),
}

/// What the start said, over its run.
#[derive(Debug, Default)]
pub struct Said {
    pub started: bool,
    /// Why it cannot start, as it said.
    pub cannot: Option<String>,
}

impl Said {
    pub fn observe(&mut self, line: &str) -> Option<News> {
        let rest = line.trim().strip_prefix(LINE)?;
        if let Some(why) = rest.strip_prefix("cannot start: ") {
            self.cannot = Some(why.trim().to_owned());
            return None;
        }
        if rest.starts_with("started ") {
            self.started = true;
            return Some(News::Started);
        }
        if let Some(far) = rest.strip_prefix("pack ") {
            let mut numbers = far.split_whitespace().map(str::parse::<u64>);
            if let (Some(Ok(done)), Some(Ok(total)), None) =
                (numbers.next(), numbers.next(), numbers.next())
            {
                return (total > 0).then_some(News::Pack(done.min(total), total));
            }
        }
        if rest.starts_with("making the shader pack") {
            return Some(News::Said(MAKING.to_owned()));
        }
        None
    }

    /// Why Shiraz's other renderer starts instead, after the start ended with `code`: only where the game program never began.
    pub fn fall_back(&self, code: Option<i32>) -> Option<String> {
        (!self.started && code == Some(CANNOT)).then(|| {
            self.cannot
                .clone()
                .unwrap_or_else(|| "the native renderer said nothing".to_owned())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_is_read_line_by_line() {
        let mut said = Said::default();
        assert_eq!(said.observe("shiraz-native card NVIDIA GeForce GTX 1650, driver 32.0, programs for nvidia-32-without-rays"), None);
        assert_eq!(
            said.observe("shiraz-native making the shader pack for nvidia-32-without-rays ..."),
            Some(News::Said(MAKING.to_owned()))
        );
        assert_eq!(
            said.observe("shiraz-native pack 120 26422"),
            Some(News::Pack(120, 26422))
        );
        assert_eq!(said.observe("shiraz-native pack 0 0"), None);
        assert_eq!(said.observe("something else"), None);
        assert!(said.fall_back(Some(CANNOT)).is_some());
        assert_eq!(
            said.observe("shiraz-native started C:\\x\\shiraz-game.exe"),
            Some(News::Started)
        );
        // The game program ran: whatever it ends with, nothing else starts.
        assert_eq!(said.fall_back(Some(CANNOT)), None);
    }

    #[test]
    fn only_a_start_that_cannot_start_falls_back() {
        let mut said = Said::default();
        said.observe("shiraz-native cannot start: GTX 1050 lacks mesh shaders");
        assert_eq!(
            said.fall_back(Some(CANNOT)).as_deref(),
            Some("GTX 1050 lacks mesh shaders")
        );
        assert_eq!(said.fall_back(Some(1)), None);
        assert_eq!(said.fall_back(None), None);
    }

    #[test]
    fn the_console_and_the_saves_folder_are_carried_over() {
        let mut config = crate::config::Config::default();
        config.paths.data_dir = "D:\\data".into();
        let all = carried(&config);
        assert!(
            all.contains(&("DARNER_CONSOLE", "series-s".to_owned())),
            "{all:?}"
        );
        assert!(
            all.contains(&("SHIRAZ_NATIVE_IMPORT_FROM", "D:\\data".to_owned())),
            "{all:?}"
        );
        config.launch.dstorage_cache_gb = Some(0);
        assert!(carried(&config).contains(&("DARNER_DSTORAGE_CACHE_GB", "0".to_owned())));
    }

    #[test]
    fn the_switch_and_a_missing_start_keep_the_other_renderer() {
        let root = tempfile::tempdir().unwrap();
        let game = root.path().join("game");
        assert!(start_with(root.path(), &game, None).is_none());
        std::fs::create_dir_all(root.path().join("native")).unwrap();
        std::fs::write(root.path().join(START), b"").unwrap();
        assert!(start_with(root.path(), &game, None).is_some());
        assert!(start_with(root.path(), &game, Some("current")).is_none());
        assert!(start_with(root.path(), &game, Some("native")).is_some());
    }
}
