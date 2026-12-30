//! Shiraz 4.1: names stay out of the logs. People send their logs around as they are, and paths with the name of their Windows account are all over
//! them. Whatever goes into a log, a crash report or the launcher's Console page goes through here first.
//!
//! What a line loses: the name behind `Users` (`<users>`), also the short form Windows makes of it; the account's and the PC's name wherever they
//! stand; the way from the drive to Shiraz's folder and to the game's (`E:\<shiraz>\native`, `D:\<game>\data`), which can hold a name too; a
//! company's name behind `OneDrive - `; the number Windows knows an account by; mail and network addresses. Everything else stays: the card, the
//! driver, versions, and paths inside Shiraz and the game. Only text changes, never a path that is used.
//!
//! It is on always. It asks nothing of the disk, holds no lock, and allocates nothing while it looks through a text ([`Names::parts`]), so a crash
//! report can use it too. The launcher and the Native renderer have this file by its path; it needs nothing but the standard library.
use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicPtr, Ordering};

/// What stands in a name's place.
pub const NAME: &str = "<users>";
const PC: &str = "<pc>";
/// Shiraz's own folder, and the game's.
pub const SHIRAZ: &str = "<shiraz>";
pub const GAME: &str = "<game>";

const SEPARATORS: [char; 2] = ['/', '\\'];

/// A folder that is looked for by its whole path.
#[derive(Clone)]
struct Folder {
    /// Its parts in small letters (`c:`, `users`, the name).
    parts: Vec<Vec<char>>,
    /// So many of them stay; `shown` stands for the others.
    keep: usize,
    shown: &'static str,
}

/// A name that is looked for wherever it stands.
#[derive(Clone)]
struct Word {
    name: Vec<char>,
    shown: &'static str,
    /// Not outside of paths: it may be a word like any other there.
    only_in_paths: bool,
}

/// What is looked for.
#[derive(Clone, Default)]
pub struct Names {
    /// The longest first, in both.
    folders: Vec<Folder>,
    words: Vec<Word>,
}

/// First names and account names that logs have as ordinary words. (A name behind `Users` goes also where it is one of these.)
const COMMON: &[&str] = &[
    "account", "ace", "action", "admin", "administrator", "alpha", "amber", "amd", "angel", "april", "arc", "archer", "art", "asus", "august", "auto",
    "back", "base", "basil", "bass", "bay", "beta", "bill", "bit", "black", "blaze", "block", "blue", "bob", "bot", "box", "brook", "buffer", "build",
    "cache", "card", "carol", "carter", "case", "cash", "chance", "chase", "chip", "christian", "city", "clay", "client", "cliff", "cloud", "cole",
    "computer", "cooper", "core", "crash", "crew", "dale", "data", "dawn", "day", "dean", "default", "dell", "delta", "desktop", "dev", "developer",
    "device", "disk", "domain", "drake", "draw", "drew", "drive", "driver", "earl", "echo", "eve", "faith", "fast", "file", "finn", "fire", "fisher",
    "flash", "ford", "forest", "frame", "frank", "free", "game", "gamer", "games", "gaming", "gene", "gift", "ginger", "glen", "gold", "grace", "grant",
    "gray", "green", "guest", "guy", "hazel", "heath", "home", "hope", "host", "hunter", "input", "intel", "iris", "ivy", "jack", "jade", "jay", "jet",
    "job", "josh", "joy", "june", "junior", "king", "lane", "laptop", "lead", "lee", "lenovo", "level", "light", "lily", "line", "list", "load",
    "local", "log", "low", "lucia", "luna", "main", "major", "map", "march", "mark", "mask", "mason", "master", "matrix", "max", "may", "media",
    "melody", "mercy", "mia", "miles", "miller", "min", "mode", "msi", "music", "name", "native", "new", "nick", "nova", "nvidia", "object", "office",
    "old", "olive", "opal", "owner", "page", "paige", "paris", "parker", "pass", "pat", "patch", "path", "pearl", "penny", "pete", "photo", "pierce",
    "piper", "play", "player", "pool", "porter", "power", "preset", "private", "pro", "process", "public", "queen", "queue", "rain", "ram", "raul",
    "ray", "read", "reed", "render", "rich", "river", "rob", "robin", "rock", "rocky", "root", "rose", "ruby", "run", "rusty", "sage", "sandy", "save",
    "server", "set", "shader", "shadow", "shiraz", "skip", "sky", "skylar", "slate", "sol", "sonny", "sound", "star", "steam", "sterling", "stone",
    "storage", "store", "storm", "stream", "sue", "summer", "sun", "sunny", "system", "tab", "tanner", "taylor", "temp", "test", "tester", "texture",
    "thread", "tile", "time", "title", "tony", "tray", "trip", "true", "turner", "usb", "user", "users", "van", "version", "view", "violet", "vodka",
    "wade", "walker", "ward", "water", "wave", "way", "west", "will", "win", "window", "windows", "winter", "wood", "work", "workgroup", "world",
    "write", "xbox", "young", "zone",
];

/// Folders behind `Users` that are nobody's.
const NOBODYS: &[&str] = &["public", "default", "default user", "all users"];

fn small(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Whether `text` begins with `name` (in small letters), however it is written: where it ends then.
fn begins(text: &str, name: &[char]) -> Option<usize> {
    let mut left = name.iter();
    let mut wanted = left.next()?;
    for (at, c) in text.char_indices() {
        for c in c.to_lowercase() {
            if c != *wanted {
                return None;
            }
            match left.next() {
                Some(next) => wanted = next,
                None => return Some(at + text[at..].chars().next().map_or(0, char::len_utf8)),
            }
        }
    }
    None
}

fn begins_ascii(text: &str, small: &str) -> bool {
    text.as_bytes().get(..small.len()).is_some_and(|b| b.eq_ignore_ascii_case(small.as_bytes()))
}

/// Whether `before` ends with a change of colour (`ESC [ 2 m`), as lines for a console have them. Its `m` is no letter of a word.
fn colour_ends(before: &str) -> bool {
    before.strip_suffix('m').is_some_and(|b| b.trim_end_matches(|c: char| c.is_ascii_digit() || c == ';').ends_with("\x1b["))
}

fn last(text: &str) -> Option<char> {
    text.chars().next_back()
}

/// Whether a part of a path can end where `rest` begins. (`Alice2` and `Alice.bak` are other names than `Alice`.)
fn part_ends(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None => true,
        Some('.') => chars.next().is_none_or(char::is_whitespace),
        Some(c) => !c.is_alphanumeric() && !matches!(c, '_' | '-' | '~' | '$' | '@' | '&' | '+' | '#' | '%' | '!'),
    }
}

/// Whether what follows `before` lies in a path that begins at a drive, a device or another PC. (Asset folders like `data/users/` do not, nor does what
/// comes behind a path.)
fn in_path(before: &str) -> bool {
    let line = before.rfind(['"', '\n', '\r', '\t', '\0', '<', '>', '|', '*']).map_or(before, |at| &before[at + 1..]);
    let Some(nearest) = line.rfind(SEPARATORS) else { return false };
    if line[nearest..].contains([',', ';', '=', ':', ')']) {
        return false;
    }
    // (A path has one kind of them, so another kind is another path's.)
    let kind = &line[nearest..=nearest];
    line.char_indices().any(|(at, c)| match c {
        ':' => {
            let (front, behind) = (&line[..at], &line[at + 1..]);
            behind.starts_with(kind) && {
                let mut back = front.chars().rev();
                back.next().is_some_and(|c| c.is_ascii_alphabetic()) && back.next().is_none_or(|c| !c.is_alphanumeric())
            }
        }
        '/' | '\\' => {
            let (front, behind) = (&line[..at], &line[at + 1..]);
            (line[at..].starts_with(kind) && behind.starts_with(kind) && !front.ends_with(|c: char| c.is_alphanumeric() || c == ':' || SEPARATORS.contains(&c)))
                || (begins_ascii(behind, "device\\") && !front.ends_with(char::is_alphanumeric))
        }
        _ => false,
    })
}

impl Folder {
    /// `None` for a folder with nothing above it: that is a word like any other.
    fn new(path: &str, shown: &'static str, whole: bool) -> Option<Folder> {
        let parts: Vec<Vec<char>> = path.trim().split(SEPARATORS).filter(|p| !p.is_empty() && !matches!(*p, "?" | ".")).map(small).collect();
        let keep = if !whole { parts.len().checked_sub(1)? } else { usize::from(parts.first()?.ends_with(&[':'])) };
        (parts.len() >= 2).then_some(Folder { parts, keep, shown })
    }

    /// Whether `text` begins with it: from where to where `shown` goes in.
    fn at(&self, text: &str) -> Option<(usize, usize)> {
        let (mut at, mut from) = (0, 0);
        for (i, part) in self.parts.iter().enumerate() {
            if i > 0 {
                // (Paths in quotes have each separator twice.)
                let behind = text[at..].trim_start_matches(SEPARATORS);
                if behind.len() == text.len() - at {
                    return None;
                }
                at = text.len() - behind.len();
            }
            if i == self.keep {
                from = at;
            }
            at += begins(&text[at..], part)?;
        }
        part_ends(&text[at..]).then_some((from, at))
    }
}

/// How long the name is that `rest` begins with, the text behind `Users\`.
fn name_there(rest: &str) -> usize {
    let mut end = rest.len();
    let mut chars = rest.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let over = match c {
            // (What no account's name can have in it, and what closes a path in a line.)
            '/' | '\\' | '"' | '\r' | '\n' | '\t' | '\0' | '<' | '>' | '|' | '?' | '*' | ',' | ';' | '=' | '(' | ')' | '[' | ']' | '{' | '}' => true,
            '\'' => chars.peek().is_none_or(|(_, c)| !c.is_alphanumeric()),
            ':' => {
                // (`C:\Users\Alice and D:\x`: the next path's drive is not the name's.)
                let front = &rest[..at];
                end = match front.char_indices().next_back() {
                    Some((drive, d)) if d.is_ascii_alphabetic() && front[..drive].ends_with(' ') => drive,
                    _ => at,
                };
                break;
            }
            _ => false,
        };
        if over {
            end = at;
            break;
        }
    }
    rest[..end].trim_end().len()
}

/// The name of a profile's folder in `text`, which begins with a part of a path: from, to.
fn behind_users(before: &str, text: &str) -> Option<(usize, usize)> {
    let root = ["users", "home", "documents and settings"].into_iter().find(|r| begins_ascii(text, r))?;
    let rest = text[root.len()..].trim_start_matches(SEPARATORS);
    let from = text.len() - rest.len();
    if from == root.len() {
        return None;
    }
    let above = before.trim_end_matches(SEPARATORS);
    if above.len() == before.len() {
        return None;
    }
    // (`C:\Users`, `/home`; or further down, behind a drive.)
    if !last(above).is_none_or(|c| c == ':' || !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))) && !in_path(before) {
        return None;
    }
    if above.ends_with("http:") || above.ends_with("https:") || rest.starts_with(NAME) || rest.starts_with("<user>") {
        return None;
    }
    let len = name_there(rest);
    let name = &rest[..len];
    if len == 0 || matches!(name, "." | "..") || NOBODYS.iter().any(|n| name.eq_ignore_ascii_case(n)) {
        return None;
    }
    Some((from, from + len))
}

/// How many bytes of `text` are digits, and the number.
fn number(text: &str) -> Option<(usize, u32)> {
    let len = text.bytes().take_while(u8::is_ascii_digit).count();
    text[..len].parse().ok().map(|n| (len, n))
}

/// A network address at the beginning of `text`: its length. Versions look alike, so it needs a port behind it, or a word before it that says so.
fn address(before: &str, text: &str) -> Option<usize> {
    if let Some(inside) = text.strip_prefix('[') {
        let end = inside.find(']')?;
        let inside = &inside[..end];
        let is = inside.bytes().all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.' | b'%')) && (inside.contains("::") || inside.matches(':').count() >= 6);
        // (`[12:34:56]` is the time.)
        return (is && inside != "::1" && inside != "::").then_some(end + 2);
    }
    let (mut at, mut first) = (0, 0);
    for i in 0..4 {
        if i > 0 {
            text[at..].starts_with('.').then_some(())?;
            at += 1;
        }
        let (len, n) = number(&text[at..])?;
        if n > 255 || len > 3 {
            return None;
        }
        if i == 0 {
            first = n;
        }
        at += len;
    }
    let behind = &text[at..];
    if first == 0 || first == 127 || behind.starts_with(|c: char| c.is_alphanumeric()) || behind.strip_prefix('.').is_some_and(|b| b.starts_with(|c: char| c.is_alphanumeric())) {
        return None;
    }
    let port = behind.strip_prefix(':').and_then(number).is_some_and(|(len, n)| len <= 5 && n > 0);
    let said = before.trim_end_matches([' ', '=', ':', '"', '\'', '(']);
    let said = &said[said.rfind(|c: char| !c.is_ascii_alphanumeric()).map_or(0, |at| at + said[at..].chars().next().map_or(1, char::len_utf8))..];
    (port || ["ip", "ipv4", "address", "addr", "peer", "host"].iter().any(|w| said.eq_ignore_ascii_case(w))).then_some(at)
}

/// A network card's or a pad's address (`00:1a:7d:da:71:13`): its length.
fn hardware(text: &str) -> Option<usize> {
    let b = text.as_bytes().get(..17)?;
    let is = b.iter().enumerate().all(|(i, b)| if i % 3 == 2 { *b == b':' } else { b.is_ascii_hexdigit() });
    (is && !text[17..].starts_with(|c: char| c.is_alphanumeric() || c == ':')).then_some(17)
}

/// A mail address: its length.
fn mail(text: &str) -> Option<usize> {
    let part = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+' | b'%');
    let front = text.bytes().take(65).take_while(part).count();
    let behind = text[front..].strip_prefix('@')?;
    let len = behind.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')).count();
    let place = behind[..len].trim_end_matches(['.', '-']);
    let (_, end) = place.rsplit_once('.')?;
    (front > 0 && end.len() >= 2 && end.bytes().all(|b| b.is_ascii_alphabetic()) && !["dll", "exe", "asi", "rs"].contains(&end))
        .then_some(front + 1 + place.len())
}

impl Names {
    fn folder(&mut self, path: &str, shown: &'static str, whole: bool) {
        self.folders.extend(Folder::new(path, shown, whole));
        self.folders.sort_by_key(|f| std::cmp::Reverse(f.parts.len()));
    }

    fn word(&mut self, name: &str, shown: &'static str) {
        let name = name.trim();
        let long = name.chars().count();
        // (Shorter ones would go out of ordinary text. They still go behind `Users`.)
        if long < 3 || COMMON.binary_search(&name.to_lowercase().as_str()).is_ok() {
            return;
        }
        // (`1234` and `cafe` are numbers in a log.)
        let only_in_paths = name.bytes().all(|b| b.is_ascii_digit()) || (long <= 8 && name.bytes().all(|b| b.is_ascii_hexdigit()));
        self.words.push(Word { name: small(name), shown, only_in_paths });
        self.words.sort_by_key(|w| std::cmp::Reverse(w.name.len()));
    }

    /// The account's name, and each part of it where it has more than one: those only in paths.
    fn account(&mut self, name: &str) {
        self.word(name, NAME);
        if name.contains([' ', '.']) {
            let from = self.words.len();
            let parts: Vec<&str> = name.split([' ', '.']).filter(|p| p.chars().count() > 3).collect();
            let mut more = Names::default();
            parts.iter().for_each(|p| more.word(p, NAME));
            more.words.iter_mut().for_each(|w| w.only_in_paths = true);
            self.words.extend(more.words);
            debug_assert!(self.words.len() >= from);
            self.words.sort_by_key(|w| std::cmp::Reverse(w.name.len()));
        }
    }

    /// What this PC's environment says.
    fn learn() -> Names {
        let of = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let mut names = Names::default();
        for profile in ["USERPROFILE", "HOME"].into_iter().filter_map(of) {
            for path in all_forms(&profile) {
                names.folder(&path, NAME, false);
            }
            if let Some(name) = profile.split(SEPARATORS).rfind(|p| !p.is_empty()) {
                names.account(name);
            }
        }
        ["USERNAME", "USER"].into_iter().filter_map(of).for_each(|name| names.account(&name));
        ["COMPUTERNAME", "USERDOMAIN", "USERDNSDOMAIN"].into_iter().filter_map(of).for_each(|name| names.word(&name, PC));
        if let Some(own) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned)) {
            // (Native's programs lie in a folder of their own in Shiraz's.)
            let native = own.file_name().is_some_and(|n| n.eq_ignore_ascii_case("native"));
            names.whole(own.parent().filter(|_| native).unwrap_or(&own), SHIRAZ);
        }
        for game in ["LARP_GAME_DIR", "SHIRAZ_NATIVE_GAME_DIR"].into_iter().filter_map(of) {
            names.whole(Path::new(&game), GAME);
        }
        names
    }

    fn whole(&mut self, path: &Path, shown: &'static str) {
        for path in all_forms(&path.to_string_lossy()) {
            self.folder(&path, shown, true);
        }
    }

    /// What goes in at `at`, and where the text goes on behind it: from, to, what.
    fn look(&self, text: &str, at: usize) -> Option<(usize, usize, &'static str)> {
        let (before, here) = text.split_at(at);
        let word_before = last(before).is_some_and(char::is_alphanumeric) && !colour_ends(before);
        if word_before {
            return None;
        }
        for folder in &self.folders {
            if let Some((from, to)) = folder.at(here) {
                return Some((from, to, folder.shown));
            }
        }
        let first = here.as_bytes()[0];
        if before.ends_with(SEPARATORS) {
            if let Some((from, to)) = behind_users(before, here) {
                return Some((from, to, NAME));
            }
            if let Some(company) = here.get(..11).filter(|o| o.eq_ignore_ascii_case("OneDrive - ")).map(|o| &here[o.len()..]) {
                let len = company.find(['/', '\\', '"', '\r', '\n', '\t', '<']).unwrap_or(company.len());
                if len > 0 {
                    return Some((11, 11 + len, "<company>"));
                }
            }
        }
        for word in &self.words {
            let Some(to) = begins(here, &word.name) else { continue };
            let next = here[to..].chars().next();
            if next.is_some_and(char::is_alphanumeric) {
                continue;
            }
            let joined = before.ends_with('_') || next == Some('_');
            if (word.only_in_paths || joined) && !in_path(before) {
                continue;
            }
            return Some((0, to, word.shown));
        }
        if first == b'S' && here.starts_with("S-1-5-21-") {
            let len = here[4..].bytes().take_while(|b| b.is_ascii_digit() || *b == b'-').count();
            return Some((0, 4 + len, "<id>"));
        }
        if !before.ends_with(['.', '-', '_', ':', '+']) {
            if (first.is_ascii_digit() || first == b'[')
                && let Some(to) = address(before, here)
            {
                return Some((0, to, "<address>"));
            }
            if first.is_ascii_hexdigit()
                && let Some(to) = hardware(here)
            {
                return Some((0, to, "<id>"));
            }
            if first.is_ascii_alphanumeric()
                && let Some(to) = mail(here)
            {
                return Some((0, to, "<mail>"));
            }
        }
        None
    }

    /// Gives `out` the text without names, piece by piece. Allocates nothing.
    pub fn parts<'a>(&self, text: &'a str, out: &mut dyn FnMut(&'a str)) {
        let (mut copied, mut at) = (0, 0);
        let mut wide = true;
        while at < text.len() {
            // (A word is looked at once, at its beginning.)
            let b = text.as_bytes()[at];
            let begin = wide;
            wide = !b.is_ascii_alphanumeric() || (b == b'm' && colour_ends(&text[..=at]));
            if begin
                && b > b' '
                && text.is_char_boundary(at)
                && let Some((from, to, shown)) = self.look(text, at)
            {
                out(&text[copied..at + from]);
                out(shown);
                copied = at + to;
                at = copied;
                wide = true;
                continue;
            }
            at += 1;
        }
        out(&text[copied..]);
    }

    pub fn text<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let (mut all, mut pieces) = (String::new(), 0);
        self.parts(text, &mut |piece| {
            pieces += 1;
            if pieces == 1 && piece.len() == text.len() {
                return;
            }
            all.push_str(piece);
        });
        if pieces == 1 { Cow::Borrowed(text) } else { Cow::Owned(all) }
    }

    /// The same for bytes that are text for the most part.
    pub fn bytes<'a>(&self, text: &'a [u8]) -> Cow<'a, [u8]> {
        if let Ok(text) = std::str::from_utf8(text) {
            return match self.text(text) {
                Cow::Borrowed(text) => Cow::Borrowed(text.as_bytes()),
                Cow::Owned(text) => Cow::Owned(text.into_bytes()),
            };
        }
        let mut all = Vec::with_capacity(text.len());
        for chunk in text.utf8_chunks() {
            self.parts(chunk.valid(), &mut |piece| all.extend_from_slice(piece.as_bytes()));
            all.extend_from_slice(chunk.invalid());
        }
        Cow::Owned(all)
    }
}

/// A path as it is, and in the short and the long form Windows has for it.
fn all_forms(path: &str) -> Vec<String> {
    #[cfg_attr(not(windows), expect(unused_mut))]
    let mut all = vec![path.to_owned()];
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt as _;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetShortPathNameW(long: *const u16, short: *mut u16, len: u32) -> u32;
            fn GetLongPathNameW(short: *const u16, long: *mut u16, len: u32) -> u32;
        }
        let wide: Vec<u16> = std::ffi::OsStr::new(path).encode_wide().chain([0]).collect();
        for form in [GetShortPathNameW, GetLongPathNameW] {
            let mut to = [0u16; 1024];
            // SAFETY: a text that ends in 0, and a place with its length.
            let len = unsafe { form(wide.as_ptr(), to.as_mut_ptr(), to.len() as u32) } as usize;
            if len > 0 && len < to.len() {
                all.push(String::from_utf16_lossy(&to[..len]));
            }
        }
        all.sort();
        all.dedup();
    }
    all
}

static NOW: AtomicPtr<Names> = AtomicPtr::new(std::ptr::null_mut());
static NONE: Names = Names { folders: Vec::new(), words: Vec::new() };

/// What is looked for in this program.
pub fn names() -> &'static Names {
    let now = NOW.load(Ordering::Acquire);
    if !now.is_null() {
        // SAFETY: only leaked boxes go in, and none is ever freed.
        return unsafe { &*now };
    }
    let new = Box::into_raw(Box::new(Names::learn()));
    match NOW.compare_exchange(std::ptr::null_mut(), new, Ordering::AcqRel, Ordering::Acquire) {
        // SAFETY: as above.
        Ok(_) => unsafe { &*new },
        // SAFETY: as above; `new` was given to nobody.
        Err(there) => unsafe {
            drop(Box::from_raw(new));
            &*there
        },
    }
}

/// The same for a crash report, which must not allocate: without this PC's names if nobody has asked for them before.
pub fn names_at_a_crash() -> &'static Names {
    // SAFETY: as in `names`.
    unsafe { NOW.load(Ordering::Acquire).as_ref() }.unwrap_or(&NONE)
}

/// The way to this folder stays out as well: `shown` stands for it.
pub fn also(folder: &Path, shown: &'static str) {
    let known = |f: &Folder| names().folders.iter().any(|k| k.parts == f.parts);
    if folder.as_os_str().is_empty() || Folder::new(&folder.to_string_lossy(), shown, true).is_none_or(|f| known(&f)) {
        return;
    }
    let mut more = names().clone();
    more.whole(folder, shown);
    // (The one before stays where it is: somebody may be reading it. There are as many as folders are told, a handful.)
    NOW.store(Box::into_raw(Box::new(more)), Ordering::Release);
}

pub fn text(text: &str) -> Cow<'_, str> {
    names().text(text)
}

/// Writes text without names: each write is whole lines.
pub struct Private<W>(pub W);

impl<W: Write> Write for Private<W> {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        self.0.write_all(&names().bytes(text)).map(|()| text.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Takes the names out of a log an older version wrote. Nothing is done to one that somebody may still be writing, or that has none in it.
pub fn clean_file(path: &Path) -> io::Result<bool> {
    let about = std::fs::metadata(path)?;
    let fresh = about.modified().ok().and_then(|m| m.elapsed().ok()).is_none_or(|ago| ago.as_secs() < 60);
    if fresh || about.len() > 64 << 20 {
        return Ok(false);
    }
    let old = std::fs::read(path)?;
    let Cow::Owned(new) = names().bytes(&old) else { return Ok(false) };
    // (Or somebody has begun to write it meanwhile.)
    if new == old || std::fs::metadata(path)?.modified().ok() != about.modified().ok() {
        return Ok(false);
    }
    std::fs::write(path, new).map(|()| true)
}

/// [`clean_file`] for every log in these folders.
pub fn clean_folders(folders: &[&Path]) -> usize {
    let files = folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")))
        .filter(|p| clean_file(p).unwrap_or(false))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PC of nobody's.
    fn made_up() -> Names {
        let mut names = Names::default();
        names.folder(r"C:\Users\Zelda Quill", NAME, false);
        names.folder(r"D:\Profiles\Zoë", NAME, false);
        names.account("Zelda Quill");
        names.account("Zoë");
        names.word("QUILL-TOWER9", PC);
        names.folder(r"E:\zelda 4.1\shiraz-win64", SHIRAZ, true);
        names.folder(r"C:\Users\Zelda Quill\Desktop\New folder (2)\shiraz", SHIRAZ, true);
        names.folder(r"D:\Zeldas games\game", GAME, true);
        names
    }

    fn all(names: &Names, lines: &[(&str, &str)]) {
        for (text, wanted) in lines {
            assert_eq!(names.text(text), *wanted, "of {text}");
            assert_eq!(names.text(wanted), *wanted, "a second time");
        }
    }

    #[test]
    fn common_words_are_in_their_order() {
        assert!(COMMON.is_sorted());
    }

    #[test]
    fn a_name_behind_users_goes_whoever_it_is() {
        for names in [made_up(), Names::default()] {
            all(&names, &[
                (r"data=C:\Users\Zelda Quill\AppData\Local\Shiraz\data cache=x", r"data=C:\Users\<users>\AppData\Local\Shiraz\data cache=x"),
                (r"c:/users/ZELDA QUILL/a and C:\USERS\zelda quill\b", r"c:/users/<users>/a and C:\USERS\<users>\b"),
                (r#"{"at":"C:\\Users\\Zelda Quill\\x"}"#, r#"{"at":"C:\\Users\\<users>\\x"}"#),
                (r"C:\Users\ZELDAQ~1\AppData\Local\Temp\x", r"C:\Users\<users>\AppData\Local\Temp\x"),
                (r"\\?\C:\Users\Bartholomew\x \Device\HarddiskVolume3\Users\Bartholomew\x", r"\\?\C:\Users\<users>\x \Device\HarddiskVolume3\Users\<users>\x"),
                (r"C:\Users\Иван\x C:\Users\李雷\y", r"C:\Users\<users>\x C:\Users\<users>\y"),
                (r"C:\Users\max\x at max 5", r"C:\Users\<users>\x at max 5"),
                (r"C:\Users\Bartholomew and D:\x", r"C:\Users\<users> D:\x"),
                (r"no file C:\Users\Bartholomew: not found", r"no file C:\Users\<users>: not found"),
                ("file:///C:/Users/Zelda%20Quill/x /home/bartholomew/y", "file:///C:/Users/<users>/x /home/<users>/y"),
                (r"Z:\home\bartholomew\y D:\old\Users\Bartholomew\z", r"Z:\home\<users>\y D:\old\Users\<users>\z"),
                ("C:\\Users\\Bartholomew\nnext line", "C:\\Users\\<users>\nnext line"),
                (r"C:\Users\Public\x data/users/list.bin platform:/data/users/list.bin", r"C:\Users\Public\x data/users/list.bin platform:/data/users/list.bin"),
                (r"C:\Users\Bartholomew\OneDrive - Quill Works\x", r"C:\Users\<users>\OneDrive - <company>\x"),
                (r"C:\Users\<user>\x", r"C:\Users\<user>\x"),
            ]);
        }
    }

    #[test]
    fn a_name_goes_where_it_stands_alone_and_words_stay() {
        let names = made_up();
        all(&names, &[
            (r"file=D:\profiles\ZOË\x.bin", r"file=D:\profiles\<users>\x.bin"),
            ("signed in as Zelda Quill (zelda quill) on QUILL-TOWER9.", "signed in as <users> (<users>) on <pc>."),
            (r"\\quill-tower9\stuff\x", r"\\<pc>\stuff\x"),
            // (A part of the name only in paths; no word that begins alike.)
            (r"F:\zelda_mods\x F:\my Quill\y, Quill drew zeldas", r"F:\<users>_mods\x F:\my <users>\y, Quill drew zeldas"),
            ("Zoëtrope Zoë", "Zoëtrope <users>"),
        ]);
        let mut short = Names::default();
        ["Al", "Max", "Player", "1234", "cafe", "Ben"].iter().for_each(|n| short.account(n));
        all(&short, &[
            ("Al max=5 Max player 1234 cafe 0xcafe", "Al max=5 Max player 1234 cafe 0xcafe"),
            (r"F:\1234\x F:\cafe\x", r"F:\<users>\x F:\<users>\x"),
            (r"bench ben ben2 benign F:\ben 9.9\x", r"bench <users> ben2 benign F:\<users> 9.9\x"),
        ]);
    }

    #[test]
    fn the_way_to_shiraz_and_the_game_goes_and_what_is_inside_stays() {
        all(&made_up(), &[
            (r"runtime file=E:\zelda 4.1\shiraz-win64\D3D12\D3D12Core.dll", r"runtime file=E:\<shiraz>\D3D12\D3D12Core.dll"),
            (r#"e:/ZELDA 4.1/shiraz-win64 "E:\\zelda 4.1\\shiraz-win64\\native""#, r#"e:/<shiraz> "E:\\<shiraz>\\native""#),
            (r"C:\Users\Zelda Quill\Desktop\New folder (2)\shiraz\shader-replacements\a.hlsl", r"C:\<shiraz>\shader-replacements\a.hlsl"),
            (r"the game's files: D:\Zeldas games\game; the player's: x", r"the game's files: D:\<game>; the player's: x"),
            ("\x1b[2mfile\x1b[0m\x1b[2m=\x1b[0mE:\\zelda 4.1\\shiraz-win64\\a \x1b[1;3mZelda Quill\x1b[0m", "\x1b[2mfile\x1b[0m\x1b[2m=\x1b[0mE:\\<shiraz>\\a \x1b[1;3m<users>\x1b[0m"),
            (r"D:\Zeldas games\game\packs.rpf at 4096", r"D:\<game>\packs.rpf at 4096"),
            (r"E:\zelda 4.1\shiraz-win64-old\x", r"E:\<users> 4.1\shiraz-win64-old\x"),
        ]);
    }

    #[test]
    fn ids_and_addresses_go_and_what_debugging_needs_stays() {
        all(&made_up(), &[
            ("owner S-1-5-21-1004336348-1177238915-682003330-512 S-1-5-18", "owner <id> S-1-5-18"),
            ("mail zelda.q+x@quill.example.", "mail <mail>."),
            ("joining 203.0.113.7:27019, ip=192.168.0.12 from [2001:db8::7]:27019", "joining <address>:27019, ip=<address> from <address>:27019"),
            ("pad 00:1a:7d:da:71:13 is there", "pad <id> is there"),
        ]);
        for line in [
            r"driver=32.0.15.7680 build Series X 1.0.2.1 (b99f876b74) Windows 10.0.26100.1 xess 2.0.1.41: ok",
            r"[12:34:56] [INFO] 2026-12-30T12:34:56.789Z  INFO vodka::a: at 127.0.0.1:80 slots=[1, 2] 12:34:56",
            r"NVIDIA GeForce GTX 1650 LUID 0x0000f00d hash=cafe0123 vodka.exe+0x28589f C:\Program Files\RivaTuner\RTSSHooks64.dll",
            r"T:\00000000-0000-0000-0000-000000000000.dmp C:\Windows\System32\nvwgf2umx.dll D3DSCache\c95abbb8cab60c11\6F75932F-7DFC-4FB0-B4B8-12DE1AC415DA",
            "panicked at crates/larp-gpu/src/x.rs:42:7: ünïcode ok 日本 @ [x] symbol@8 a@b.dll",
            "",
            "\n",
        ] {
            assert!(matches!(made_up().text(line), Cow::Borrowed(same) if same == line), "{line}");
        }
    }

    #[test]
    fn bytes_that_are_no_text_stay() {
        let got = made_up().bytes(b"\xff C:\\Users\\Bartholomew\\\xfe Zelda Quill\n").into_owned();
        assert_eq!(got, b"\xff C:\\Users\\<users>\\\xfe <users>\n");
    }

    /// Every beginning of every line, and lines put together of what the rules look at: no end, no panic, and nothing changes a second time.
    #[test]
    fn no_text_breaks_it() {
        let names = made_up();
        let bits = [r"C:\Users\", "Zelda Quill", "\\", "/", " ", ":", "\"", "[", "2001:db8::", "]", "S-1-5-21-", "@", ".", "1.2.3.4", "Zoë", "ё", "\n", "home", "OneDrive - ", "<users>", "E:", "'", "~1"];
        let mut seed = 7u64;
        for _ in 0..20_000 {
            let (mut line, mut apart) = (String::new(), String::new());
            for _ in 0..seed % 9 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let bit = bits[(seed >> 33) as usize % bits.len()];
                line.push_str(bit);
                apart.push_str(bit);
                apart.push(' ');
            }
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let _ = names.text(&line);
            let without = names.text(&apart);
            assert!(!without.contains("Zelda Quill"), "{apart:?}: {without:?}");
        }
    }

    #[test]
    fn a_log_of_before_is_cleaned_once_and_one_in_use_is_left() {
        let at = std::env::temp_dir().join(format!("larp-private-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        let log = at.join("old.log");
        std::fs::write(&log, "a C:\\Users\\Bartholomew\\x\n").unwrap();
        assert_eq!(clean_folders(&[&at]), 0, "somebody may be writing it");
        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
        std::fs::File::options().write(true).open(&log).unwrap().set_modified(before).unwrap();
        assert_eq!(clean_folders(&[&at]), 1);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "a C:\\Users\\<users>\\x\n");
        std::fs::remove_dir_all(&at).unwrap();
    }

    /// This PC's own: what every log of Shiraz's gets.
    #[test]
    fn this_program_s_own_folder_and_account_go() {
        let own = std::env::current_exe().unwrap();
        let said = text(&own.to_string_lossy()).into_owned();
        assert!(said.contains(SHIRAZ) && said.ends_with(own.file_name().unwrap().to_str().unwrap()), "{said}");
        if let Ok(profile) = std::env::var("USERPROFILE") {
            assert!(text(&format!(r"{profile}\x")).ends_with(r"\<users>\x"));
        }
        also(Path::new(r"X:\Bartholomew\stuff"), GAME);
        assert_eq!(text(r"X:\Bartholomew\stuff\a"), r"X:\<game>\a");
        assert!(text(&own.to_string_lossy()).contains(SHIRAZ));
        let mut to = Private(Vec::new());
        to.write_all(b"C:\\Users\\Bartholomew\\x\n").unwrap();
        assert_eq!(to.0, b"C:\\Users\\<users>\\x\n");
    }

    /// A program started as on the PC of somebody with a long name, who keeps Shiraz and the game in folders named after themselves. (On Windows the
    /// profile's folder is there, so it has a short form as well.)
    #[test]
    fn a_program_on_somebody_s_pc_says_no_name() {
        const CHILD: &str = "SHIRAZ_TEST_PRIVATE";
        let sep = std::path::MAIN_SEPARATOR;
        let place = std::env::temp_dir().join(format!("larp-private-pc-{}", std::process::id()));
        let (profile, game) = (place.join("Ottoline Quillfeather"), place.join("Ottolines own").join("game"));
        if std::env::var_os(CHILD).is_some() {
            let profile = std::env::var("USERPROFILE").unwrap();
            for profile in all_forms(&profile) {
                println!("said: {}", text(&format!("{profile}{sep}AppData{sep}x.bin")));
            }
            let game = std::env::var("LARP_GAME_DIR").unwrap();
            println!("said: {}", text(&format!("the game: {game}{sep}packs.rpf")));
            println!("said: {}", text(&std::env::current_exe().unwrap().to_string_lossy()));
            println!("said: {}", text(r"F:\Quillfeather mods\a.asi for OTTOLINE QUILLFEATHER on ottoline-tower, GTX 1650 driver 32.0.15.7680"));
            return;
        }
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        let test = std::thread::current().name().unwrap().to_owned();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &test, "--nocapture"])
            .env(CHILD, "1")
            .env("USERPROFILE", &profile)
            .env("USERNAME", "Ottoline Quillfeather")
            .env("COMPUTERNAME", "OTTOLINE-TOWER")
            .env("LARP_GAME_DIR", &game)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&place).unwrap();
        let said = String::from_utf8_lossy(&child.stdout).into_owned();
        assert!(child.status.success(), "{child:?}");
        let said: Vec<&str> = said.lines().filter_map(|l| l.split_once("said: ")).map(|(_, l)| l).collect();
        assert!(said.len() >= 4, "{said:?}");
        for line in &said {
            let line = line.to_lowercase();
            assert!(!line.contains("ottoli") && !line.contains("quillf"), "{line}");
        }
        assert!(said[0].ends_with(&format!("{sep}<users>{sep}AppData{sep}x.bin")), "{said:?}");
        assert!(said.iter().any(|l| l.starts_with("the game: ") && l.ends_with(&format!("<game>{sep}packs.rpf"))), "{said:?}");
        assert_eq!(*said.last().unwrap(), r"F:\<users> mods\a.asi for <users> on <pc>, GTX 1650 driver 32.0.15.7680");
    }
}
