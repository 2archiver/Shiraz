//! Shiraz 4.1: pictures the title made and doesn't touch any more give their place on a full card to what each frame needs (`SHIRAZ_RESTING=0`: they keep it).
//!
//! Whatever can be drawn into or written by shaders is made with the highest rank there is ([`crate::residency_priority`]): on a card that has not room for
//! all, Windows moves everything else to the PC's memory first. That is right for the targets of a frame. But the title makes hundreds more, for the map, a
//! scope, an effect, a place it left, and it keeps them. On top of that come the colour copies of its depth textures ([`crate::resource::Twin`]): 314 to 316
//! of them in every log from a GTX 1650, all made in the moment the world was loaded, because nearly each such texture has a view for writing from the start.
//! They stood on the card as if they were drawn into in every frame, while 0.6 to 1 GB of textures the card did read lay on the other side of the bus.
//!
//! So a list that names one notes when ([`Rank::used`]; reads, writes and the title's barriers alike). What no list named for [`REST`] seconds of play loses
//! its rank: a picture is level with the streamed textures then, a depth texture's colour copy, which nobody can reach without a barrier, stands behind them
//! all. Nothing is moved, freed or copied here, and no address or view changes: Windows alone decides what lies where. The first list that names it again
//! gives it its rank back before it is sent.
//!
//! Seconds count only while the world is drawn. A pause menu is no reason to lose the world's own targets.
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Heap;

use crate::poolpieces::Group;
use crate::residency_priority::{Priority, for_texture_flags, set_resource};
use crate::resource::HostTexture;

/// Seconds of play without a use.
const REST: u32 = 20;
/// Seconds of play between two looks.
const EVERY: u32 = 5;
/// Not worth a call into the graphics kernel below that.
const LEAST: u64 = 128 << 10;
/// A frame with fewer draws is a menu's, a film's or a loading screen's.
const WORLD: u64 = 800;

/// Seconds of play so far, from 1.
static NOW: AtomicU32 = AtomicU32::new(1);

/// (0: it was made without a high rank, or lies in a heap with others.)
const KEPT: u8 = 1;
const RESTS: u8 = 2;

/// What is known of one texture.
#[derive(Default)]
pub(crate) struct Rank {
    used: AtomicU32,
    is: AtomicU8,
    /// Where it lies in the alias pool: the pieces of that (`crate::poolpieces`), a bit each.
    pieces: OnceLock<(Arc<Group>, u64)>,
}

impl Rank {
    /// A list names it now. Whether it was at rest.
    #[inline]
    pub(crate) fn used(&self) -> bool {
        let now = NOW.load(Relaxed);
        if self.used.load(Relaxed) != now {
            self.used.store(now, Relaxed);
            if let Some((group, its)) = self.pieces.get()
                && group.used(*its, now)
            {
                pieces_back(group, *its);
            }
        }
        self.is.load(Relaxed) == RESTS
    }

    fn may_rest(&self, now: u32) -> bool {
        self.is.load(Relaxed) == KEPT && now.saturating_sub(self.used.load(Relaxed)) >= REST
    }
}

struct Entry {
    copy: Weak<HostTexture>,
    /// The colour copy of a depth texture.
    twin: bool,
}

static ALL: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
/// Held while a rank changes, so that the last word is the one [`Rank::is`] says.
static SETTING: Mutex<()> = Mutex::new(());
/// How often one got its rank back.
static BACK: AtomicU64 = AtomicU64::new(0);

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = shiraz_fixes::careful::new("SHIRAZ_RESTING") && !crate::bench::on() && !crate::residency_priority::darner_ranks();
        tracing::info!(on, "card memory: pictures nothing has used for {REST} s of play give their place to what each frame needs (SHIRAZ_RESTING)");
        on
    })
}

/// A texture that was given a high rank as it was made.
fn made(copy: &Arc<HostTexture>, twin: bool) {
    if !on() {
        return;
    }
    copy.rank.used();
    copy.rank.is.store(KEPT, Relaxed);
    held(&ALL).push(Entry { copy: Arc::downgrade(copy), twin });
}

/// The seconds of play so far.
pub(crate) fn now() -> u32 {
    NOW.load(Relaxed)
}

/// The pieces of the alias pools there are.
static GROUPS: Mutex<Vec<Weak<Group>>> = Mutex::new(Vec::new());

/// A pool was laid out in these pieces.
pub(crate) fn pieces(group: &Arc<Group>) {
    if on() {
        held(&GROUPS).push(Arc::downgrade(group));
    }
}

fn piece(heap: &ID3D12Heap, high: bool) {
    if let Some(host) = crate::host::made_host() {
        crate::poolheap::piece_ranks(&host.device, heap, high);
    }
}

#[cold]
fn pieces_back(group: &Group, its: u64) {
    let _setting = held(&SETTING);
    BACK.fetch_add(group.back(its, &piece), Relaxed);
}

/// The host copy of a title texture: with memory of its own, or in the alias pool.
pub(crate) fn picture(copy: &Arc<HostTexture>) {
    if on()
        && let Some(its) = crate::poolheap::pieces_under(&copy.texture)
    {
        // (It is about to be used.)
        if its.0.used(its.1, now()) {
            pieces_back(&its.0, its.1);
        }
        let _ = copy.rank.pieces.set(its);
        return;
    }
    if copy.bytes() >= LEAST && for_texture_flags(copy.flags()).is_some() && !crate::poolheap::pooled(&copy.texture) {
        made(copy, false);
    }
}

pub(crate) fn twin(copy: &Arc<HostTexture>) {
    if copy.bytes() >= LEAST {
        made(copy, true);
    }
}

fn rank(copy: &HostTexture, priority: Priority) {
    if let Some(host) = crate::host::made_host() {
        set_resource(&host.device, &copy.texture, priority);
    }
}

/// It is named again.
#[cold]
pub(crate) fn back(copy: &HostTexture) {
    let _setting = held(&SETTING);
    if copy.rank.is.compare_exchange(RESTS, KEPT, Relaxed, Relaxed).is_ok() {
        BACK.fetch_add(1, Relaxed);
        // (A twin is what shaders write for a depth texture, and was made with the depth texture's rank.)
        let own = if copy.rest().is_some() { Priority::Critical } else { for_texture_flags(copy.flags()).unwrap_or(Priority::Critical) };
        rank(copy, own);
    }
}

fn look(now: u32) {
    held(&GROUPS).retain(|group| group.upgrade().is_some_and(|group| !group.is_over()));
    let groups: Vec<Arc<Group>> = held(&GROUPS).iter().filter_map(Weak::upgrade).collect();
    for group in groups {
        let _setting = held(&SETTING);
        group.look(now, REST, &piece);
    }
    let mut due: Vec<(Arc<HostTexture>, bool)> = Vec::new();
    held(&ALL).retain(|e| match e.copy.upgrade() {
        Some(copy) => {
            if copy.rank.may_rest(now) {
                due.push((copy, e.twin));
            }
            true
        }
        None => false,
    });
    for (copy, twin) in due {
        let _setting = held(&SETTING);
        // (Named meanwhile?)
        if copy.rank.may_rest(now) {
            copy.rank.is.store(RESTS, Relaxed);
            rank(&copy, if twin { Priority::Low } else { Priority::Normal });
        }
    }
}

/// The game showed a frame with so many draws.
pub(crate) fn frame(draws: u64) {
    static SECOND: Mutex<Option<Instant>> = Mutex::new(None);
    if draws < WORLD || !on() {
        return;
    }
    {
        let Ok(mut second) = SECOND.try_lock() else { return };
        let began = *second.get_or_insert_with(Instant::now);
        if began.elapsed() < Duration::from_secs(1) {
            return;
        }
        *second = Some(Instant::now());
    }
    let now = NOW.fetch_add(1, Relaxed) + 1;
    // (On a card with room all of them may stay.)
    if now.is_multiple_of(EVERY) && crate::cardmem::figures().is_some_and(|f| f.budget != 0 && f.used >= f.target() / 10 * 9) {
        look(now);
    }
}

/// For the card memory's line.
pub(crate) fn line() -> String {
    // (How many and bytes: pictures, those at rest, twins, those at rest.)
    let mut of = [[0u64; 2]; 4];
    for e in held(&ALL).iter() {
        let Some(copy) = e.copy.upgrade() else { continue };
        let place = 2 * usize::from(e.twin);
        for at in std::iter::once(place).chain((copy.rank.is.load(Relaxed) == RESTS).then_some(place + 1)) {
            of[at] = [of[at][0] + 1, of[at][1] + copy.bytes()];
        }
    }
    let mb = |at: usize| of[at][1] >> 20;
    let pool = held(&GROUPS).iter().filter_map(Weak::upgrade).filter(|group| !group.is_over()).map(|group| group.figures()).fold([0; 4], |all, its| std::array::from_fn(|n| all[n] + its[n]));
    format!(
        "{} MB in {} of {} MB in {} pictures; {} MB in {} of {} MB in {} colour copies of depth textures; {} MB in {} of {} MB in {} pieces of the shared pool; {} times one was used again",
        mb(1),
        of[1][0],
        mb(0),
        of[0][0],
        mb(3),
        of[3][0],
        mb(2),
        of[2][0],
        pool[3] >> 20,
        pool[1],
        pool[2] >> 20,
        pool[0],
        BACK.load(Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nothing_named_for_a_while_rests_and_a_use_says_that_it_did() {
        let rank = Rank::default();
        // Nobody asked for it to be looked at.
        assert!(!rank.used() && !rank.may_rest(1000));
        rank.is.store(KEPT, Relaxed);
        let from = rank.used.load(Relaxed);
        assert!(!rank.may_rest(from) && !rank.may_rest(from + REST - 1) && rank.may_rest(from + REST));
        // It rests: not once more, and the next use says so until its rank is back.
        rank.is.store(RESTS, Relaxed);
        assert!(!rank.may_rest(from + 2 * REST) && rank.used() && rank.used());
        rank.is.store(KEPT, Relaxed);
        assert!(!rank.used());
        assert_eq!(rank.is.load(Relaxed), KEPT);
    }

    /// On Windows' software card, which takes a priority as any other.
    #[test]
    fn a_texture_goes_to_rest_and_comes_back_with_the_first_list_that_names_it() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, IDXGIAdapter, IDXGIFactory4};
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creations; the out pointers are ours.
        let texture = unsafe {
            let Ok(warp) = CreateDXGIFactory2::<IDXGIFactory4>(Default::default()).and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else { return };
            if D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_12_0, &mut device).is_err() {
                return;
            }
            let device = device.as_ref().expect("just made");
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 1024,
                Height: 1024,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_FLOAT,
                SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let mut texture: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut texture)
                .expect("a texture");
            texture.expect("a texture")
        };
        let copy = Arc::new(HostTexture::own(texture, 0x8));
        // (Its size is asked of the game's device, which a test has not.)
        made(&copy, true);
        assert_eq!(copy.rank.is.load(Relaxed), KEPT);
        let from = copy.rank.used.load(Relaxed);
        look(from + REST - 1);
        assert_eq!(copy.rank.is.load(Relaxed), KEPT);
        look(from + REST);
        assert_eq!(copy.rank.is.load(Relaxed), RESTS);
        let before = BACK.load(Relaxed);
        copy.used_now();
        copy.used_now();
        // (Other tests' textures may come back meanwhile.)
        assert!(copy.rank.is.load(Relaxed) == KEPT && BACK.load(Relaxed) > before);
        // What is gone is not looked at.
        let gone = Arc::downgrade(&copy);
        drop(copy);
        look(from + 3 * REST);
        assert!(gone.upgrade().is_none() && held(&ALL).iter().all(|e| !Weak::ptr_eq(&e.copy, &gone)));
    }
}
