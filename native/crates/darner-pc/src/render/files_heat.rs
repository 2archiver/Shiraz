//! Which of the files' textures a full card reads most for the memory they take (`docs/PC_RENDER.md`, "Which textures a full card keeps").
//!
//! Windows puts textures of the files away first when the card is full, and whole heaps of them. Which heap goes was a matter of chance, for each had
//! textures of the street before the player and of one far away side by side. So on a full card the two kinds lie in heaps of their own, and
//! those that are read little count less than the others.
//!
//! Nobody says what the card reads: programs find most textures by a number in the data of a material, which the processor never sees. What is known
//! costs nothing: how fine the engine wants one, which goes by the distance of the nearest thing that shows it; how large it is, for a picture is read for
//! the pixels it covers and not for its size; and whether anybody has it at all. How cold that makes a texture is clancy's rule (3.1.11, `files_heat.rs`,
//! GPL-3.0-or-later; origin: NOTICE.md); that there is one line through all of them, and two kinds of heaps on either side of it, is Shiraz's.

/// The coldest there is: nobody has it.
pub(super) const NOBODYS: u32 = 15;
/// So many kinds of cold there are.
pub(super) const COLDS: usize = NOBODYS as usize + 1;

/// How a texture came to be wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Wanted {
    /// The engine streams it, from this level of the file's on.
    From(u32),
    /// It came whole with a resource, near or far: nobody knows.
    Whole,
}

/// How cold a texture is whose finest level has so many bytes, 0 for the hottest: two for each level the engine leaves out, one for each time it is
/// four times as large as 64 KiB.
pub(super) fn cold(wanted: Wanted, finest: u64) -> u32 {
    let out = match wanted {
        Wanted::From(level) => 2 * level.min(3),
        Wanted::Whole => 1,
    };
    out + ((finest >> 16).max(1).ilog2() / 2).min(4)
}

/// The coldest that still counts as hot, given the bytes there are of each: about half of all are hot. (A setting that takes a level or two off every
/// texture makes all of them colder alike. So what counts is which are colder than others, and not how cold.)
pub(super) fn line(bytes: &[u64; COLDS]) -> u32 {
    let all: u64 = bytes.iter().sum();
    let mut hot = 0;
    for (cold, its) in bytes.iter().enumerate() {
        hot += its;
        if hot > all / 2 {
            // (The one that goes over the half belongs to the side it is nearer to; but the hottest there are never count as cold.)
            let without = hot - its;
            return if without > 0 && all / 2 - without < hot - all / 2 { cold as u32 - 1 } else { cold as u32 };
        }
    }
    NOBODYS - 1
}

/// Whether a heap counts as hot, of whose bytes so many are: it stays what it `was` unless clearly more than half says otherwise.
pub(super) fn stays_hot(was: bool, hot: u64, all: u64) -> bool {
    if was { hot * 5 >= all * 2 } else { hot * 5 >= all * 3 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIB: u64 = 1 << 10;
    const MIB: u64 = 1 << 20;

    #[test]
    fn what_is_near_and_small_is_hottest() {
        use Wanted::{From, Whole};
        assert_eq!([16 * KIB, 64 * KIB, 256 * KIB, MIB, 4 * MIB, 16 * MIB, 1 << 30].map(|b| cold(From(0), b)), [0, 0, 1, 2, 3, 4, 4]);
        // The same file farther away: smaller, and colder all the same.
        assert_eq!([(0, 4 * MIB), (1, MIB), (2, 256 * KIB), (3, 64 * KIB), (9, 16 * KIB)].map(|(level, b)| cold(From(level), b)), [3, 4, 5, 6, 6]);
        assert!(cold(From(0), MIB) < cold(Whole, MIB) && cold(Whole, MIB) < cold(From(1), MIB));
        assert!((0..9).all(|l| cold(From(l), u64::MAX) < NOBODYS));
    }

    fn of(some: &[(usize, u64)]) -> [u64; COLDS] {
        let mut all = [0; COLDS];
        some.iter().for_each(|&(cold, bytes)| all[cold] += bytes);
        all
    }

    #[test]
    fn about_half_of_all_is_hot_however_cold_all_are() {
        assert_eq!(line(&of(&[(0, 10), (1, 40), (3, 30), (6, 20)])), 2);
        // The same with two levels taken off every texture.
        assert_eq!(line(&of(&[(4, 10), (5, 40), (7, 30), (10, 20)])), 6);
        // One kind has most of it: it goes to the side it is nearer to, and never all of them to the cold one.
        assert_eq!(line(&of(&[(0, 10), (2, 80), (5, 10)])), 2);
        assert_eq!(line(&of(&[(0, 45), (2, 50), (5, 5)])), 1);
        assert_eq!(line(&of(&[(3, 90), (5, 10)])), 3);
        assert_eq!((line(&of(&[])), line(&of(&[(NOBODYS as usize, 9)]))), (NOBODYS - 1, NOBODYS));
    }

    #[test]
    fn a_heap_changes_sides_only_when_it_is_clear() {
        assert!(stays_hot(true, 45, 100) && !stays_hot(false, 45, 100));
        assert!(stays_hot(true, 55, 100) && !stays_hot(false, 55, 100));
        assert!(stays_hot(false, 65, 100) && !stays_hot(true, 35, 100));
    }
}
