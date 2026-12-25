//! Shiraz 3.4: what Windows moved from the card's memory to the PC's, of this process, by the
//! priority of the memory (`D3DKMTQueryStatistics`, `d3dkmthk.h`, Windows 10 1607 and later).
//!
//! From Mandy 0c2705b37 (OreoFR, https://git.getmandy.ch/Mandy/Mandy, GPL-3.0), its `demoted.rs`:
//! the query, its structure and the priority classes, unchanged. Shiraz asks it for the 30 s card
//! memory line (`crate::gpucounters`), so that a log says whether Windows moved the memory of
//! render targets, the alias pool and the layer's card heaps (HIGH and up), not only how much.
//! Both 3.3 logs ended with fps halving at the same total moved off; this tells which memory it was.

use std::sync::OnceLock;

/// The process's memory of the card's segment group, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) budget: u64,
    /// Asked for.
    pub(crate) asked: u64,
    /// On the card.
    pub(crate) used: u64,
    /// In the PC's memory instead, by priority class: the least, low, normal,
    /// high, the most.
    pub(crate) demoted: [u64; 5],
}

impl Group {
    pub(crate) fn all(&self) -> u64 {
        self.demoted.iter().sum()
    }
}

/// `D3DKMT_QUERYSTATISTICS`: the kind, the adapter, the process, the answer (a
/// union, 776 bytes), then what is asked about (here a segment group).
#[repr(C)]
struct Query {
    kind: u32,
    adapter: windows::Win32::Foundation::LUID,
    process: *mut std::ffi::c_void,
    answer: [u64; 97],
    group: u32,
    rest: u32,
}
const _: () = assert!(size_of::<Query>() == 0x328 && std::mem::offset_of!(Query, group) == 0x320);
/// `D3DKMT_QUERYSTATISTICS_PROCESS_SEGMENT_GROUP`; its answer: the budget, the
/// bytes asked for, those in use, those demoted by priority class.
const PROCESS_SEGMENT_GROUP: u32 = 9;
/// `D3DKMT_MEMORY_SEGMENT_GROUP_LOCAL`: the card's own memory.
const LOCAL: u32 = 0;

type QueryStatistics = unsafe extern "system" fn(*mut Query) -> i32;

/// `D3DKMTQueryStatistics` of `gdi32.dll`, looked up once: not imported, so that
/// a system without it (Wine) still loads the program.
fn query_statistics() -> Option<QueryStatistics> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    static ENTRY: OnceLock<Option<QueryStatistics>> = OnceLock::new();
    *ENTRY.get_or_init(|| {
        // SAFETY: a system library, and the entry's documented signature with a
        // structure of its layout ([`Query`]).
        unsafe {
            let gdi = LoadLibraryW(windows::core::w!("gdi32.dll")).ok()?;
            let entry = GetProcAddress(gdi, windows::core::s!("D3DKMTQueryStatistics"))?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryStatistics>(entry))
        }
    })
}

/// The figures now; `None` where the system does not give them.
pub(crate) fn now(adapter: windows::Win32::Foundation::LUID) -> Option<Group> {
    let ask = query_statistics()?;
    // SAFETY: a plain call: this process's own pseudo handle.
    let process = unsafe { windows::Win32::System::Threading::GetCurrentProcess() }.0;
    let mut query = Query { kind: PROCESS_SEGMENT_GROUP, adapter, process, answer: [0; 97], group: LOCAL, rest: 0 };
    // SAFETY: a structure of the size and the layout the kernel fills in.
    let status = unsafe { ask(&raw mut query) };
    let [budget, asked, used, a, b, c, d, e, ..] = query.answer;
    (status >= 0).then_some(Group { budget, asked, used, demoted: [a, b, c, d, e] })
}

/// The line's text: by priority, in MB.
pub(crate) fn line(g: &Group) -> String {
    let mb = |b: u64| b >> 20;
    let [least, low, normal, high, most] = g.demoted;
    format!(
        "{} MB moved: {} of render targets' and the layer's heaps' priority (high and up), {} of textures' (normal), {} of what goes first (low)",
        mb(g.all()),
        mb(high + most),
        mb(normal),
        mb(least + low)
    )
}

#[cfg(test)]
#[test]
fn the_line_names_the_moved_memory_by_priority() {
    let g = Group { budget: 3344 << 20, asked: 5200 << 20, used: 3500 << 20, demoted: [0, 1 << 20, 900 << 20, 800 << 20, 0] };
    assert_eq!(line(&g), "1701 MB moved: 800 of render targets' and the layer's heaps' priority (high and up), 900 of textures' (normal), 1 of what goes first (low)");
}
