//! One game at a time with one set of saves, whichever renderer it is (Shiraz 3.9).
//!
//! Two would each write what they know over what the other one wrote. Both renderers have the file `playing` beside the saves open for as long as they
//! run, and nobody else can open it meanwhile (the native one in `native/crates/darner-pc/src/system/alone.rs`); the launcher looks at it before a start.
//! Windows closes it when the process ends, whichever way it does, and then it is gone.
use std::path::Path;

/// Has the file from now on. `false`: somebody else does.
pub fn hold(title: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        use std::sync::Mutex;
        use std::time::{Duration, Instant};
        const SHARING_VIOLATION: i32 = 32;
        const ACCESS_DENIED: i32 = 5;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        static HELD: Mutex<Vec<std::fs::File>> = Mutex::new(Vec::new());
        let until = Instant::now() + Duration::from_secs(if cfg!(test) { 0 } else { 3 });
        loop {
            let opened = std::fs::File::options().write(true).create(true).truncate(true).share_mode(0).custom_flags(DELETE_ON_CLOSE).open(title.join("playing"));
            match opened {
                Ok(file) => {
                    HELD.lock().unwrap_or_else(|e| e.into_inner()).push(file);
                    return true;
                }
                // (The one before may just be about to end.)
                Err(e) if matches!(e.raw_os_error(), Some(SHARING_VIOLATION | ACCESS_DENIED)) => {
                    if Instant::now() >= until {
                        tracing::warn!("saves: another Shiraz plays with these saves already: what the two save goes over one another");
                        return false;
                    }
                }
                Err(e) => {
                    tracing::warn!("saves: nobody can say whether another Shiraz plays with them: {e}");
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        true
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_second_one_does_not_get_it() {
        let at = std::env::temp_dir().join(format!("shiraz-playing-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        assert!(super::hold(&at) && at.join("playing").is_file());
        assert!(!super::hold(&at));
    }
}
