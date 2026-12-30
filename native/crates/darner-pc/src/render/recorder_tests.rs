//! The recorder with a context a test makes up: the engine's memory by its offsets, stand-ins for its functions, small programs of the
//! finished programs' kind, and the card to say what came of it.
use std::collections::HashMap;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

use super::super::bindings::tests::{COMPUTE, Data, MESH, PIXEL, TABLE, VERTEX};
use super::super::decode::{BufferView, Form};
use super::super::files::Files;
use super::super::pack::tests::pack;
use super::super::pipelines::Pipelines;
use super::super::pipelines::tests::compiled;
use super::super::records::Says;
use super::super::resources::tests as api;
use super::super::testgpu::Gpu;
use super::super::textures::{DEPTH, TARGET, UNORDERED};
use super::*;

const CONTEXT: usize = 0x4_8000;
/// Where the tests' buffers lie in the title's space.
const HIGH: u64 = 0x5_0000_0000;
const RESULTS: u64 = 0x6_0000_0000;
const ARENA: u64 = 0x2ff3_0000;
/// The root parameters of the made-up signatures: two tables, the constants, root views.
const TABLE_A: u8 = 0;
const TABLE_B: u8 = 1;
const CONSTANTS: u8 = 2;
const ROOT_SRV: u8 = 3;
const ROOT_UAV: u8 = 4;
/// Sources of words, as the binding data numbers them.
const FROM_CONSTANTS: u32 = 0;
const MASK: u32 = 6 + 0x109;
const SHIFTS: u32 = 6 + 0x10b;

/// Runs each list as soon as it is sent, and waits for it.
#[derive(Default)]
struct Ran {
    /// The engine's list each ran in front of.
    tokens: Vec<usize>,
    wasted: usize,
}

struct AtOnce {
    gpu: Arc<Gpu>,
    ran: Arc<Mutex<Ran>>,
    open: Mutex<HashMap<usize, (ID3D12CommandAllocator, Instant)>>,
    next: AtomicUsize,
}

impl Lists for AtOnce {
    fn open(&self, compute: bool) -> Result<Open, String> {
        let kind = if compute { D3D12_COMMAND_LIST_TYPE_COMPUTE } else { D3D12_COMMAND_LIST_TYPE_DIRECT };
        // SAFETY: plain creations.
        unsafe {
            let a: ID3D12CommandAllocator = self.gpu.device.CreateCommandAllocator(kind).unwrap();
            let list: ID3D12GraphicsCommandList = self.gpu.device.CreateCommandList(0, kind, &a, None).unwrap();
            let number = self.next.fetch_add(1, Relaxed);
            self.open.lock().unwrap().insert(number, (a, Instant::now()));
            Ok(Open { list: list.cast().unwrap(), number, name: 0, marks: Vec::new(), crumbs: Vec::new(), ahead: None })
        }
    }
    fn send(&self, open: Open, token: usize) {
        if let Some(ahead) = &open.ahead {
            let allocator = self.open.lock().unwrap().remove(&ahead.number);
            self.gpu.execute(&ahead.list);
            drop(allocator);
        }
        let allocator = self.open.lock().unwrap().remove(&open.number);
        listing::ran(open.name, 0);
        self.gpu.execute(&open.list);
        drop(allocator);
        self.ran.lock().unwrap().tokens.push(token);
    }
    fn waste(&self, open: Open) {
        self.open.lock().unwrap().remove(&open.number);
        self.ran.lock().unwrap().wasted += 1;
    }
    fn still(&self, f: &mut dyn FnMut()) -> Result<(), [usize; 2]> {
        let open = self.open.lock().unwrap();
        if open.is_empty() { Ok(f()) } else { Err([open.len(), 0]) }
    }
    fn through(&self, when: Instant) -> bool {
        self.open.lock().unwrap().values().all(|(_, since)| *since > when)
    }
}

// The engine's functions.

static TOKENS: AtomicUsize = AtomicUsize::new(0x1000);

extern "system" fn take(b: usize) {
    // SAFETY: the block of a context of these tests.
    unsafe {
        assert_eq!(get::<usize>(b + block::LIST), 0, "a list is open already");
        ((b + block::LIST) as *mut usize).write(TOKENS.fetch_add(0x10, Relaxed));
        ((b - engine::GRAPHICS_BLOCK + at::PENDING) as *mut u64).write(0xff_ffff_ffff);
    }
}
/// What a slot says of its bytes until the engine has brought them to the card.
const LATE_BYTES: u16 = 48;
extern "system" fn resolve(_: usize, _: usize, object: usize, bytes: usize) -> usize {
    assert_eq!(bytes, LATE_BYTES as usize, "the size the slot had");
    object
}
/// The pipeline's record is what the layout says (its last field here).
extern "system" fn look_up(key: *const u8, now: u8) -> usize {
    assert_eq!(now, 1, "made here, not put on the engine's list");
    // SAFETY: the key begins with the layout, one of these tests'.
    unsafe { get::<usize>(key.cast::<usize>().read() + 0x80) }
}
/// Rows of 256 bytes, the levels 4096 bytes apart.
extern "system" fn location(out: *mut [u64; 6], _: *const [u16; 3], mip: u32, _: u32, _: u32, object: usize) {
    // SAFETY: a texture object of these tests, and room for the answer.
    unsafe {
        let (width, height) = (u32::from(get::<u16>(object + 0x38)) >> mip, u32::from(get::<u16>(object + 0x3a)) >> mip);
        out.write([1, 1, 4096 * u64::from(mip), 28 | u64::from(width) << 32, u64::from(height) | 1 << 32, 256]);
    }
}
extern "system" fn address_of(object: usize) -> u64 {
    // SAFETY: a buffer object of these tests.
    unsafe { get::<u64>(object + 0x38) }
}
/// The three queries of the test lie the other way round.
extern "system" fn query(_: usize, i: u32, _: usize) -> u32 {
    2 - i
}
extern "system" fn query_ended(_: usize, room: usize, i: u32) {
    // SAFETY: the room of the arena segment in a test's context.
    unsafe { ((room) as *mut u32).write(i + 100) };
}

/// Memory of the engine's that a test puts things into, and that lives as long as the test.
struct Memory(Vec<Box<[u64]>>);

impl Memory {
    fn take(&mut self, bytes: usize) -> usize {
        self.0.push(vec![0; bytes.div_ceil(8)].into());
        self.0.last().unwrap().as_ptr() as usize
    }
    fn of<T: Copy>(&mut self, value: T) -> usize {
        let at = self.take(size_of::<T>());
        put(at, value);
        at
    }
}

fn put<T>(at: usize, value: T) {
    // SAFETY: places in memory the tests made for it.
    unsafe { (at as *mut T).write_unaligned(value) }
}

/// Everything a test needs.
struct Desk {
    gpu: Arc<Gpu>,
    r: Arc<Renderer>,
    ran: Arc<Mutex<Ran>>,
    m: Memory,
    ctx: usize,
    /// The arena's memory for the processor.
    arena: usize,
    /// The engine's persistent records.
    records: usize,
    rec: Recorder,
}

/// An API object of the engine's: the programs and the parts of its description.
struct Object {
    programs: Vec<(u8, u64)>,
    parts: Vec<(i32, Vec<u8>)>,
}

fn description(o: &Object) -> Arc<[u8]> {
    let mut d = vec![o.programs.len() as u8];
    for (stage, hash) in &o.programs {
        d.push(*stage);
        d.extend(hash.to_le_bytes());
    }
    d.push(1);
    for (kind, bytes) in &o.parts {
        d.extend(kind.to_le_bytes());
        d.extend((bytes.len() as u32).to_le_bytes());
        d.extend(bytes);
    }
    d.into()
}

fn words(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|w| w.to_le_bytes()).collect()
}

impl Desk {
    fn new(name: &str, programs: &[(u64, u8, u8, Vec<u8>, Vec<u8>)], objects: &[Object]) -> Option<Desk> {
        let gpu = Arc::new(Gpu::get()?);
        let mut m = Memory(Vec::new());
        // (As large as the engine's: what lies in it is told from what is made for a draw by its address.)
        let records = m.take(32 * TITLE as usize);
        let nulls = m.take(8 * 8);
        // (A state with depth bounds is the second of two.)
        let states = [m.take(0x48), m.take(0x48)];
        put(states[1] + 0x44, 1u32);
        let states = m.of(states);
        let engine = Engine {
            take,
            take_async: take,
            resolve: [resolve; 4],
            pipeline: look_up,
            views: m.of(records as u64),
            views_delta: m.of(0x7000_0000_0000u64),
            nulls: [nulls, nulls + 24, nulls + 56],
            depth_states: states,
            quad_indices: m.of(0usize),
            fan_indices: 0,
            trackers: m.of(0usize),
            location,
            address_of,
            query_begins: query,
            query_ends: query,
            query_ended,
            time_ended: query_ended,
        };
        let space = Arc::new(Space::new(&gpu.device).expect("the space"));
        let arena = space.arena(ARENA, (1 << 20) + (64 << 10), 1 << 20, 1 << 20).expect("the arena");
        for address in [HIGH, RESULTS] {
            space.hold(address, 1 << 16).expect("memory");
        }
        let textures = Arc::new(Textures::new(&gpu.device).expect("textures"));
        let tables = Arc::new(space.near(WORDS + 16 * PIECE).expect("the tables' buffer"));
        let files = Files::new(&gpu.device).expect("the books");
        let views = Views::new(&gpu.device, space.clone(), textures.clone(), tables, files).expect("views");
        let descriptions: Vec<Arc<[u8]>> = objects.iter().map(description).collect();
        let programs = Programs::new(
            Pipelines::new(&gpu.device, Arc::new(pack(name, programs).with_vertices(corners::Vertices::of_for("1", || false))), 2).expect("pipelines"),
            // (The objects are numbers from one.)
            Box::new(move |o| descriptions.get(o.checked_sub(1)?).cloned()),
            Duration::from_secs(20),
        );
        let ran = Arc::new(Mutex::new(Ran::default()));
        let lists = AtOnce { gpu: gpu.clone(), ran: ran.clone(), open: Mutex::default(), next: AtomicUsize::new(0) };
        let r = Arc::new(Renderer::new(&gpu.device, engine, space, textures, views, programs, Arc::new(lists)).expect("the renderer"));
        let ctx = m.take(CONTEXT);
        put(ctx + at::STATUS, m.take(4));
        put(ctx + at::QUAD_MASK, u64::MAX);
        let rec = Recorder::new(r.clone(), ctx, false, Arc::default()).expect("the recorder");
        Some(Desk { gpu, r, ran, m, ctx, arena, records, rec })
    }

    fn set<T>(&self, at: usize, value: T) {
        put(self.ctx + at, value);
    }
    /// The engine's setters say what changed.
    fn raise(&self, bits: u64) {
        // SAFETY: a place in the context.
        put(self.ctx + at::PENDING, unsafe { get::<u64>(self.ctx + at::PENDING) } | bits);
    }

    /// A table's layout: (slot of the context, entry) of shader views, of unordered ones, of constants.
    fn layout(&mut self, size: u16, shader: &[(u32, u32)], unordered: &[(u32, u32)], constants: &[(u32, u32)]) -> usize {
        let l = self.m.take(0x18 + 4 * 32);
        put(l + 8, size);
        put(l + 0xb, shader.len() as u8);
        put(l + 0xd, unordered.len() as u8);
        put(l + 0xf, constants.len() as u8);
        for (i, (slot, entry)) in shader.iter().chain(unordered).chain(constants).enumerate() {
            put(l + 0x18 + 4 * i, slot | entry << 16);
        }
        l
    }

    /// Binds the record of a persistent view, or of constants, to a slot of the context.
    fn bind(&mut self, kind: usize, slot: usize, record: usize) {
        let (place, field) = [(at::SHADER, engine::VIEW_RECORD), (at::UNORDERED, engine::VIEW_RECORD), (at::CONSTANT, engine::CONSTANT_RECORD)][kind];
        let object = self.m.take(0x40);
        put(object + field, record);
        self.set(place + 8 * slot, object);
        // (Every other one is bytes that still have to go to the card.)
        if let Some(sizes) = [Some(at::SHADER_LAZY), None, Some(at::CONSTANT_LAZY)][kind].filter(|_| slot % 2 == 1) {
            self.set(sizes + 2 * slot, LATE_BYTES);
        }
    }

    fn record(&self, slot: u32) -> usize {
        self.records + 32 * slot as usize
    }

    /// Constants of one draw: a record as the device writes it for the engine.
    fn constants(&mut self, slot: usize, address: u64, size: u32) {
        let record = self.m.of(constant_record(address, size));
        // SAFETY: just made.
        assert_eq!(unsafe { Views::constants_at(record as u64) }, Some((address, size)));
        self.bind(2, slot, record);
    }

    fn arena_words(&self, at: usize, w: &[u32]) {
        w.iter().enumerate().for_each(|(i, w)| put(self.arena + at + 4 * i, *w));
    }

    fn write(&self, address: u64, w: &[u32]) {
        // SAFETY: the tests' own words.
        unsafe { self.r.space.write(address, w.as_ptr().cast(), 4 * w.len() as u64) }.expect("written");
    }

    /// Ends the recorder's list (it runs at once) and reads what programs wrote.
    fn results(&mut self, count: usize) -> Vec<u32> {
        self.rec.end();
        let (buffer, at) = self.r.space.place(RESULTS).expect("the results' memory");
        let bytes = self.gpu.read_buffer(buffer, at, 4 * count as u64);
        bytes.chunks(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect()
    }

    /// (What the recorder counted in a list that is still open is not in it before [`Recorder::tell`].)
    fn count(&self, of: impl Fn(&Counts) -> &AtomicU64) -> u64 {
        of(&self.r.counts).load(Relaxed)
    }

    fn quiet(&self) {
        let mut said = self.gpu.complaints();
        // (A remark on speed: the engine says what it clears a texture to when it does.)
        said.retain(|s| !s.contains("did not pass any clear value"));
        assert!(said.is_empty(), "{}", said.join(" | "));
        assert!(self.r.whys.lock().unwrap().is_empty(), "{}", self.r.line());
    }
}

/// As the engine's device writes it ([`super::super::records`]).
fn constant_record(address: u64, size: u32) -> [u32; 8] {
    super::super::records::constants(address, size, super::super::records::NOWHERE)
}

/// How the finished programs find what a word names (`native_compute.hlsli`).
const FINDS: &str = "
    ByteAddressBuffer t_tables : register(t252, space1);
    ByteAddressBuffer t_shifts : register(t253, space1);
    uint table_at(uint word) { return (word >> 5) << 2; }
    uint entry(uint word, uint n) { return t_tables.Load(table_at(word) + 4 * n); }
    uint plain_raw(uint word, uint at) {
        bool arena = int(word) < 0;
        ByteAddressBuffer b = ResourceDescriptorHeap[arena ? 606783 : word];
        return b.Load((arena ? word << 4 : t_shifts.Load(4 * word)) + at);
    }
    uint packed_raw(uint word, uint at) {
        bool arena = int(word) < 0;
        ByteAddressBuffer b = ResourceDescriptorHeap[arena ? 606783 : word & 0xfffffff];
        return b.Load((arena ? word << 4 : (word >> 28) * 4) + at);
    }
    struct Rows { uint4 row[16]; };
";

const READS: &str = "
    cbuffer W : register(b0) { uint4 w[2]; };
    ByteAddressBuffer taken : register(t128, space1);
    cbuffer Taken : register(b128, space1) { uint4 taken_rows[1]; };
    Buffer<float4> alone : register(t0, space2);
    Buffer<float4> first : register(t1, space2);
    Buffer<float4> second : register(t2, space2);
    ByteAddressBuffer raw_alone : register(t3, space2);
    Buffer<float4> third : register(t4, space2);
    ByteAddressBuffer raw_among : register(t5, space2);
    ByteAddressBuffer theirs : register(t3, space1);
    RWByteAddressBuffer o : register(u4, space1);
    [numthreads(1, 1, 1)] void main() {
        o.Store(0, w[0].x);
        o.Store(4, raw(entry(w[0].y, 0), 4));
        o.Store(8, raw(entry(w[0].y, 1), 8));
        ConstantBuffer<Rows> c = ResourceDescriptorHeap[entry(w[0].y, 5)];
        o.Store(12, c.row[1].y);
        o.Store(16, raw(entry(w[0].z, 0), 0));
        o.Store(20, raw(entry(w[0].z, 1), 4));
        ConstantBuffer<Rows> d = ResourceDescriptorHeap[entry(w[0].z, 2)];
        o.Store(24, d.row[0].z);
        o.Store(28, taken.Load((w[1].x & 3) * 4));
        o.Store(32, taken_rows[0].w);
        o.Store(36, asuint(alone[1].x));
        o.Store(40, asuint(first[0].y));
        o.Store(44, asuint(second[0].z));
        o.Store(48, theirs.Load(4));
        o.Store(52, raw(entry(w[0].y, 6), 0));
        o.Store(56, w[1].y);
        // (Views in tables have their shifts from the top of the word down.)
        o.Store(60, raw_alone.Load((w[1].x >> 2 * (15 - 3) & 3) * 4 + 4));
        o.Store(64, raw_among.Load((w[1].x >> 2 * (15 - 5) & 3) * 4 + 4));
        o.Store(68, asuint(third[1].x));
#ifdef OWN_VIEW
        o.Store(72, raw(entry(w[0].y, 8), 0));
#endif
    }";

/// Persistent views of the tests: bytes with their shift, numbers, constants.
fn persistent(d: &Desk) {
    let bytes = |address, shift| BufferView { unordered: false, form: Form::Raw, address, count: 64, shift, stride: 1 };
    let numbers = |address| BufferView { unordered: false, form: Form::Typed { format: 2, texel: 16 }, address, count: 8, shift: 0, stride: 0 };
    assert!(d.r.views.buffer(7, &bytes(HIGH + 0x100, 4)));
    assert!(d.r.views.buffer(8, &bytes(HIGH + 0x200, 8)));
    assert!(d.r.views.buffer(9, &numbers(HIGH + 0x300)));
    assert!(d.r.views.buffer(10, &numbers(HIGH + 0x400)));
    for (slot, at) in [(20, 0x1000), (22, 0x1100)] {
        d.r.views.describe(slot, &Says::Constant { address: HIGH + at, size: 256 });
        assert!(d.r.views.is_short(slot), "constants of the card's memory have a short address");
    }
    assert!(d.r.views.buffer(21, &bytes(HIGH + 0x500, 12)));
}

/// Every way a program gets at something, in a dispatch between draws; then what a change costs. Both kinds of programs: those that find
/// a raw view's shift in a list, and those that find it in the table's word.
/// Its arguments and what its shaders read come from a dispatch without a barrier of the engine's between them.
#[test]
fn a_draw_waits_for_another_threads_pipeline_but_not_for_long() {
    use std::time::Duration;
    let asked = std::cell::Cell::new(0);
    let third = || {
        asked.set(asked.get() + 1);
        asked.get() == 3
    };
    assert!(soon(Duration::from_secs(5), third) && asked.get() == 3);
    assert!(!soon(Duration::from_millis(1), || false));
}

#[test]
fn only_the_far_windows_wait_unasked() {
    let indirect = Work::Indirect { kind: 0, address: HIGH };
    assert!(waits_for_windows(Some(0xa09d_cf11_2c93_45a7), indirect));
    assert!(!waits_for_windows(Some(0xa09d_cf11_2c93_45a7), Work::Vertices { count: 3, instances: 1, first: 0 }));
    assert!(!waits_for_windows(Some(0xa09d_cf11_2c93_45a6), indirect) && !waits_for_windows(None, indirect));
}

/// The screen's particles get no more groups than a card may be given, and the engine's own number where that is one.
#[test]
fn a_runaway_count_of_particles_is_held() {
    let Some(code) = compiled("cs_6_6", "RWByteAddressBuffer o : register(u4, space1); [numthreads(1, 1, 1)] void main() { o.InterlockedAdd(0, 1); }") else { return };
    let data = Data { stage: COMPUTE, roots: [vec![], vec![], vec![ROOT_UAV]], ..Data::default() }.written();
    const PARTICLES: u64 = 0x186d_e577_8eb5_55c8;
    let object = Object { programs: vec![(5, PARTICLES)], parts: vec![] };
    let Some(mut d) = Desk::new("particles", &[(PARTICLES, 3, 0, data, code)], &[object]) else { return };
    let program = d.m.take(0x130);
    put(program + 0x108, [0xffu8; 4]);
    put(program + 0x112, [ROOT_UAV, 1]);
    put(program + 0x120, 1usize);
    d.set(at::PROGRAM, program);
    d.set(Pipe::Compute.values().3, RESULTS);
    let mut ran = |groups: [u32; 3]| {
        d.write(RESULTS, &[0]);
        // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
        unsafe { d.rec.dispatch(groups, None) };
        (d.results(1)[0], d.r.whys.lock().unwrap().values().sum::<u64>())
    };
    assert_eq!(ran([3, 2, 1]), (6, 0));
    assert_eq!(ran([70_000, 1, 1]), (65_535, 1));
    assert_eq!(ran([u32::MAX, u32::MAX, 1]), (0, 2));
    d.rec.segment();
    let said = d.gpu.complaints();
    assert!(said.is_empty(), "{said:?}");
}

/// On a real list and a card that answers when it does: a job in a row of materials that has nothing to do is left out after a while, and is back once it has.
#[test]
fn a_job_the_card_calls_empty_is_left_out_until_it_is_not() {
    let Some(code) = compiled("cs_6_6", "RWByteAddressBuffer o : register(u4, space1); [numthreads(1, 1, 1)] void main() { o.InterlockedAdd(0, 1); }") else { return };
    let data = Data { stage: COMPUTE, roots: [vec![], vec![], vec![ROOT_UAV]], ..Data::default() }.written();
    const JOB: u64 = 0x3a1e_0000_0000_50b5;
    let object = Object { programs: vec![(5, JOB)], parts: vec![] };
    let Some(mut d) = Desk::new("empty jobs", &[(JOB, 3, 0, data, code)], &[object]) else { return };
    let program = d.m.take(0x130);
    put(program + 0x108, [0xffu8; 4]);
    put(program + 0x112, [ROOT_UAV, 1]);
    put(program + 0x120, 1usize);
    d.set(at::PROGRAM, program);
    d.set(Pipe::Compute.values().3, RESULTS);
    const NUMBERS: u64 = HIGH + 0x2000;
    // Whether it was left out, and how often it ran.
    let mut job = |groups: u32| {
        d.write(RESULTS, &[0]);
        d.write(NUMBERS, &[groups, 1, 1]);
        // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
        let left_out = unsafe {
            // (It says which program is bound.)
            d.rec.dispatch([0; 3], Some(NUMBERS));
            d.rec.materials.bins();
            (0..16).for_each(|other| _ = shiraz_fixes::empty_jobs::ask(&mut d.rec.materials, other, NUMBERS));
            let list = d.rec.list();
            let left_out = d.rec.empty_job(&list, Some(NUMBERS));
            if !left_out {
                d.rec.dispatch([0; 3], Some(NUMBERS));
            }
            left_out
        };
        std::thread::sleep(Duration::from_millis(20));
        (left_out, d.results(1)[0])
    };
    assert_eq!(job(0), (false, 0), "nothing is left out unasked");
    let tried = (0..300).map(|_| job(0)).take_while(|&(left_out, _)| !left_out).count();
    if tried < 300 {
        let runs = (0..200).map(|_| job(1)).position(|(left_out, _)| !left_out);
        assert!(runs.is_some(), "it never came back");
        assert!(!job(1).0, "and it stays");
    }
    d.rec.segment();
    let said = d.gpu.complaints();
    assert!(said.is_empty(), "{said:?}");
    assert!(tried < 300, "never left out");
}

#[test]
fn whatever_makes_blocks_waits_unasked() {
    let of = |compute, pixel| [compute, None, pixel];
    assert!(waits_for_blocks(of(None, Some(0x7684_dd77_8f02_c82f)), false) && !waits_for_blocks(of(None, Some(0x52)), false));
    assert!(waits_for_blocks(of(Some(0x542c_f11d_9113_c8ad), None), true) && !waits_for_blocks(of(Some(0x54), None), true));
    // (A context keeps the names of the last program of the other kind.)
    assert!(!waits_for_blocks(of(Some(0x542c_f11d_9113_c8ad), Some(0x52)), false) && !waits_for_blocks(of(None, None), true));
}

/// A copy out of a texture shaders write waits for them, also where the engine has no barrier in between; one out of any other does not.
#[test]
fn a_copy_waits_for_the_shaders_that_wrote_its_source() {
    let Some(mut d) = Desk::new("copy_waits", &[], &[]) else { return };
    let (to, ..) = d.texture(28, 0, 1, false, 0x9_0000_0000);
    let (written, ..) = d.texture(28, UNORDERED, 1, false, 0);
    let (plain, ..) = d.texture(28, 0, 1, false, 0x9_0010_0000);
    // (Blocks were made in this frame.)
    assert!(waits_for_blocks([Some(0x542c_f11d_9113_c8ad), None, None], true) && blocks_are_made(super::super::frames::now()));
    for (from, waits) in [(written, 1), (plain, 0), (written, 1)] {
        let (to, from) = (d.end(0, to, [0; 2], [0; 6], 0), d.end(0, from, [0; 2], [0; 6], 0));
        // Once so that all three are known, and then with nothing left to wait for.
        d.copy(to, from);
        let list = d.rec.list();
        d.rec.tracker.emit(&list);
        let before = d.rec.tracker.counts.emitted;
        d.copy(to, from);
        assert_eq!(d.rec.tracker.counts.emitted - before, waits);
    }
}

#[test]
fn a_dispatch_reads_everything_the_engine_bound() {
    for (flags, raw) in [(0, "plain_raw"), (1, "packed_raw")] {
        let Some(code) = compiled("cs_6_6", &format!("#define raw {raw}\n#define OWN_VIEW\n{FINDS}{READS}")) else { return };
        if !reads(raw, flags, code) {
            return;
        }
    }
}

fn reads(name: &str, flags: u32, code: Vec<u8>) -> bool {
    let data = Data {
        stage: COMPUTE,
        // (Number, title's parameter, source, dword.)
        words: vec![
            [0, u32::from(CONSTANTS), FROM_CONSTANTS, 2],
            [1, u32::from(TABLE_A), TABLE, 0],
            [2, u32::from(TABLE_B), TABLE, 0],
            [4, 0, SHIFTS, 0],
            [5, u32::from(CONSTANTS), FROM_CONSTANTS, 0],
        ],
        roots: [vec![128], vec![ROOT_SRV, 252, 253, 128], vec![ROOT_UAV]],
        slot_views: vec![[u32::from(TABLE_A), 5], [u32::from(TABLE_B), 2]],
        cbvs: vec![[128, u32::from(TABLE_A), 4]],
        raw_srvs: vec![[128, u32::from(TABLE_A), 3, 0]],
        srvs: [(2, 10), (2, 10), (7, 10), (1, 11), (2, 10), (3, 11)].iter().zip(0..).map(|(&(entry, shape), n)| [n, u32::from(TABLE_A), entry, shape]).collect(),
        bundle: 2,
        flags,
        ..Data::default()
    };
    let object = Object { programs: vec![(5, 0xc0de)], parts: vec![] };
    let Some(mut d) = Desk::new(name, &[(0xc0de, 3, 0, data.written(), code)], &[object]) else { return false };
    persistent(&d);
    let floats = |f: [f32; 8]| f.map(f32::to_bits);
    d.write(HIGH + 0x100, &[0, 70, 71, 72, 73]);
    d.write(HIGH + 0x200, &[0, 0, 80, 81, 82]);
    d.write(HIGH + 0x300, &floats([0.0, 0.5, 0.0, 0.0, 9.25, 0.0, 0.0, 0.0]));
    d.write(HIGH + 0x400, &floats([0.0, 0.0, 10.5, 0.0, 0.0, 0.0, 0.0, 0.0]));
    d.write(HIGH + 0x500, &[0, 0, 0, 210, 211]);
    d.write(HIGH + 0x1000, &[200, 201]);
    d.write(HIGH + 0x1100, &[220, 221, 222]);
    // A view of a draw's own buffer, with no short address (its memory is shown in place): its cell decodes it, and the
    // table's word must use that decoding rather than decode the record again.
    crate::system::pieces::open_with(&d.gpu.device).expect("pieces of memory");
    let piece = crate::system::pieces::new(1 << 20, 0).expect("a piece of memory") as u64;
    let transient_at = piece + 0x100;
    // SAFETY: the piece is ours and is large enough.
    unsafe { std::ptr::copy_nonoverlapping([111u32, 222, 333].as_ptr().cast::<u8>(), transient_at as *mut u8, 12) };
    d.r.space.show(transient_at, 12, Wants::Always("a test's own view")).expect("shown");
    assert!(d.r.space.is_shown(transient_at));
    assert!(d.r.space.short(transient_at, 12).is_none(), "the view should need a slot of the ring");
    let own_record = d.m.of(
        super::super::records::of_object(false, Name::of(api::buffer(transient_at, 12)), None, super::super::records::NOWHERE)
            .expect("a record of the view"),
    );
    d.bind(0, 8, own_record);
    // The first table is put together for the draw, the second is a run of persistent records from number 20 on.
    let a = d.layout(9, &[(3, 1), (4, 3), (5, 2), (6, 7), (8, 8)], &[], &[(1, 0), (2, 4), (9, 5), (11, 6)]);
    let b = d.layout(3, &[(3, 0), (3, 1), (3, 2)], &[], &[]);
    let program = d.m.take(0x130);
    [0xffu8, 0xff, TABLE_A, TABLE_B].iter().enumerate().for_each(|(i, s)| put(program + 0x108 + i, *s));
    put(program + 0xe8 + 16, a);
    put(program + 0xe8 + 24, b);
    put(program + 0x10e, [CONSTANTS, 4]);
    put(program + 0x110, [ROOT_SRV, 1]);
    put(program + 0x112, [ROOT_UAV, 1]);
    put(program + 0x120, 1usize);
    d.set(at::PROGRAM, program);
    [(3, 7), (4, 8), (5, 9), (6, 10)].iter().for_each(|&(slot, record)| d.bind(0, slot, d.record(record)));
    d.arena_words(0x40, &[11, 12, 13, 14]);
    d.arena_words(0x100, &[0, 0, 0, 42]);
    d.arena_words(0x200, &[0, 0, 0, 0, 0, 52]);
    d.constants(1, ARENA + 0x40, 16);
    // (The engine's own code names the arena by the processor's address in places.)
    d.constants(2, d.arena as u64 + 0x100, 16);
    d.constants(9, ARENA + 0x200, 64);
    let (ready, constants, shader, unordered) = Pipe::Compute.values();
    d.set(ready + 24, d.record(20) as u64 + 0x7000_0000_0000);
    d.set(constants, [1u32, 2, 1234, 4]);
    d.set(shader, HIGH + 0x204);
    d.set(unordered, RESULTS);

    let transient_before = d.r.views.transient_count();
    // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    // (Nothing is bound to the slot of entry 6, and the engine has no null for it here: zero.)
    let mut want = [1234, 12, 72, 52, 200, 211, 222, 80, 42, 9.25f32.to_bits(), 0.5f32.to_bits(), 10.5f32.to_bits(), 80, 0, 1, 71, 81, 9.25f32.to_bits(), 111];
    assert_eq!(d.results(want.len()), want);
    assert_eq!(d.r.views.transient_count(), transient_before, "a cell's decoded view is reused by the table's word");
    assert_eq!((d.ran.lock().unwrap().tokens.len(), d.count(|c| &c.lists), d.count(|c| &c.dispatches)), (1, 1, 1));

    // The same again: nothing is put together anew but what a new list has to have.
    unsafe {
        d.rec.dispatch([1, 1, 1], None);
        d.rec.tell();
        let before = [&d.r.counts.tables, &d.r.counts.table_words, &d.r.counts.runs].map(|c| c.load(Relaxed));
        assert_eq!((d.count(|c| &c.constants), d.count(|c| &c.constants_kept)), (2, 0), "a list looks them up once");
        d.rec.dispatch([1, 1, 1], None);
        d.rec.tell();
        assert_eq!((d.count(|c| &c.constants), d.count(|c| &c.constants_kept)), (3, 1));
        assert_eq!([&d.r.counts.tables, &d.r.counts.table_words, &d.r.counts.runs].map(|c| c.load(Relaxed)), before);
        // Other constants for the next one: the table is another, and only it. (It writes where the others did, in the same list: the engine
        // says so between them, else the card may run them side by side and any of them can be the last to write.)
        d.rec.tracker.memory();
        d.arena_words(0x300, &[0, 99]);
        d.constants(1, ARENA + 0x300, 16);
        d.raise(engine::table_bits(2));
        d.set(constants + 8, 77u32);
        d.rec.dispatch([1, 1, 1], None);
        d.rec.tell();
        assert_eq!(d.count(|c| &c.tables), before[0] + 1);
        assert_eq!(d.count(|c| &c.constants_kept), 1, "another table");
    }
    (want[0], want[1]) = (77, 99);
    assert_eq!(d.results(want.len()), want);

    // A wait the engine puts into its list ends ours: what comes is another, of the same list of its.
    unsafe {
        d.rec.end();
        d.set(constants + 8, 78u32);
        d.rec.dispatch([1, 1, 1], None);
        want[0] = 78;
        assert_eq!(d.results(want.len()), want);
        let tokens = d.ran.lock().unwrap().tokens.clone();
        assert!(tokens.len() > 2 && tokens.iter().all(|t| *t == tokens[0]), "{tokens:x?}");
    }

    // The number of groups by an address of the card's: none is a dispatch of nothing.
    d.write(HIGH + 0x2000, &[0, 1, 1, 1, 1, 1]);
    let looks = crate::render::sheet::Programs::new(&d.gpu.device).unwrap();
    listing::begin(&d.gpu.device, &looks).unwrap();
    unsafe {
        d.set(constants + 8, 79u32);
        d.rec.dispatch([0; 3], Some(HIGH + 0x2000));
        assert_eq!(d.results(want.len()), want);
        d.rec.dispatch([0; 3], Some(HIGH + 0x200c));
        want[0] = 79;
        assert_eq!(d.results(want.len()), want);
    }
    // (And both are in the list of the frame, with the numbers the card used.)
    let list = listing::end().unwrap().text().unwrap();
    let mut lines: Vec<&str> = list.lines().collect();
    // (First the lists in the order they ran in: each dispatch had one to itself.)
    let ran = lines.remove(0).strip_prefix("RAN ").unwrap();
    // (What tests beside this one did meanwhile is in it as well.)
    lines.retain(|l| l.contains(&format!("dispatch at {:#x}", HIGH + 0x2000)) || l.contains(&format!("dispatch at {:#x}", HIGH + 0x200c)));
    assert_eq!(lines.len(), 2, "{list}");
    let ours: Vec<&str> = lines.iter().map(|l| l.split('.').next().unwrap()).collect();
    assert_eq!(ran.split(' ').filter(|n| ours.contains(n)).collect::<Vec<_>>(), ours);
    let bytes = d.r.bytes_at(HIGH + 0x2000, 24);
    assert!(bytes.starts_with("     0: 00000000 00000001 00000001 00000001 | 0.000000e0 1.4") && bytes.lines().count() == 2, "{bytes}");
    for (line, end) in lines.iter().zip([format!("dispatch at {:#x}", HIGH + 0x2000), format!("dispatch at {:#x}", HIGH + 0x200c)]) {
        assert!(line.contains(" cs=") && line.contains(&end), "{line}");
    }
    assert!(lines[0].ends_with(" ARGS [0, 1, 1]") && lines[1].ends_with(" ARGS [1, 1, 1]"), "{list}");
    println!("{list}");
    // Constants that begin between two multiples of 256, as in the game's files: read by their address, and from one copy both as a root
    // view and through a slot, for as long as nobody writes them.
    let between = HIGH + 0x1250;
    d.write(between, &[600, 601, 602, 603, 604, 605]);
    d.r.views.describe(23, &Says::Constant { address: between, size: 64 });
    put(d.record(23), constant_record(between, 64));
    [1, 2, 9].iter().for_each(|&slot| d.bind(2, slot, d.record(23)));
    d.raise(engine::table_bits(2));
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    (want[1], want[8], want[3]) = (601, 603, 605);
    assert_eq!(d.results(want.len()), want);
    assert_eq!((d.r.kept.numbers(), d.count(|c| &c.beside)), ((1, 0, 0), 0));
    // (`results` ran the list: the next one asks again.)
    for (n, first) in [600u32, 610].into_iter().enumerate() {
        d.write(between, &[first, first + 1, first + 2, first + 3, first + 4, first + 5]);
        d.raise(engine::table_bits(2));
        unsafe { d.rec.dispatch([1, 1, 1], None) };
        (want[1], want[8], want[3]) = (first + 1, first + 3, first + 5);
        assert_eq!(d.results(want.len()), want);
        assert_eq!((d.r.kept.numbers(), d.count(|c| &c.beside)), ((1, n as u64 + 1, 0), 0));
    }
    // Constants in the title's own memory, which has no short address: a draw's own (one copy for the list), and those a record keeps.
    let own = d.m.take(3 << 16).next_multiple_of(1 << 16);
    put(own + 0x50, [700u32, 701, 702, 703, 704, 705]);
    put(own + 0x150, [800u32, 801, 802, 803, 804, 805]);
    [1, 2, 9].iter().for_each(|&slot| d.constants(slot, own as u64 + 0x50, 64));
    d.raise(engine::table_bits(2));
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    (want[1], want[8], want[3]) = (701, 703, 705);
    assert_eq!(d.results(want.len()), want);
    assert_eq!((d.count(|c| &c.beside), d.count(|c| &c.beside_bytes)), (1, 64));
    put(d.record(24), constant_record(own as u64 + 0x150, 64));
    d.r.views.describe(24, &Says::Constant { address: own as u64 + 0x150, size: 64 });
    // (Copied with the record: what the engine does there afterwards belongs to another.)
    put(own + 0x150, [0u32; 6]);
    [1, 2, 9].iter().for_each(|&slot| d.bind(2, slot, d.record(24)));
    d.raise(engine::table_bits(2));
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    (want[1], want[8], want[3]) = (801, 803, 805);
    assert_eq!(d.results(want.len()), want);
    assert_eq!((d.count(|c| &c.beside), d.r.kept.numbers().0), (1, 1));
    // A lasting record the engine writes anew while it is bound, and says nothing of it: the next call in the same list has what it says now.
    let kept = d.count(|c| &c.constants_kept);
    for (n, first) in [850u32, 860].into_iter().enumerate() {
        let at = HIGH + 0x1400 + 0x100 * n as u64;
        d.write(at, &[first, first + 1, first + 2, first + 3, first + 4, first + 5]);
        put(d.record(24), constant_record(at, 64));
        d.r.views.describe(24, &Says::Constant { address: at, size: 64 });
        d.rec.tracker.memory();
        unsafe { d.rec.dispatch([1, 1, 1], None) };
    }
    assert_eq!(d.results(want.len())[8], 863);
    assert_eq!(d.count(|c| &c.constants_kept), kept);
    // The engine's own record for no constants, copied into a slot: nought, and nothing is said about it.
    let none = [u32::from_le_bytes(*b"vVIE"), 0x17ae, 1, 0, 0, 0, 0, 0];
    let engines = d.m.of(none);
    put(d.r.engine.nulls[2], engines);
    put(d.record(25), none);
    unsafe { d.r.views.record(25, d.record(25) as u64) };
    [1, 2, 9].iter().for_each(|&slot| d.bind(2, slot, d.record(25)));
    d.raise(engine::table_bits(2));
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    (want[1], want[8], want[3]) = (0, 0, 0);
    assert_eq!(d.results(want.len()), want);
    d.rec.segment();
    d.r.frame();
    d.quiet();
    true
}

/// The same program finds its two tables at each other's slots in the same list, though neither table is another one: what was put together
/// for the first call must not answer for the second.
#[test]
fn tables_that_change_places_show_what_they_hold_now() {
    let Some(code) = compiled("cs_6_6", &format!("#define raw plain_raw\n{FINDS}{READS}")) else { return };
    let data = Data {
        stage: COMPUTE,
        words: vec![
            [0, u32::from(CONSTANTS), FROM_CONSTANTS, 2],
            [1, u32::from(TABLE_A), TABLE, 0],
            [2, u32::from(TABLE_B), TABLE, 0],
            [4, 0, SHIFTS, 0],
            [5, u32::from(CONSTANTS), FROM_CONSTANTS, 0],
        ],
        roots: [vec![128], vec![ROOT_SRV, 252, 253, 128], vec![ROOT_UAV]],
        slot_views: vec![[u32::from(TABLE_A), 5], [u32::from(TABLE_B), 2]],
        cbvs: vec![[128, u32::from(TABLE_A), 4]],
        raw_srvs: vec![[128, u32::from(TABLE_A), 3, 0]],
        srvs: [(2, 10), (2, 10), (7, 10), (1, 11), (2, 10), (3, 11)].iter().zip(0..).map(|(&(entry, shape), n)| [n, u32::from(TABLE_A), entry, shape]).collect(),
        bundle: 2,
        ..Data::default()
    };
    let object = Object { programs: vec![(5, 0xc0de)], parts: vec![] };
    let Some(mut d) = Desk::new("tables-change-places", &[(0xc0de, 3, 0, data.written(), code)], &[object]) else { return };
    persistent(&d);
    d.write(HIGH + 0x100, &[0, 70, 71, 72, 73]);
    d.write(HIGH + 0x200, &[0, 0, 80, 81, 82]);
    d.write(HIGH + 0x300, &[0, 0.5f32.to_bits(), 0, 0, 9.25f32.to_bits(), 0, 0, 0]);
    d.write(HIGH + 0x400, &[0, 0, 10.5f32.to_bits(), 0, 0, 0, 0, 0]);
    d.write(HIGH + 0x500, &[0, 0, 0, 210, 211]);
    d.write(HIGH + 0x1000, &[200, 201]);
    d.write(HIGH + 0x1100, &[220, 221, 222]);
    let a = d.layout(8, &[(3, 1), (4, 3), (5, 2), (6, 7)], &[], &[(1, 0), (2, 4), (9, 5), (11, 6)]);
    let b = d.layout(3, &[(3, 0), (3, 1), (3, 2)], &[], &[]);
    let program = d.m.take(0x130);
    [0xffu8, 0xff, TABLE_A, TABLE_B].iter().enumerate().for_each(|(i, s)| put(program + 0x108 + i, *s));
    put(program + 0xe8 + 16, a);
    put(program + 0xe8 + 24, b);
    put(program + 0x10e, [CONSTANTS, 4]);
    put(program + 0x110, [ROOT_SRV, 1]);
    put(program + 0x112, [ROOT_UAV, 1]);
    put(program + 0x120, 1usize);
    d.set(at::PROGRAM, program);
    [(3, 7), (4, 8), (5, 9), (6, 10)].iter().for_each(|&(slot, record)| d.bind(0, slot, d.record(record)));
    d.arena_words(0x40, &[11, 12, 13, 14]);
    d.arena_words(0x100, &[0, 0, 0, 42]);
    d.arena_words(0x200, &[0, 0, 0, 0, 0, 52]);
    d.constants(1, ARENA + 0x40, 16);
    d.constants(2, d.arena as u64 + 0x100, 16);
    d.constants(9, ARENA + 0x200, 64);
    let (ready, constants, shader, unordered) = Pipe::Compute.values();
    d.set(ready + 24, d.record(20) as u64 + 0x7000_0000_0000);
    d.set(constants, [1u32, 2, 1234, 4]);
    d.set(shader, HIGH + 0x204);
    d.set(unordered, RESULTS);
    // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
    unsafe {
        d.rec.dispatch([1, 1, 1], None);
        // Swap which root slot (0/1) names table a and table b. Layouts, ready tables and their stamps stay the same.
        put(program + 0x108 + 2, TABLE_B);
        put(program + 0x108 + 3, TABLE_A);
        d.rec.tracker.memory();
        d.rec.dispatch([1, 1, 1], None);
    }
    let same_list = d.results(18);
    // SAFETY: as above; a fresh list resolves the swapped mapping without any cached run.
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    let fresh_list = d.results(18);
    assert_eq!(same_list, fresh_list, "a list goes on with what a new one would show");
    d.rec.segment();
    d.r.frame();
}

#[test]
fn a_plain_table_word_reuses_the_cell_view_and_rejects_a_stale_one() {
    let Some(code) = compiled("cs_6_6", "RWByteAddressBuffer o : register(u4, space1); [numthreads(1,1,1)] void main() { o.Store(0, 0); }") else { return };
    let data = Data::of(COMPUTE).written();
    let object = Object { programs: vec![(5, 0xc0de)], parts: vec![] };
    let Some(mut d) = Desk::new("words", &[(0xc0de, 3, 0, data, code)], &[object]) else { return };
    crate::system::pieces::open_with(&d.gpu.device).expect("pieces of memory");
    let piece = crate::system::pieces::new(1 << 20, 0).expect("a piece of memory") as u64;
    let shown = |d: &mut Desk, at: u64, bytes: [u32; 3]| {
        // SAFETY: the piece is ours and is large enough.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<u8>(), at as *mut u8, 12) };
        d.r.space.show(at, 12, Wants::Always("a test's own view")).expect("shown");
        assert!(d.r.space.short(at, 12).is_none(), "no short address");
        d.m.of(
            super::super::records::of_object(false, Name::of(api::buffer(at, 12)), None, super::super::records::NOWHERE)
                .expect("a record of the view"),
        )
    };
    let first = shown(&mut d, piece + 0x100, [111, 222, 333]) as u64;
    let second = shown(&mut d, piece + 0x200, [444, 555, 666]) as u64;
    // A table put together for the draw, with no numbered or halved entries: `words` takes its plain loop.
    d.rec.tables[1][0] = Table { run: NONE, cells: vec![Cell { record: first, known: false, ..EMPTY }], stamp: 1, ..Default::default() };
    let plan = Plan { slot_entries: Vec::new(), slot_ranges: Vec::new(), system: None, stages: Vec::new(), dwords: 0 };
    let stage = StagePlan {
        stage: super::super::desc::Stage::Compute,
        words: None,
        root_srvs: Vec::new(),
        root_uavs: Vec::new(),
        root_cbvs: Vec::new(),
        cbvs: Vec::new(),
        raw_srvs: Vec::new(),
        structures: Vec::new(),
        pool: None,
        srvs: Vec::new(),
        uavs: Vec::new(),
        samplers: Vec::new(),
        halves: Vec::new(),
        half_ranges: Vec::new(),
    };
    let before = d.r.views.transient_count();
    // SAFETY: the table and plan are ours, and the recorder records on this thread.
    let _at = unsafe { d.rec.words(1, 0, 0, false, &plan, 0, &stage) };
    assert_ne!(d.rec.tables[1][0].cells[0].slot, NONE);
    assert_eq!(d.r.views.transient_count(), before, "the cell's decoded view is reused by the plain table word");
    // A view decoded for another record must not be taken for this one.
    let v = match unsafe { d.r.views.raw_view(first) } {
        RawView::Buffer(v) => v,
        RawView::None | RawView::Other => panic!("the record is a buffer view"),
    };
    d.rec.last_view = Some((first, v));
    let cell = Cell { record: second, slot: NONE, short: 0, va: 0, known: true };
    // SAFETY: this cell's record is valid and the recorder records on this thread.
    let slot = unsafe { d.rec.slot_of_cell(1, 0, 0, cell) };
    assert_ne!(slot, NONE);
    assert_eq!(d.r.views.transient_count(), before + 1, "a stale view is not reused");
}

/// A table of as many entries as fit into a piece is written there; the call that wants a longer one is left out, and the next one runs again.
#[test]
fn a_table_longer_than_its_room_is_refused() {
    let code = format!("{FINDS} cbuffer W : register(b0) {{ uint4 w[1]; }}; RWByteAddressBuffer o : register(u4, space1); [numthreads(1, 1, 1)] void main() {{ o.Store(0, entry(w[0].x, 0) + 1); }}");
    let Some(code) = compiled("cs_6_6", &code) else { return };
    let data = Data { stage: COMPUTE, words: vec![[0, u32::from(TABLE_A), TABLE, 0]], roots: [vec![], vec![252, 253], vec![ROOT_UAV]], ..Data::default() }.written();
    let object = Object { programs: vec![(5, 0xc0de)], parts: vec![] };
    let Some(mut d) = Desk::new("too-long", &[(0xc0de, 3, 0, data, code)], &[object]) else { return };
    let program = d.m.take(0x130);
    put(program + 0x108, [0xffu8, 0xff, TABLE_A, 0xff]);
    put(program + 0x112, [ROOT_UAV, 1]);
    put(program + 0x120, 1usize);
    d.set(at::PROGRAM, program);
    d.set(Pipe::Compute.values().3, RESULTS);
    let mut ran = |entries: u16| {
        let layout = d.layout(entries, &[], &[], &[]);
        put(program + 0xe8 + 16, layout);
        d.raise(engine::table_bits(2));
        d.write(RESULTS, &[0]);
        // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
        unsafe { d.rec.dispatch([1, 1, 1], None) };
        assert!(d.rec.piece.1 <= PIECE);
        (d.results(1)[0] != 0, d.count(|c| &c.left_out), d.r.whys.lock().unwrap().values().sum::<u64>())
    };
    assert_eq!(ran(3), (true, 0, 0));
    assert_eq!(ran(MOST_WORDS as u16), (true, 0, 0));
    assert_eq!(ran(MOST_WORDS as u16 + 1), (false, 1, 1));
    assert_eq!(ran(u16::MAX), (false, 2, 2));
    assert_eq!(ran(4), (true, 2, 2));
    d.rec.segment();
    let said = d.gpu.complaints();
    assert!(said.is_empty(), "{said:?}");
}

const PLACES: &str = "
    cbuffer W : register(b0) { uint4 w[1]; };
    struct I { float2 at : POSITION; float4 colour : COLOR; };
    struct O { float4 at : SV_Position; float4 colour : TEXCOORD0; };
    O main(I i) { O o; o.at = float4(i.at, asfloat(w[0].x), 1); o.colour = i.colour; return o; }";
const COLOURS: &str = "
    cbuffer W : register(b0) { uint4 w[1]; };
    float4 main(float4 at : SV_Position, float4 colour : TEXCOORD0) : SV_Target {
        #ifdef QUAD
        if ((w[0].y >> ((uint(at.x) & 1) | (uint(at.y) & 1) << 1) & 1) == 0) discard;
        #endif
        return colour + float4(asfloat(plain_raw(entry(w[0].x, 0), 0)), 0, 0, 0); }";
/// Shows the depth it is tested against.
const SHOWS_DEPTH: &str = "
    Texture2D<float> depth : register(t0, space2);
    float4 main(float4 at : SV_Position, float4 colour : TEXCOORD0) : SV_Target { return float4(depth[uint2(at.xy)].xxx, 1); }";
const READS_PICTURE: &str = "
    Texture2D<float4> picture : register(t0, space2);
    RWByteAddressBuffer o : register(u4, space1);
    [numthreads(8, 8, 1)] void main(uint2 p : SV_DispatchThreadID) {
        uint4 c = uint4(picture[p] * 255 + 0.5);
        o.Store(4 * (p.y * 8 + p.x), c.x | c.y << 8 | c.z << 16 | c.w << 24); }";
const WRITES_PICTURE: &str = "
    RWTexture2D<unorm float4> picture : register(u0, space2);
    [numthreads(8, 8, 1)] void main(uint2 p : SV_DispatchThreadID) { picture[p] = float4(p.x / 255.0, p.y / 255.0, 0, 1); }";

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0xff00_ff00;
const BLUE: u32 = 0xffff_0000;
const MAGENTA: u32 = 0xffff_00ff;

/// A pipeline of the test: the console's topology, the pixel program, whether depth is written (else tested: at least as near as what is
/// there), whether it has bounds.
fn drawing(topology: u32, pixel: u64, writes: bool) -> Object {
    let mut inputs = words(&[2]);
    for (name, rest) in [(&b"POSITION\0"[..], [0, 16, 0, 0, 0, 0]), (b"COLOR\0", [0, 2, 1, 0, 0, 0])] {
        inputs.extend(words(&[name.len() as u32]));
        inputs.extend(name);
        inputs.extend(words(&rest));
    }
    Object {
        programs: vec![(0, 0x51), (1, pixel)],
        parts: vec![
            (10, words(&[3, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0])),
            (12, inputs),
            (14, words(&[topology])),
            (15, words(&[28, 0, 0, 0, 0, 0, 0, 0, 1])),
            (16, words(&[40])),
            (21, words(&[1, u32::from(writes), if writes { 8 } else { 7 }, 0, 0xffff, 1, 1, 1, 8, 1, 1, 1, 8, 1, 0])),
        ],
    }
}

/// Draws of every kind into one picture, read by a dispatch after a barrier of the engine's.
#[test]
fn draws_of_every_kind_make_the_picture_they_should() {
    let _one = crate::render::rr::MEASURES.lock().unwrap_or_else(|e| e.into_inner());
    let quad = format!("#define QUAD\n{FINDS}{COLOURS}");
    let sources = [("vs_6_0", PLACES), ("ps_6_6", &format!("{FINDS}{COLOURS}")), ("ps_6_6", &quad), ("ps_6_0", SHOWS_DEPTH), ("cs_6_0", READS_PICTURE), ("cs_6_0", WRITES_PICTURE)];
    let code: Vec<_> = sources.iter().map_while(|(profile, source)| compiled(profile, source)).collect();
    let Ok([places, colours, masked, shows, picture, writes]) = <[Vec<u8>; 6]>::try_from(code) else { return };
    let table = [0, u32::from(TABLE_A), TABLE, 0];
    let system = [vec![], vec![252, 253], vec![]];
    let a = u32::from(TABLE_A);
    let programs = [
        (0x51, 1, 0, Data { words: vec![[0, u32::from(CONSTANTS), FROM_CONSTANTS, 1]], ..Data::of(VERTEX) }.written(), places),
        (0x52, 2, 0, Data { words: vec![table], roots: system.clone(), ..Data::of(PIXEL) }.written(), colours),
        (0x52, 0, 0, Data { words: vec![table, [1, 0, MASK, 0]], roots: system, ..Data::of(PIXEL) }.written(), masked),
        (0x53, 2, 0, Data { srvs: vec![[0, a, 1, 2]], ..Data::of(PIXEL) }.written(), shows),
        (0x54, 3, 0, Data { srvs: vec![[0, a, 0, 2]], roots: [vec![], vec![], vec![ROOT_UAV]], ..Data::of(COMPUTE) }.written(), picture),
        (0x55, 3, 0, Data { uavs: vec![[0, a, 1, 2]], ..Data::of(COMPUTE) }.written(), writes),
    ];
    let objects = [
        drawing(19, 0x52, true),
        drawing(32, 0x52, true),
        drawing(3, 0x52, true),
        drawing(3, 0x53, false),
        Object { programs: vec![(5, 0x54)], parts: vec![] },
        Object { programs: vec![(5, 0x55)], parts: vec![] },
    ];
    let Some(mut d) = Desk::new("draws", &programs, &objects) else { return };
    // The engine's records of pipelines: made (its sign), and the API's object.
    let pipelines: Vec<usize> = (1..=4usize)
        .map(|object| {
            let p = d.m.take(0x40);
            put(p + 0x1d, 0x80u8);
            put(p + 0x38, object);
            p
        })
        .collect();
    // Both kinds of programs have one table: constants, a texture or two.
    let of_draws = d.layout(2, &[(4, 1)], &[], &[(1, 0)]);
    let of_dispatches = d.layout(2, &[(6, 0)], &[(2, 1)], &[]);
    let layout = d.m.take(0x90);
    put(layout + 0x30, of_draws);
    put(layout + 0x50, [TABLE_A, 0xff, 0xff, 0xff]);
    put(layout + 0x56, [CONSTANTS, 2]);
    // (Looked up, the pipeline is the one for triangles.)
    put(layout + 0x80, pipelines[2]);
    d.set(at::LAYOUT, layout);
    let compute = [5usize, 6].map(|object| {
        let p = d.m.take(0x130);
        put(p + 0xe8, of_dispatches);
        put(p + 0x108, [TABLE_A, 0xff, 0xff, 0xff]);
        put(p + 0x112, [ROOT_UAV, 1]);
        put(p + 0x120, object);
        p
    });
    d.set(Pipe::Compute.values().3, RESULTS);

    // The pictures: what the draws go to, their depth, and one a dispatch writes.
    let shape = |format, flags| [3, 0, 0, 0, 8, 0, 8, 1 | 1 << 16, format, 1, 0, 0, flags, 0u32];
    let [colour, depth, other] = [(28, TARGET), (40, DEPTH), (28, UNORDERED)].map(|(format, flags)| api::plain(shape(format, flags), 0));
    let onto = d.onto(0, colour, false, None);
    let deep = d.onto(0, depth, true, None);
    // Tested only: bit 0 of the third word.
    let tested = d.onto(0, depth, true, Some([40, 3, 1, 0, 0, 0]));
    d.r.views.own(30, colour, &shape(28, TARGET), None, false);
    d.r.views.own(31, depth, &shape(40, DEPTH), Some(&[41, 4, 0x1688, 0, 0, 1, 0, 0, 0, 0]), false);
    d.r.views.own(32, other, &shape(28, UNORDERED), Some(&[28, 4, 0, 0, 0, 0, 0, 0, 0, 0]), true);
    d.r.views.own(33, other, &shape(28, UNORDERED), None, false);
    d.set(at::TARGETS, onto);
    d.set(at::TARGET_COUNT, 1u32);
    d.set(at::DEPTH, deep);
    d.set(at::VIEWPORT, [0f32, 0.0, 8.0, 8.0, 0.0, 1.0]);

    // Vertices: three corners of all of it, four of its left half, a triangle over all of it.
    let places: [[f32; 2]; 10] =
        [[-1.0, 1.0], [-1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [0.0, 1.0], [0.0, -1.0], [-1.0, -1.0], [-1.0, 1.0], [3.0, 1.0], [-1.0, -3.0]];
    let colours = |n| [f32::from(n < 3), f32::from((3..7).contains(&n)), f32::from(n >= 7), 1.0];
    d.write(HIGH, &places.concat().iter().map(|f| f.to_bits()).collect::<Vec<_>>());
    d.write(HIGH + 0x100, &(0..10).flat_map(colours).map(f32::to_bits).collect::<Vec<_>>());
    d.write(HIGH + 0x400, &[1 << 16, 2, 2 | 3 << 16]);
    d.write(HIGH + 0x500, &[8 << 16 | 7, 9]);
    let buffer = |d: &mut Desk, address: u64, count: u32, stride: u16| {
        let o = d.m.take(0x40);
        put(o + 0x38, address);
        put(o + 8, count);
        // (Some engine buffers have more in the bits above.)
        put(o + 0xc, stride | 0x3000);
        o
    };
    let (of_places, of_colours) = (buffer(&mut d, HIGH, 10, 8), buffer(&mut d, HIGH + 0x80, 288, 1));
    // A place with nothing in it: the engine moves the rest up. The colours begin 128 bytes into their buffer.
    d.set(at::VERTEX, [of_places, 0, of_colours]);
    d.set(at::VERTEX_COUNT, 3u32);
    d.set(at::VERTEX_PLACE, [8u64, 0, 0x80 << 32 | 16]);
    let quads = buffer(&mut d, HIGH + 0x400, 6, 2);
    put(d.r.engine.quad_indices, quads);
    let own = buffer(&mut d, HIGH + 0x500, 3, 2);
    d.set(at::INDEX, own);
    d.arena_words(0x40, &[0f32.to_bits()]);
    d.arena_words(0x80, &[1f32.to_bits()]);
    d.constants(1, ARENA + 0x40, 16);
    d.bind(0, 4, d.record(31));
    let constants = Pipe::Graphics.values().1;
    let rows = |d: &Desk, from: i32, to: i32| d.set(at::SCISSOR, [0, from, 8, to - from]);

    // SAFETY: the context is as the engine leaves it before each draw, and this is its thread.
    unsafe {
        d.set(constants, [0u32, 0.6f32.to_bits()]);
        // All of it red, by three corners; wider than the viewport, as passes leave it that want no scissor.
        d.set(at::SCISSOR, [0i32, 0, 16384, 16384]);
        d.set(at::PIPELINE, pipelines[0]);
        d.set(at::TOPOLOGY, engine::RECTANGLES);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 0 });
        // (Before this one and the next three the light under skin is measured, as if the draws of it had just ended: each begins a list of its own
        // in its midst, and draws the same.)
        let skin = |d: &mut Desk| d.rec.skin_was_drawn();
        skin(&mut d);
        // The left half green, by four.
        d.set(at::PIPELINE, pipelines[1]);
        d.set(at::TOPOLOGY, engine::QUADS);
        d.rec.draw(Work::Vertices { count: 4, instances: 1, first: 3 });
        // Two rows blue, by indices, with the pipeline looked up.
        d.set(at::PIPELINE, 0usize);
        d.set(at::TOPOLOGY, 4u8);
        d.raise(engine::PIPELINE);
        rows(&d, 0, 2);
        skin(&mut d);
        d.rec.draw(Work::Indices { count: 3, instances: 1, first: 0, base: 0 });
        // Two rows with other constants, by arguments of the card's.
        d.write(HIGH + 0x600, &[3, 1, 7, 0]);
        d.constants(1, ARENA + 0x80, 16);
        d.raise(engine::table_bits(0));
        rows(&d, 6, 8);
        skin(&mut d);
        d.rec.draw(Work::Indirect { kind: 0, address: HIGH + 0x600 });
        // In two more only the second pixel of each four.
        d.set(at::QUAD_MASK, 0xffff_0000u64);
        rows(&d, 4, 6);
        skin(&mut d);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 7 });
        // None of them: nothing to draw.
        d.set(at::QUAD_MASK, 0u64);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 7 });
        assert_eq!(d.count(|c| &c.masked), 1);
        d.set(at::QUAD_MASK, u64::MAX);
        // The depth there is out of these bounds: nothing.
        d.set(at::DEPTH_STATE, 1u16);
        d.set(at::DEPTH_BOUNDS, [0.75f32, 1.0]);
        rows(&d, 0, 8);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 7 });
        d.set(at::DEPTH_STATE, 0u16);
        // The depth on the picture where it is tested against: in the two last columns. (This one and the next are written down.)
        let looks = crate::render::sheet::Programs::new(&d.gpu.device).unwrap();
        listing::begin(&d.gpu.device, &looks).unwrap();
        d.set(at::DEPTH, tested);
        d.set(at::PIPELINE, pipelines[3]);
        d.raise(engine::PIPELINE | engine::TARGETS);
        d.set(at::SCISSOR, [6i32, 0, 2, 8]);
        d.set(constants, [0u32, 0.75f32.to_bits()]);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 7 });
        // Farther than what is there: nothing.
        d.set(at::SCISSOR, [0i32, 0, 8, 8]);
        d.set(constants, [0u32, 0.25f32.to_bits()]);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 7 });
    }
    d.rec.tell();
    assert_eq!((d.count(|c| &c.draws), d.count(|c| &c.left_out)), (8, 1), "{}", d.r.line());
    let mut want = [[0u32; 8]; 8];
    for (y, row) in want.iter_mut().enumerate() {
        for (x, p) in row.iter_mut().enumerate() {
            *p = match (x, y) {
                // (0.6 of 255.)
                (6.., _) => 0xff99_9999,
                (_, 0..2) => BLUE,
                (_, 6..) => MAGENTA,
                (_, 4..6) if x & 1 == 1 && y & 1 == 0 => MAGENTA,
                (0..4, _) => GREEN,
                _ => RED,
            };
        }
    }

    // A dispatch reads the picture: the engine says so first, by a record among its barriers.
    let barrier = |d: &mut Desk, object: usize, from: u32, to: u32| {
        let record = d.m.take(64);
        put(record + 0x10, [from, to]);
        put(record + 0x18, object);
        put(record + 0x20, [u32::MAX, 0, 0, 0, 0, 0]);
        let b = engine::GRAPHICS_BLOCK;
        d.set(b + block::GROUPS, [1u32, 1]);
        d.set(b + block::GROUPS + 8, record);
        d.set(b + block::GROUP_COUNT, 1u32);
    };
    let picture = |d: &mut Desk, slot: u32| {
        d.set(at::PROGRAM, compute[0]);
        d.bind(0, 6, d.record(slot));
        d.raise(engine::table_bits(0));
        // SAFETY: as above.
        unsafe { d.rec.dispatch([1, 1, 1], None) };
        let all = d.results(64);
        <[[u32; 8]; 8]>::try_from(all.chunks(8).map(|r| r.try_into().unwrap()).collect::<Vec<_>>()).unwrap()
    };
    barrier(&mut d, colour, 2, 6);
    let got = picture(&mut d, 30);
    assert_eq!(got, want, "{got:08x?}");
    // The list's end is written down too: what became of the draws, and what is in the textures behind them.
    let listing = listing::end().unwrap();
    // SAFETY: as above.
    assert!(unsafe { d.rec.aside(&[], |list| listing.resolve(list, &d.gpu.device)) });
    assert_eq!(d.results(1).len(), 1);
    let line = d.r.textures.of(0xb000, &[2, 0, 0, 0, 64, 0, 1, 1 | 1 << 16, 10, 1, 0, 0, UNORDERED, 0]).expect("a texture of one dimension");
    let views: ID3D12DescriptorHeap = unsafe {
        let desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 1, ..Default::default() };
        d.gpu.device.CreateDescriptorHeap(&desc).unwrap()
    };
    let at = unsafe { views.GetCPUDescriptorHandleForHeapStart() };
    assert!(crate::render::sheet::look_at(&d.gpu.device, &line, at).is_none(), "no picture of it");
    let list = listing.text().unwrap();
    println!("{list}");
    let counts: Vec<&str> = list.lines().filter_map(|l| l.split(" COUNTS ").nth(1)).collect();
    assert_eq!(counts, ["vertices 3 groups 0 triangles 1 clipped 1 pixels 16", "vertices 3 groups 0 triangles 1 clipped 1 pixels 0"], "{list}");
    let left = |object: usize| {
        let name = format!(" LEFT tex{}: ", d.r.textures.get(object).unwrap().id);
        list.lines().find_map(|l| l.split(&name).nth(1)).unwrap_or_else(|| panic!("{name}: {list}"))
    };
    assert!(left(colour).starts_with("least [0.0, 0.0, 0.0] greatest [1.0, 1.0, 1.0] mean "), "{list}");
    // First stand the lists in the order they ran in, those of the frame alone: here it is one.
    let ran = list.lines().next().and_then(|l| l.strip_prefix("RAN ")).unwrap();
    assert!(list.lines().skip(1).all(|l| l.starts_with(&format!("{ran}.")) || l.starts_with(&format!("{ran} LEFT "))), "{list}");

    // Another list: the target is one again without a word of the engine's, and what a dispatch wrote is read by the next.
    unsafe {
        d.set(at::DEPTH, deep);
        d.set(at::PIPELINE, pipelines[0]);
        d.set(at::TOPOLOGY, engine::RECTANGLES);
        d.raise(engine::PIPELINE | engine::TARGETS);
        d.set(at::SCISSOR, [0i32, 0, 8, 1]);
        d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 0 });
        want[0] = [RED; 8];
        barrier(&mut d, colour, 2, 6);
        assert_eq!(picture(&mut d, 30), want);

        // Nothing was done with the other one so far: it takes no memory, and its views show nothing. A barrier for programs that read it
        // changes nothing of that; when some are to write it, it is there, and in the views that were written before.
        assert!(d.r.textures.get(other).is_none() && d.r.textures.get(colour).is_some());
        assert_eq!(picture(&mut d, 33), [[0; 8]; 8]);
        d.rec.first_use(other, [0xffff; 3], false);
        assert!(d.r.textures.get(other).is_none());
        println!("{}", d.r.views.line());
        d.rec.first_use(other, [0xffff; 3], true);
        assert!(d.r.textures.get(other).is_some_and(|t| t.bytes >= 4 * 64));
        println!("{}\n{}", d.r.views.line(), d.r.textures.line());
        d.set(at::PROGRAM, compute[1]);
        d.bind(1, 2, d.record(32));
        d.raise(engine::table_bits(0));
        d.rec.dispatch([1, 1, 1], None);
        barrier(&mut d, other, 3, 6);
        let got = picture(&mut d, 33);
        assert_eq!(got, std::array::from_fn(|y| std::array::from_fn(|x| 0xff00_0000 | (y as u32) << 8 | x as u32)));
    }
    d.rec.segment();
    d.r.frame();
    d.quiet();
}

/// The engine's objects of textures and buffers.
impl Desk {
    fn texture(&mut self, format: u8, flags: u32, mips: u8, rows: bool, address: u64) -> (usize, usize, [u32; 14]) {
        let shape = [3, 0, 0, 0, 8, 0, 8, 1 | u32::from(mips) << 16, u32::from(format), 1, 0, 0, flags, 0u32];
        let api = if rows { api::buffer(address, 65536) } else { api::plain(shape, address) };
        let o = self.m.take(0x90);
        put(o + 0xe, if rows { 0x100u16 } else { 0 });
        put(o + 0x10, 0x980 | if rows { 1u16 << 3 } else { 0 });
        put(o + 0x12, 1u16);
        put(o + 0x20, api);
        put(o + 0x38, [8u16, 8, 1]);
        put(o + 0x3e, [1u8, format]);
        put(o + 0x42, mips);
        (o, api, shape)
    }
    /// A view of such an object to draw into it, as the engine's device writes it.
    fn onto(&mut self, texture: usize, object: usize, depth: bool, words: Option<[u32; 6]>) -> usize {
        let (record, v) = (self.m.take(128), self.m.take(0x28));
        // SAFETY: the room there is for one.
        unsafe { super::super::targets::write(record as u64, depth, object, words.as_ref()) };
        put(v + 8, texture);
        put(v + 0x20, record);
        v
    }
    fn bytes_object(&mut self, address: u64, count: u32, stride: u16) -> usize {
        let api = api::buffer(address, 65536);
        let o = self.m.take(0x40);
        // (Its bytes begin 16 behind the resource's.)
        put(o + 0x10, 0x40u16);
        put(o + 0x14, 16u32);
        put(o + 8, count);
        put(o + 0xc, stride);
        put(o + 0x20, api);
        put(o + 0x38, address + 16);
        o
    }
    /// One end of a copy: its object (or bytes of the processor's), the two words behind it, its box and subresource.
    fn end(&mut self, kind: i32, object: usize, words: [u64; 2], area: [u32; 6], part: u32) -> usize {
        let e = self.m.take(0x40);
        put(e, kind);
        put(e + 8, object);
        put(e + 0x10, words);
        put(e + 0x20, area);
        put(e + 0x38, part);
        e
    }
    fn copy(&mut self, to: usize, from: usize) {
        // SAFETY: ends as the engine describes them; the context's thread.
        unsafe { self.rec.copy(to, from) };
    }
    fn memory(&mut self, address: u64, count: usize) -> Vec<u32> {
        self.rec.end();
        let (buffer, at) = self.r.space.place(address).expect("memory");
        self.gpu.read_buffer(buffer, at, 4 * count as u64).chunks(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect()
    }
}

/// Clears, copies of every kind and queries.
#[test]
fn clears_copies_and_queries_do_what_the_engine_asks() {
    let sources = [("vs_6_0", PLACES.to_owned()), ("ps_6_6", format!("{FINDS}{COLOURS}")), ("cs_6_0", READS_PICTURE.to_owned())];
    let code: Vec<_> = sources.iter().map_while(|(profile, source)| compiled(profile, source)).collect();
    let Ok([places, colours, picture]) = <[Vec<u8>; 3]>::try_from(code) else { return };
    let a = u32::from(TABLE_A);
    let programs = [
        (0x51, 1, 0, Data { words: vec![[0, u32::from(CONSTANTS), FROM_CONSTANTS, 1]], ..Data::of(VERTEX) }.written(), places),
        (0x52, 2, 0, Data { words: vec![[0, a, TABLE, 0]], roots: [vec![], vec![252, 253], vec![]], ..Data::of(PIXEL) }.written(), colours),
        (0x54, 3, 0, Data { srvs: vec![[0, a, 0, 2]], roots: [vec![], vec![], vec![ROOT_UAV]], ..Data::of(COMPUTE) }.written(), picture),
    ];
    // (Tested against the depth, which has a stencil here.)
    let mut tested = drawing(19, 0x52, false);
    tested.parts.iter_mut().filter(|p| p.0 == 16).for_each(|p| p.1 = words(&[20]));
    let objects = [tested, Object { programs: vec![(5, 0x54)], parts: vec![] }];
    let Some(mut d) = Desk::new("copies", &programs, &objects) else { return };
    const FAR: u64 = 0x7_0000_0000;
    d.r.space.hold(FAR, 6 << 20).expect("memory");

    let (colour, colour_api, colour_shape) = d.texture(28, TARGET, 1, false, 0);
    let (depth, depth_api, _) = d.texture(20, DEPTH, 1, false, 0);
    let (other, other_api, other_shape) = d.texture(28, 0, 2, false, 0x9_0000_0000);
    let (rows, ..) = d.texture(28, 0, 2, true, FAR + 65536);
    // The values the engine keeps for clears: the third of its tracker.
    let tracker = d.m.take(0x200);
    put(tracker + 0x80, 2u16);
    put(tracker + 0x84 + 0xc0, [0.2f32, 0.4, 0.6, 1.0]);
    let of_depth = d.m.take(0x200);
    put(of_depth + 0x84, 0.5f32);
    put(of_depth + 0x88, 7u8);
    let trackers = d.m.of([tracker, of_depth]);
    put(d.r.engine.trackers, trackers);
    put(depth + 0x12, 2u16);
    let (onto, deep) = (d.onto(colour, colour_api, false, None), d.onto(depth, depth_api, true, None));
    // (A view through which both planes are only tested.)
    let kept = d.onto(depth, depth_api, true, Some([20, 3, 3, 0, 0, 0]));
    d.set(at::TARGETS, [onto, 0]);
    d.set(at::TARGET_COUNT, 2u32);
    d.set(at::DEPTH, deep);
    // SAFETY: the context's thread, as all below.
    unsafe { d.rec.clear(3, true, true) };
    assert_eq!(d.count(|c| &c.clears), 1);
    // Through that one nothing is cleared: neither the depth nor the stencil the draws below are tested against.
    put(of_depth + 0x84, 1f32);
    put(of_depth + 0x88, 1u8);
    d.set(at::DEPTH, kept);
    d.raise(engine::TARGETS);
    // SAFETY: as above.
    unsafe { d.rec.clear(0, true, true) };
    assert_eq!((d.count(|c| &c.clears), d.count(|c| &c.kept)), (2, 1));
    d.set(at::DEPTH, deep);
    d.raise(engine::TARGETS);

    // Textures nothing was done with yet do not get memory to be cleared to noughts, together or one alone; with another value they do.
    // (Vodka Continued 5cb024cd.)
    {
        let (one, one_api, _) = d.texture(28, TARGET, 1, false, 0);
        let (two, two_api, _) = d.texture(20, DEPTH, 1, false, 0);
        put(two + 0x12, 2u16);
        let views = (d.onto(one, one_api, false, None), d.onto(two, two_api, true, None));
        put(tracker + 0x84 + 0xc0, [0f32; 4]);
        put(of_depth + 0x84, 0f32);
        put(of_depth + 0x88, 0u8);
        d.set(at::TARGETS, [views.0, 0]);
        d.set(at::DEPTH, views.1);
        d.raise(engine::TARGETS);
        // SAFETY: as above.
        unsafe { (d.rec.clear(1, true, true), d.rec.clear(1, false, false), d.rec.clear(0, true, true)) };
        assert_eq!((d.count(|c| &c.clears), d.count(|c| &c.noughts)), (2, 3));
        assert!(d.r.textures.get(one_api).is_none() && d.r.textures.get(two_api).is_none());
        put(of_depth + 0x88, 7u8);
        // SAFETY: as above.
        unsafe { d.rec.clear(1, true, true) };
        assert_eq!((d.count(|c| &c.clears), d.count(|c| &c.noughts)), (3, 3));
        assert!(d.r.textures.get(one_api).is_some() && d.r.textures.get(two_api).is_some());
        // What is there already is cleared to noughts as well.
        // SAFETY: as above.
        unsafe { d.rec.clear(1, false, false) };
        assert_eq!((d.count(|c| &c.clears), d.count(|c| &c.noughts)), (4, 3));
        // One that is made for something else has noughts in it.
        let (three, three_api, _) = d.texture(28, TARGET, 1, false, 0);
        let view = d.onto(three, three_api, false, None);
        d.set(at::TARGETS, [view, 0]);
        d.set(at::DEPTH, 0usize);
        d.raise(engine::TARGETS);
        // SAFETY: as above.
        unsafe { d.rec.clear(1, false, false) };
        assert!(d.r.textures.get(three_api).is_none());
        let (rows, ..) = d.texture(28, 0, 1, true, FAR + (3 << 20));
        d.write(FAR + (3 << 20), &[7; 128]);
        let (to, from) = (d.end(0, rows, [0; 2], [0; 6], 0), d.end(0, three, [0; 2], [0; 6], 0));
        d.copy(to, from);
        assert_eq!(d.memory(FAR + (3 << 20), 8), [0; 8]);
        put(tracker + 0x84 + 0xc0, [0.2f32, 0.4, 0.6, 1.0]);
        put(of_depth + 0x84, 1f32);
        put(of_depth + 0x88, 1u8);
        d.set(at::TARGETS, [onto, 0]);
        d.set(at::DEPTH, deep);
        d.raise(engine::TARGETS);
    }

    // The answers of the draws in front of and behind that depth, by a query object of the engine's: its answers' buffer, its heap, its
    // count and kind (how many pixels), its places with three of them in use.
    let q = d.m.take(0x70);
    let answers = api::buffer(FAR, 65536);
    let used = d.m.take(0x38);
    put(used + 0x30, 3u32);
    put(q + 8, 16u32);
    put(q + 0x40, used);
    put(q + 0x58, 0x77usize);
    put(q + 0x60, answers);
    let made = d.m.take(0x40);
    put(made + 0x1d, 0x80u8);
    put(made + 0x38, 1usize);
    let of_draws = d.layout(1, &[], &[], &[(1, 0)]);
    let layout = d.m.take(0x90);
    put(layout + 0x30, of_draws);
    put(layout + 0x50, [TABLE_A, 0xff, 0xff, 0xff]);
    put(layout + 0x56, [CONSTANTS, 2]);
    d.set(at::LAYOUT, layout);
    d.set(at::PIPELINE, made);
    d.set(at::TOPOLOGY, engine::RECTANGLES);
    d.set(at::VIEWPORT, [0f32, 0.0, 8.0, 8.0, 0.0, 1.0]);
    d.set(at::TARGET_COUNT, 1u32);
    d.write(HIGH, &[-1f32, 1.0, -1.0, -1.0, 1.0, 1.0].map(f32::to_bits));
    let corners = d.m.take(0x40);
    put(corners + 0x38, HIGH);
    put(corners + 8, 48u32);
    put(corners + 0xc, 1u16);
    d.set(at::VERTEX, [corners, corners]);
    d.set(at::VERTEX_COUNT, 2u32);
    d.set(at::VERTEX_PLACE, [8u64, 0]);
    d.arena_words(0x40, &[0]);
    d.constants(1, ARENA + 0x40, 16);
    // SAFETY: as above.
    unsafe {
        for (i, z, rows) in [(0, 0.6f32, 8), (1, 0.4, 8), (2, 0.7, 3)] {
            d.set(Pipe::Graphics.values().1, [0u32, z.to_bits()]);
            d.set(at::SCISSOR, [0i32, 0, 8, rows]);
            d.rec.begin_query(q, i);
            d.rec.draw(Work::Vertices { count: 3, instances: 1, first: 0 });
            d.rec.end_query(q, i);
            assert_eq!(get::<u32>(d.ctx + at::SEGMENT_ROOM), i + 100);
        }
        d.rec.resolve_queries(q);
    }
    assert_eq!(d.memory(FAR, 6), [24, 0, 0, 0, 64, 0], "{}", d.r.line());

    // Rows of the processor's into the target, all of it and a part.
    let first: Vec<u32> = (0..64).map(|i| 0xff00_0000 | i).collect();
    let from = d.end(1, first.as_ptr() as usize, [0, 32], [0; 6], 0);
    let to = d.end(0, colour, [0; 2], [0, 0, 0, 8, 8, 1], 0);
    d.copy(to, from);
    let patch = [0xff00_0001u32, 0xff00_0002, 0xff00_0003, 0xff00_0004];
    let (to, from) = (d.end(0, colour, [0; 2], [6, 2, 0, 8, 4, 1], 0), d.end(1, patch.as_ptr() as usize, [0, 8], [0; 6], 0));
    d.copy(to, from);
    let mut want = first.clone();
    (want[22], want[23], want[30], want[31]) = (patch[0], patch[1], patch[2], patch[3]);

    // One level of it into a texture of the files' kind (ours from then on), and a part of that beside.
    let (to, from) = (d.end(0, other, [0; 2], [0; 6], 0), d.end(0, colour, [0; 2], [0; 6], 0));
    d.copy(to, from);
    let (to, from) = (d.end(0, other, [0; 2], [1, 5, 0, 0, 0, 0], 0), d.end(0, colour, [0; 2], [4, 1, 0, 8, 3, 1], 0));
    d.copy(to, from);
    let mut there = want.clone();
    (0..2).for_each(|y| (0..4).for_each(|x| there[(5 + y) * 8 + 1 + x] = want[(1 + y) * 8 + 4 + x]));
    // Its second level from rows, then all of its levels into rows.
    let small: Vec<u32> = (0..16).map(|i| 0xff77_0000 | i).collect();
    let (to, from) = (d.end(0, other, [0; 2], [0, 0, 0, 4, 4, 1], 1), d.end(1, small.as_ptr() as usize, [0, 16], [0; 6], 0));
    d.copy(to, from);
    let (to, from) = (d.end(0, rows, [0; 2], [0; 6], u32::MAX), d.end(0, other, [0; 2], [0; 6], u32::MAX));
    d.copy(to, from);
    let said = d.memory(FAR + 65536, 2048);
    let read = |from: usize, side: usize| -> Vec<u32> { (0..side).flat_map(|y| said[from + 64 * y..from + 64 * y + side].to_vec()).collect() };
    assert_eq!(read(0, 8), there);
    assert_eq!(read(1024, 4), small);
    // From rows into the target; a program reads it there and in the other one.
    let (to, from) = (d.end(0, colour, [0; 2], [0; 6], 0), d.end(0, rows, [0; 2], [0; 6], 0));
    d.copy(to, from);
    d.r.views.own(40, colour_api, &colour_shape, None, false);
    d.r.views.own(41, other_api, &other_shape, None, false);
    let of_dispatches = d.layout(1, &[(6, 0)], &[], &[]);
    let p = d.m.take(0x130);
    put(p + 0xe8, of_dispatches);
    put(p + 0x108, [TABLE_A, 0xff, 0xff, 0xff]);
    put(p + 0x112, [ROOT_UAV, 1]);
    put(p + 0x120, 2usize);
    d.set(at::PROGRAM, p);
    d.set(Pipe::Compute.values().3, RESULTS);
    for slot in [40, 41] {
        d.bind(0, 6, d.record(slot));
        d.raise(engine::table_bits(0));
        // SAFETY: as above.
        unsafe { d.rec.dispatch([1, 1, 1], None) };
        assert_eq!(d.results(64), there, "slot {slot}");
    }
    // Between two textures alike, whole.
    let (twin, twin_api, twin_shape) = d.texture(28, TARGET, 1, false, 0);
    let (to, from) = (d.end(0, twin, [0; 2], [0; 6], u32::MAX), d.end(0, colour, [0; 2], [0; 6], u32::MAX));
    d.copy(to, from);
    d.r.views.own(42, twin_api, &twin_shape, None, false);
    d.bind(0, 6, d.record(42));
    d.raise(engine::table_bits(0));
    // SAFETY: as above.
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    assert_eq!(d.results(64), there);

    // Bytes: of the processor's, few and many; between buffers, as many as said and as many as both have; one item of the engine's.
    let many: Vec<u32> = (0..5u32 << 18).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
    let (one, two) = (d.bytes_object(FAR + (1 << 17), 1 << 20, 4), d.bytes_object(HIGH + 0x1000, 8, 4));
    let (to, from) = (d.end(0, one, [0; 2], [0; 6], 0), d.end(1, many.as_ptr() as usize, [many.len() as u64 * 4, 0], [0; 6], 0));
    d.copy(to, from);
    let (to, from) = (d.end(0, one, [4, 0], [0; 6], 0), d.end(1, patch.as_ptr() as usize, [16, 0], [0; 6], 0));
    d.copy(to, from);
    let mut there = many.clone();
    there[1..5].copy_from_slice(&patch);
    assert!(d.memory(FAR + (1 << 17) + 16, many.len()) == there, "many bytes");
    for (words, bytes, count) in [([8u64, 0u64], [16u64, u64::MAX], 6), ([0, 0], [400, 8], 2)] {
        let (to, from) = (d.end(0, two, words, [0; 6], 0), d.end(0, one, bytes, [0; 6], 0));
        d.copy(to, from);
        let (to, from) = (HIGH + 0x1010 + words[0], (bytes[0] / 4) as usize);
        assert_eq!(d.memory(to, count), there[from..from + count]);
    }
    let item = d.m.take(0x58);
    put(item + 0x24, 12u32);
    put(item + 0x30, one);
    put(item + 0x50, RESULTS + 0x100);
    // SAFETY: as above.
    unsafe { d.rec.copy_item(item) };
    assert_eq!(d.memory(RESULTS + 0x100, 3), there[..3]);
    (0..=8).for_each(|_| d.r.frame());
    assert_eq!(d.count(|c| &c.copies), 14, "{}", d.r.line());
    d.rec.segment();
    d.quiet();
}

/// Frames of a loading screen go by while another thread fills a list: what that may read stays until the card is through with it.
#[test]
fn what_is_given_back_waits_for_lists_that_are_older() {
    let Some(d) = Desk::new("older", &[], &[]) else { return };
    const FAR: u64 = 0x7_0000_0000;
    const BYTES: u64 = 1 << 16;
    let r = &d.r;
    r.space.hold(FAR, BYTES).expect("memory");
    let open = r.lists.open(false).expect("a list");
    r.space.let_go(FAR, BYTES);
    let before = r.ends.all();
    (0..40).for_each(|_| r.frame());
    assert!(r.space.backed(FAR, BYTES), "memory went while there was a list that may read it");
    assert_eq!(r.ends.all(), before + 40);
    r.lists.waste(open);
    (0..8).for_each(|_| r.frame());
    assert!(!r.space.backed(FAR, BYTES), "it never goes");
    d.quiet();
}

/// The engine copies into a texture that came with a file: what it does not copy into stays. One it only copies out of stays the file's.
#[test]
fn a_texture_of_the_files_keeps_what_is_not_copied_over() {
    use super::super::handles::Loaded;
    let Some(mut d) = Desk::new("taken", &[], &[]) else { return };
    let files = d.r.views.files.clone();
    let port = files.clone();
    const FAR: u64 = 0x7_0000_0000;
    d.r.space.hold(FAR, 1 << 20).expect("memory");
    // (Row by row, as the title's own memory has it: 64 texels of four bytes and what fills a row of 256.)
    let shape = [3, 0, 0, 0, 8, 0, 8, 1 | 1 << 16, 28, 1, 0, 1, 0, 0u32];
    let texels: Vec<u32> = (0..64 * 8).map(|i| if i % 64 < 8 { 0xff00_0000 | i } else { 0 }).collect();
    let handle = port.hand_out_loaded(&Loaded { desc: shape, memory: texels.as_ptr() as usize, size: 4 * texels.len() as u64, row_prefix_len: 64 });
    files.settle();
    // (The engine's object at that name does not say how it lies in memory.)
    let (object, api, _) = d.texture(28, 0, 1, false, handle);
    let mut desc = [0u32; 16];
    (desc[0], desc[1], desc[2], desc[5], desc[10], desc[11]) = (28, 4, 0x1688, 1, handle as u32, (handle >> 32) as u32);
    d.r.views.describe(60, &Says::Placed { unordered: false, resource: shape, desc });
    let before = d.r.views.shown(60).expect("the file's");

    let (rows, ..) = d.texture(28, 0, 1, true, FAR);
    let into_rows = |d: &mut Desk| {
        let (to, from) = (d.end(0, rows, [0; 2], [0; 6], 0), d.end(0, object, [0; 2], [0; 6], 0));
        d.copy(to, from);
        let said = d.memory(FAR, 512);
        (0..8).flat_map(|y| said[64 * y..64 * y + 8].to_vec()).collect::<Vec<u32>>()
    };
    let mut want: Vec<u32> = (0..8).flat_map(|y| texels[64 * y..64 * y + 8].to_vec()).collect();
    assert_eq!(into_rows(&mut d), want);
    assert!(d.r.textures.get(api).is_none() && d.r.views.shown(60) == Some(before));

    let patch = [1u32, 2, 3, 4];
    let (to, from) = (d.end(0, object, [0; 2], [2, 3, 0, 4, 5, 1], 0), d.end(1, patch.as_ptr() as usize, [0, 8], [0; 6], 0));
    d.copy(to, from);
    (want[26], want[27], want[34], want[35]) = (1, 2, 3, 4);
    assert_eq!(into_rows(&mut d), want);
    // (Views of the handle find it by that from now on.)
    assert_eq!((d.r.textures.get(api).is_some(), d.r.textures.copied_at(handle)), (true, Some(api)));
    d.rec.segment();
    d.quiet();
}

/// The card is full: a picture nobody wrote for long, over whose memory another was written since, lies in the PC's own memory from a frame's end on,
/// with what is in it, and every view shows it there. Once it is written again it is back on the card at that frame's end, and stays there for longer.
#[test]
fn a_picture_nobody_writes_lies_beside_a_full_card_until_it_is_written() {
    use super::super::stale::OLD;
    let Some(mut d) = Desk::new("beside", &[], &[]) else { return };
    let (picture, api, shape) = d.texture(28, TARGET | UNORDERED, 1, false, 0x9_0000_0000);
    let (_, depth, deep) = d.texture(20, DEPTH | UNORDERED, 1, false, 0x9_1000_0000);
    let onto = d.onto(picture, api, false, None);
    d.set(at::TARGETS, [onto, 0]);
    d.set(at::TARGET_COUNT, 1u32);
    let tracker = d.m.take(0x200);
    let trackers = d.m.of([tracker]);
    put(d.r.engine.trackers, trackers);
    let clear = |d: &mut Desk, colour: [f32; 4]| {
        put(tracker + 0x84, colour);
        // SAFETY: the context's thread, as below.
        unsafe { d.rec.clear(1, false, false) };
        d.rec.segment();
    };
    let ends = |d: &mut Desk, full: Option<u32>| {
        // SAFETY: as above.
        unsafe { d.rec.move_pictures(full) };
        d.rec.segment();
        d.r.textures.frame();
        d.r.views.frame();
    };
    // Where it lies, and its texels.
    let looks = |d: &Desk| {
        let t = d.r.textures.get(api).expect("the picture");
        let mut heap = D3D12_HEAP_PROPERTIES::default();
        // SAFETY: a plain question about a live texture.
        unsafe { t.resource.GetHeapProperties(Some(&mut heap), None) }.expect("its heap");
        let to = super::super::testgpu::committed(&d.gpu.device, D3D12_HEAP_TYPE_DEFAULT, 8 * 256, D3D12_RESOURCE_FLAG_NONE);
        d.gpu.copy_rows(&t.resource, &to, windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM, [8, 8], 256, false);
        let bytes = d.gpu.read_buffer(&to, 0, 8 * 256);
        let texels: Vec<u32> = (0..64).map(|i| u32::from_le_bytes(bytes[i / 8 * 256 + i % 8 * 4..][..4].try_into().unwrap())).collect();
        assert!(texels.iter().all(|&w| w == texels[0]), "{texels:x?}");
        assert_eq!((t.beside, d.r.views.shown(101), d.r.views.shown(102)), (heap.MemoryPoolPreference == D3D12_MEMORY_POOL_L0, Some(format!("tex{}", t.id)), Some(format!("tex{}", t.id))));
        (t.beside, texels[0])
    };
    clear(&mut d, [0.0, 1.0, 0.0, 1.0]);
    d.r.views.own(101, api, &shape, None, false);
    d.r.views.own(102, api, &shape, None, true);
    d.r.textures.of(depth, &deep).expect("a depth texture");
    let now = 40 * OLD;
    // Two others that the title puts into the same memory later.
    let others = [d.texture(28, TARGET, 1, false, 0x9_0000_0000), d.texture(28, TARGET, 1, false, 0x9_1000_0000)];
    let written = |d: &Desk, at: u32| others.iter().for_each(|(_, o, shape)| d.r.textures.of(*o, shape).expect("another").used.was(at));
    written(&d, 0);
    let ago = |d: &Desk, frames: u32| [api, depth].map(|o| d.r.textures.get(o).expect("there").used.was(now - frames));
    // With room on the card nothing goes, and nothing that was written lately.
    ago(&d, OLD);
    ends(&mut d, None);
    assert_eq!(looks(&d), (false, 0xff00_ff00));
    ago(&d, OLD - 1);
    ends(&mut d, Some(now));
    assert_eq!(looks(&d), (false, 0xff00_ff00));
    // Nor what may still be read: nothing was written over it.
    ago(&d, OLD);
    ends(&mut d, Some(now));
    assert_eq!(looks(&d), (false, 0xff00_ff00));
    // Both go, and what they were on the card is gone when the frames are.
    written(&d, now);
    let before = [api, depth].map(|o| Arc::downgrade(&d.r.textures.get(o).expect("there")));
    ends(&mut d, Some(now));
    assert_eq!(looks(&d), (true, 0xff00_ff00), "{}", d.r.textures.line());
    assert!(d.r.textures.get(depth).is_some_and(|t| t.beside && t.twins().is_none()));
    assert!(d.r.textures.line().contains(" lie beside it (2 went there, 0 came back"), "{}", d.r.textures.line());
    (0..8).for_each(|_| ends(&mut d, Some(now)));
    assert!(before.iter().all(|t| t.strong_count() == 0));
    assert!(looks(&d).0, "it stays there");
    // Written again: back at that frame's end, with what was written.
    clear(&mut d, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(looks(&d), (true, 0xff00_00ff));
    ends(&mut d, None);
    assert_eq!(looks(&d), (false, 0xff00_00ff));
    assert!(d.r.textures.get(depth).is_some_and(|t| t.beside));
    // It stays for twice as long now.
    ago(&d, OLD);
    ends(&mut d, Some(now));
    assert!(!looks(&d).0);
    ago(&d, 2 * OLD);
    ends(&mut d, Some(now));
    assert_eq!(looks(&d), (true, 0xff00_00ff));
    d.quiet();
}

/// What the card writes into a texture that the title lays out in plain rows is in the title's memory when the list has run, where its processor
/// reads it; so is a level of any texture for an item of the engine's.
#[test]
fn the_titles_processor_finds_what_the_card_wrote() {
    use windows::Win32::System::Memory::*;
    let Some(mut d) = Desk::new("in place", &[], &[]) else { return };
    // SAFETY: memory of our own, given back below.
    let own = unsafe { VirtualAlloc(None, 4 << 20, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as u64;
    assert_ne!(own, 0);
    // Eight rows of eight texels, so many bytes apart.
    let rows = |at: u64, pitch: u64| -> Vec<u32> {
        // SAFETY: inside that memory.
        (0..64).map(|i| unsafe { ((at + i / 8 * pitch + i % 8 * 4) as *const u32).read_volatile() }).collect()
    };
    let place = own + (1 << 20);
    let (plain, _, mut shape) = d.texture(28, TARGET, 1, false, place);
    shape[11] = 0x100;
    let api = api::plain(shape, place);
    put(plain + 0x20, api);
    let (other, ..) = d.texture(28, TARGET, 2, false, 0x9_0000_0000);
    let copied = |d: &Desk| d.r.textures.counts.rows.load(Relaxed);
    // The frame's end, on the context's thread.
    let frame = |d: &mut Desk| {
        // SAFETY: as above.
        unsafe { d.rec.rows_in_place() };
        d.rec.end();
    };
    // A buffer of the card's lay there and is gone, but its memory is not yet.
    assert_eq!(d.r.space.hold(place, 64), Ok(false), "nothing was shown there before");
    d.r.space.let_go(place, 64);
    // Cleared.
    let tracker = d.m.take(0x200);
    put(tracker + 0x84, [0f32, 1.0, 0.0, 1.0]);
    let trackers = d.m.of([tracker]);
    put(d.r.engine.trackers, trackers);
    let onto = d.onto(plain, api, false, None);
    d.set(at::TARGETS, [onto, 0]);
    d.set(at::TARGET_COUNT, 1u32);
    // SAFETY: the context's thread, as all below.
    unsafe { d.rec.clear(1, false, false) };
    d.rec.end();
    assert_eq!(copied(&d), 0, "it goes there at the frame's end");
    frame(&mut d);
    assert_eq!(copied(&d), 0, "the card has memory of its own there");
    // (Nobody writes the texture again: it goes there as soon as it can.)
    for _ in 0..8 {
        d.r.space.frame();
        frame(&mut d);
    }
    assert_eq!((rows(place, 256), copied(&d)), (vec![0xff00_ff00; 64], 1), "{}", d.r.line());
    // Copied into.
    let first: Vec<u32> = (0..64).map(|i| 0xff00_0000 | i).collect();
    let (to, from) = (d.end(0, plain, [0; 2], [0, 0, 0, 8, 8, 1], 0), d.end(1, first.as_ptr() as usize, [0, 32], [0; 6], 0));
    // (Twice in two lists: once is enough for both.)
    d.copy(to, from);
    d.rec.end();
    d.copy(to, from);
    frame(&mut d);
    assert_eq!((rows(place, 256), copied(&d)), (first.clone(), 2));
    // Only read: nothing is carried.
    let (to, from) = (d.end(0, other, [0; 2], [0; 6], 0), d.end(0, plain, [0; 2], [0; 6], 0));
    d.copy(to, from);
    frame(&mut d);
    assert_eq!(copied(&d), 2);
    // An item over a texture in tiles: its second level, four by four, in rows of 512 bytes. (What it had before stays the title's.)
    let small: Vec<u32> = (0..16).map(|i| 0xff77_0000 | i).collect();
    let (to, from) = (d.end(0, other, [0; 2], [0, 0, 0, 4, 4, 1], 1), d.end(1, small.as_ptr() as usize, [0, 16], [0; 6], 0));
    d.copy(to, from);
    let (item, block) = (d.m.take(0x60), own + (2 << 20) + 16);
    put(item + 0x18, block.next_multiple_of(512));
    put(item + 0x24, 2048u32);
    put(item + 0x30, other);
    put(item + 0x40, [1u32, 0]);
    put(item + 0x50, block);
    put(item + 0x58, 512u32);
    // SAFETY: as above.
    unsafe { d.rec.copy_item(item) };
    d.rec.end();
    let read = rows(block.next_multiple_of(512), 512);
    assert_eq!((0..4).flat_map(|y| read[8 * y..8 * y + 4].to_vec()).collect::<Vec<_>>(), small);
    assert_eq!(copied(&d), 3);
    // One nothing was drawn into so far leaves what is there.
    let (never, ..) = d.texture(28, TARGET, 1, false, 0x9_1000_0000);
    put(item + 0x30, never);
    put(item + 0x40, [0u32, 0]);
    // SAFETY: as above.
    unsafe { d.rec.copy_item(item) };
    d.rec.end();
    assert_eq!((rows(block.next_multiple_of(512), 512), copied(&d)), (read, 3));
    // A buffer of the card's in the same 64 KiB as those rows lies in the title's memory, for as long as the engine has the texture.
    let beside = place + (12 << 10);
    assert_eq!(d.r.space.hold(beside, 64), Ok(false));
    d.r.space.let_go(beside, 64);
    d.r.textures.let_go(api, place);
    assert_eq!(d.r.space.hold(beside, 64), Ok(true));
    d.rec.segment();
    d.quiet();
    drop(d);
    // SAFETY: our own allocation, which nothing uses any more.
    unsafe { VirtualFree(own as *mut _, 0, MEM_RELEASE) }.expect("freed");
}

#[path = "device_tests.rs"]
mod device;

#[path = "hooks_tests.rs"]
mod hooks;

#[path = "sheet_tests.rs"]
mod sheet;

#[path = "structures_tests.rs"]
mod structures;

#[path = "estimate_tests.rs"]
mod estimate;
#[path = "smooth_hook_tests.rs"]
mod smooth;

/// The rows of a texture that `DARNER_PC_RENDER_ROWS_ASKED` leaves are copied neither at the frame's end nor by a list that puts them in place
/// itself; they are again once the game asks for its processor's view; and what is said of an object goes when it is freed or made anew.
#[test]
fn rows_that_are_left_are_not_copied_until_the_game_asks() {
    use super::super::resources::Hears;
    use super::super::rows_asked::tests as asked;
    use windows::Win32::System::Memory::*;
    let Some(mut d) = Desk::new("rows asked", &[], &[]) else { return };
    // SAFETY: memory of our own, which stays.
    let place = unsafe { VirtualAlloc(None, 1 << 20, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as u64;
    assert_ne!(place, 0);
    let (_, _, mut shape) = d.texture(28, TARGET, 1, false, place);
    shape[11] = 0x100;
    let api = api::plain(shape, place);
    let t = d.r.textures.of(api, &shape).expect("a texture");
    assert!(t.in_place.is_some());
    // (Another in the same memory, written before.)
    let api_before = api::plain(shape, place);
    let before = d.r.textures.of(api_before, &shape).expect("a texture");
    asked::arm();
    asked::mark(api, place);
    asked::mark(api_before, place);
    let copied = |d: &Desk| d.r.textures.counts.rows.load(Relaxed);

    // The frame's end: nothing to do, so no list is begun.
    d.r.textures.wrote(vec![before, t.clone()]);
    // SAFETY: the context's thread, as all below.
    unsafe { d.rec.rows_in_place() };
    assert!(d.rec.open.is_none());
    assert_eq!(copied(&d), 0);
    // A list that puts them in place itself (an asynchronous one does at its end).
    // SAFETY: as above.
    assert!(unsafe { d.rec.begin() });
    let list = d.rec.list();
    d.rec.put_in_place(&list, &t);
    d.rec.end();
    assert_eq!(copied(&d), 0);
    // The game asks for the view of either: the one written last is put among those the next frame's end carries, before what was written since,
    // which may lie in the same memory, and not twice.
    assert!(d.r.textures.written().is_empty());
    let (_, _, mut later) = d.texture(28, TARGET, 1, false, place + (128 << 10));
    later[11] = 0x100;
    let since = d.r.textures.of(api::plain(later, place + (128 << 10)), &later).expect("a texture");
    d.r.textures.wrote(vec![since.clone()]);
    asked::asked_for(&d.r.textures, api_before, place);
    d.r.textures.wrote_before(t.clone());
    let order: Vec<_> = d.r.textures.written().iter().map(|t| t.id).collect();
    assert_eq!(order, [t.id, since.id]);
    d.r.textures.wrote(vec![t.clone()]);
    // SAFETY: as above.
    unsafe { d.rec.rows_in_place() };
    d.rec.end();
    assert_eq!(copied(&d), 1, "{}", d.r.line());

    // Freed, or another made at its place.
    let other = api::plain(shape, place + (64 << 10));
    asked::mark(other, place + (64 << 10));
    d.r.views.gone(other, place + (64 << 10), true);
    assert!(!asked::marked(other));
    asked::mark(other, place + (64 << 10));
    d.r.views.made(other, place + (64 << 10), true);
    assert!(!asked::marked(other));
}

// Mesh programs drawn as vertex programs. (The first test and its programs are SlopFactory's, GPL-3.0-or-later.)

/// A mesh program, the vertex program it was made from, and the one that writes its numbers: triangles in a grid of 16 by 4 for each of four
/// groups, as many of them as the mesh program's view says, at the depth its constants say.
const GRID: &str = "
    cbuffer W : register(b0) { uint4 w[8]; };
    Buffer<uint> counts : register(t0, space2);
    struct V { float4 at : SV_Position; float4 colour : TEXCOORD0; };
    V corner(uint group, uint n) {
        uint k = n / 3, c = n % 3;
        float2 p = float2(k % 16 + (c == 1 ? 1 : 0), k / 16 + group * 4 + (c == 2 ? 1 : 0));
        V v; v.at = float4(p / float2(8, 8) * float2(1, -1) + float2(-1, 1), asfloat(w[0].x), 1); v.colour = float4(k / 48.0, group / 4.0, asfloat(w[0].x), 1); return v; }";
const AS_MESH: &str = "
    [outputtopology(\"triangle\")] [numthreads(128, 1, 1)]
    void main(uint3 g : SV_GroupID, uint t : SV_GroupIndex, out vertices V v[128], out indices uint3 i[128]) {
        uint n = counts[g.x];
        SetMeshOutputCounts(128, n);
        v[t] = corner(g.x, t);
        if (t < n) i[t] = uint3(3 * t, 3 * t + 1, 3 * t + 2); }";
/// The same in quarters, of 11 triangles each.
const AS_QUARTERS: &str = "
    [outputtopology(\"triangle\")] [numthreads(33, 1, 1)]
    void main(uint3 g : SV_GroupID, uint t : SV_GroupIndex, out vertices V v[33], out indices uint3 i[11]) {
        uint n = clamp(int(counts[g.y]) - int(11 * g.x), 0, 11);
        SetMeshOutputCounts(33, n);
        v[t] = corner(g.y, 33 * g.x + t);
        if (t < n) i[t] = uint3(3 * t, 3 * t + 1, 3 * t + 2); }";
const AS_VERTEX: &str = "V main(uint id : SV_VertexID) { return corner(id >> 7, id & 127); }";
const NUMBERS_OF: &str = "
    ByteAddressBuffer slots : register(t0, space7);
    RWByteAddressBuffer to : register(u0, space7);
    cbuffer B : register(b1, space7) { uint slot; };
    [numthreads(128, 1, 1)] void main(uint3 g : SV_GroupID, uint t : SV_GroupIndex) {
        uint3 c = t < counts[g.x] ? g.x * 128 + uint3(3 * t, 3 * t + 1, 3 * t + 2) : 0;
        to.Store3(4 * (slots.Load(32 * slot + 8) + 384 * g.x + 3 * t), c); }";
const THREE: &str = "
    struct P { float4 a : SV_Target0; float4 b : SV_Target1; float4 c : SV_Target2; };
    P main(float4 at : SV_Position, float4 colour : TEXCOORD0) { P p; p.a = colour; p.b = colour.yxzw; p.c = colour.zyxw; return p; }";
/// The culling's part: it writes the arguments of the draws.
const ARGUMENTS_OF: &str = "
    RWByteAddressBuffer o : register(u4, space1);
    [numthreads(1, 1, 1)] void main() { o.Store3(256, uint3(4, 1, 1)); }";

impl Desk {
    /// The texels of a target.
    fn texels(&self, object: usize) -> Vec<u8> {
        let tex = self.r.textures.get(object).expect("a texture of ours");
        let (mut at, mut bytes) = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(), 0);
        // SAFETY: questions about a live texture; a copy of it (at home: no list is open) into a buffer of that size.
        unsafe {
            self.gpu.device.GetCopyableFootprints(&tex.resource.GetDesc(), 0, 1, 0, Some(&mut at), None, None, Some(&mut bytes));
            let to = crate::render::testgpu::committed(&self.gpu.device, D3D12_HEAP_TYPE_READBACK, bytes, D3D12_RESOURCE_FLAG_NONE);
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(tex.resource.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let into = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(to.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: at },
            };
            self.gpu.run(|l| l.CopyTextureRegion(&into, 0, 0, 0, &from, None));
            let [mut from, mut into] = [from, into];
            std::mem::ManuallyDrop::drop(&mut from.pResource);
            std::mem::ManuallyDrop::drop(&mut into.pResource);
            let mut p = std::ptr::null_mut();
            to.Map(0, None, Some(&mut p)).expect("mapped");
            std::slice::from_raw_parts(p.cast::<u8>(), bytes as usize).to_vec()
        }
    }
}

/// The same draws with a mesh program and with the vertex program and numbers of corners make the same pictures, also behind a dispatch of
/// the same list that writes their arguments: there the list is divided, once. Also draws whose count of groups the processor knows, and more
/// of them than one list in front takes. And so does the mesh program in quarters.
#[test]
fn a_vertex_program_draws_what_the_mesh_program_did() {
    let with = |main: &str| format!("{GRID}{main}");
    let sources = [("ms_6_5", with(AS_MESH)), ("vs_6_0", with(AS_VERTEX)), ("cs_6_6", with(NUMBERS_OF)), ("ps_6_0", THREE.into()), ("cs_6_0", ARGUMENTS_OF.into()), ("ms_6_5", with(AS_QUARTERS))];
    let code: Vec<_> = sources.iter().map_while(|(profile, source)| compiled(profile, source)).collect();
    let Ok([mesh, vertex, numbers, pixel, arguments, quarters]) = <[Vec<u8>; 6]>::try_from(code) else { return };
    let of = |stage| Data { words: vec![[0, u32::from(CONSTANTS), FROM_CONSTANTS, 0]], srvs: vec![[0, u32::from(TABLE_A), 0, 10]], ..Data::of(stage) }.written();
    let programs = [
        // (0x61 has no other form: it stays a mesh program.)
        (0x61, 4, 0, of(MESH), mesh.clone()),
        (0x62, 4, 0, of(MESH), mesh.clone()),
        (0x65, 4, 0, of(MESH), mesh),
        (0x65, 4, 4, vec![], quarters),
        // (The form of the pack's for both: the vertex program, and the one for numbers.)
        (0x62, 1, 4, vec![], vertex),
        (0x62, 3, 4, vec![], numbers),
        (0x63, 2, 0, Data::of(PIXEL).written(), pixel),
        (0x64, 3, 0, Data { roots: [vec![], vec![], vec![ROOT_UAV]], ..Data::of(COMPUTE) }.written(), arguments),
    ];
    let grid = |mesh: u64| Object {
        programs: vec![(7, mesh), (1, 0x63)],
        parts: vec![
            (10, words(&[3, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0])),
            (14, words(&[3])),
            (15, words(&[28, 28, 28, 0, 0, 0, 0, 0, 3])),
            (16, words(&[40])),
            (21, words(&[1, 1, 8, 0, 0xffff, 1, 1, 1, 8, 1, 1, 1, 8, 1, 0])),
        ],
    };
    let objects = [grid(0x61), grid(0x62), Object { programs: vec![(5, 0x64)], parts: vec![] }, grid(0x65)];
    let Some(mut d) = Desk::new("vertices", &programs, &objects) else { return };
    let pipelines: Vec<usize> = [1usize, 2, 4]
        .into_iter()
        .map(|object| {
            let p = d.m.take(0x40);
            put(p + 0x1d, 0x80u8);
            put(p + 0x38, object);
            p
        })
        .collect();
    let of_draws = d.layout(1, &[(4, 0)], &[], &[]);
    let layout = d.m.take(0x90);
    put(layout + 0x30, of_draws);
    put(layout + 0x50, [TABLE_A, 0xff, 0xff, 0xff]);
    put(layout + 0x56, [CONSTANTS, 1]);
    d.set(at::LAYOUT, layout);
    let no_tables = d.layout(1, &[], &[], &[]);
    let culling = d.m.take(0x130);
    put(culling + 0xe8, no_tables);
    put(culling + 0x108, [0xffu8, 0xff, 0xff, 0xff]);
    put(culling + 0x112, [ROOT_UAV, 1]);
    put(culling + 0x120, 3usize);
    d.set(at::PROGRAM, culling);
    d.set(Pipe::Compute.values().3, RESULTS);
    // Two views of counts of triangles, for two draws.
    let counts = |address| BufferView { unordered: false, form: Form::Typed { format: 42, texel: 4 }, address, count: 4, shift: 0, stride: 0 };
    assert!(d.r.views.buffer(7, &counts(HIGH + 0x3000)) && d.r.views.buffer(8, &counts(HIGH + 0x3100)));
    d.write(HIGH + 0x3000, &[42, 0, 17, 5]);
    d.write(HIGH + 0x3100, &[3, 33, 0, 42]);
    d.write(HIGH + 0x600, &[4, 1, 1]);
    let shape = |format, flags| [3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, format, 1, 0, 0, flags, 0u32];
    // Sets of three targets and depth.
    let sets: Vec<([usize; 3], usize, [usize; 3], usize)> = (0..5)
        .map(|_| {
            let colours = [28; 3].map(|f| api::plain(shape(f, TARGET), 0));
            let depth = api::plain(shape(40, DEPTH), 0);
            (colours, depth, colours.map(|c| d.onto(0, c, false, None)), d.onto(0, depth, true, None))
        })
        .collect();
    d.set(at::VIEWPORT, [0f32, 0.0, 64.0, 64.0, 0.0, 1.0]);
    d.set(at::SCISSOR, [0i32, 0, 64, 64]);
    let constants = Pipe::Graphics.values().1;
    // SAFETY: the context is as the engine leaves it before each draw, and this is its thread.
    let draws = |d: &mut Desk, set: usize, program: usize, work: Work| unsafe {
        d.set(at::TARGETS, sets[set].2);
        d.set(at::TARGET_COUNT, 3u32);
        d.set(at::DEPTH, sets[set].3);
        d.set(at::PIPELINE, pipelines[program]);
        d.raise(engine::PIPELINE | engine::TARGETS);
        // (The second lies half over the first's left half.)
        for (depth, view, rows) in [(0.25f32, 7, 64), (0.75, 8, 32)] {
            d.bind(0, 4, d.record(view));
            d.raise(engine::table_bits(0));
            d.set(constants, [depth.to_bits()]);
            d.set(at::SCISSOR, [0i32, 0, rows, 64]);
            d.rec.draw(work);
        }
    };
    let vertices = |d: &Desk| {
        let c = &d.r.corners.as_ref().expect("given").counts;
        [&c.drawn, &c.fronts, &c.divided].map(|v| v.load(Relaxed))
    };
    let pictures = |d: &Desk, set: usize| {
        let (colours, depth, ..) = sets[set];
        colours.iter().chain([&depth]).map(|&o| d.texels(o)).collect::<Vec<_>>()
    };

    let [shared, written] = [HIGH + 0x600, RESULTS + 0x100].map(|address| Work::Indirect { kind: 3, address });

    draws(&mut d, 0, 0, shared);
    draws(&mut d, 1, 1, shared);
    d.rec.end();
    assert_eq!(vertices(&d), [2, 1, 0], "{}", d.r.line());
    let want = pictures(&d, 0);
    assert!(want.iter().all(|p| p.iter().any(|&b| b != 0)), "nothing was drawn");
    assert!(want == pictures(&d, 1), "another picture");

    // The arguments are written by a dispatch in the draws' own list.
    // SAFETY: as above.
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    draws(&mut d, 2, 0, written);
    assert_eq!(vertices(&d), [2, 1, 0]);
    draws(&mut d, 3, 1, written);
    d.rec.end();
    assert_eq!(vertices(&d), [4, 2, 1], "{}", d.r.line());
    assert!(want == pictures(&d, 2) && want == pictures(&d, 3), "another picture behind a dispatch");

    // Nothing was written since: a list is not divided again. Behind another dispatch it is.
    // SAFETY: as above.
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    draws(&mut d, 3, 1, written);
    draws(&mut d, 3, 1, written);
    d.rec.end();
    assert_eq!(vertices(&d), [8, 3, 2], "{}", d.r.line());
    assert!(want == pictures(&d, 3));

    // A count the processor knows: the same picture from either program.
    draws(&mut d, 4, 0, Work::Groups { count: 4 });
    draws(&mut d, 2, 1, Work::Groups { count: 4 });
    d.rec.end();
    assert_eq!(vertices(&d), [10, 4, 2], "{}", d.r.line());
    assert!(want == pictures(&d, 4) && want == pictures(&d, 2), "another picture with a known count");
    // One draw more than a list in front takes: the list ends, and there are two.
    draws(&mut d, 1, 1, Work::Groups { count: 4 });
    // SAFETY: as above.
    (2..=corners::DRAWS).for_each(|_| unsafe { d.rec.draw(Work::Groups { count: 4 }) });
    d.rec.end();
    let [drawn, fronts, divided] = vertices(&d);
    assert_eq!([drawn, fronts, divided], [11 + corners::DRAWS as u64, 6, 3], "{}", d.r.line());
    assert!(want == pictures(&d, 1));

    // In quarters, with arguments that are there, arguments of the same list's dispatch, and a count the processor knows.
    draws(&mut d, 2, 2, shared);
    d.rec.end();
    assert_eq!(vertices(&d), [drawn + 2, fronts + 1, divided], "{}", d.r.line());
    // SAFETY: as above.
    unsafe { d.rec.dispatch([1, 1, 1], None) };
    draws(&mut d, 3, 2, written);
    d.rec.end();
    assert_eq!(vertices(&d), [drawn + 4, fronts + 2, divided + 1], "{}", d.r.line());
    draws(&mut d, 4, 2, Work::Groups { count: 4 });
    // (Beside a vertex program in one list.)
    draws(&mut d, 1, 1, shared);
    draws(&mut d, 1, 2, shared);
    d.rec.end();
    assert_eq!(vertices(&d), [drawn + 8, fronts + 3, divided + 1], "{}", d.r.line());
    assert!((1..5).all(|set| want == pictures(&d, set)), "another picture in quarters");
    d.rec.segment();
    d.r.frame();
    d.quiet();
}

/// What the converter makes of a console mesh program, a strip over the target's left half (`darner-shader`'s `shapes_tests` writes the three down): the
/// same pictures from the mesh program and from the vertex program with its corners, all of it and half its triangles at another place.
#[test]
fn a_converted_mesh_program_and_its_vertex_program_draw_the_same() {
    const FLAT: &str = "float4 main(float4 at : SV_Position) : SV_Target { return float4(at.xy / 64, 1, 1); }";
    let Some(pixel) = compiled("ps_6_0", FLAT) else { return };
    let of = || Data { words: vec![[0, u32::from(CONSTANTS), FROM_CONSTANTS, 0], [1, u32::from(CONSTANTS), FROM_CONSTANTS, 1]], ..Data::of(MESH) }.written();
    let mesh = include_bytes!("testdata/strip.mesh.dxil").to_vec();
    let programs = [
        (0x71, 4, 0, of(), mesh.clone()),
        (0x72, 4, 0, of(), mesh),
        (0x72, 1, 4, vec![], include_bytes!("testdata/strip.vertex.dxil").to_vec()),
        (0x72, 3, 4, vec![], include_bytes!("testdata/strip.corners.dxil").to_vec()),
        (0x73, 2, 0, Data::of(PIXEL).written(), pixel),
    ];
    let objects = [0x71, 0x72].map(|mesh| Object {
        programs: vec![(7, mesh), (1, 0x73)],
        parts: vec![
            (10, words(&[3, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0])),
            (14, words(&[3])),
            (15, words(&[28, 0, 0, 0, 0, 0, 0, 0, 1])),
        ],
    });
    let Some(mut d) = Desk::new("strips", &programs, &objects) else { return };
    let layout = d.m.take(0x90);
    let no_tables = d.layout(1, &[], &[], &[]);
    put(layout + 0x30, no_tables);
    put(layout + 0x50, [0xffu8, 0xff, 0xff, 0xff]);
    put(layout + 0x56, [CONSTANTS, 2]);
    d.set(at::LAYOUT, layout);
    d.set(at::VIEWPORT, [0f32, 0.0, 64.0, 64.0, 0.0, 1.0]);
    d.set(at::SCISSOR, [0i32, 0, 64, 64]);
    let constants = Pipe::Graphics.values().1;
    let mut picture = |object: usize, right: f32, triangles: u32| {
        let colour = api::plain([3, 0, 0, 0, 64, 0, 64, 1 | 1 << 16, 28, 1, 0, 0, TARGET, 0u32], 0);
        let onto = d.onto(0, colour, false, None);
        let p = d.m.take(0x40);
        put(p + 0x1d, 0x80u8);
        put(p + 0x38, object);
        d.set(at::TARGETS, onto);
        d.set(at::TARGET_COUNT, 1u32);
        d.set(at::PIPELINE, p);
        d.raise(engine::PIPELINE | engine::TARGETS);
        d.set(constants, [right.to_bits(), triangles]);
        // SAFETY: the context is as the engine leaves it before each draw, and this is its thread.
        unsafe { d.rec.draw(Work::Groups { count: 1 }) };
        d.rec.end();
        d.texels(colour)
    };
    let mut covered = Vec::new();
    for (right, triangles) in [(0.0, 62), (0.75, 31)] {
        let [mesh, vertex] = [1, 2].map(|object| picture(object, right, triangles));
        // (The third part of a texel is one wherever something was drawn.)
        covered.push(mesh.chunks(4).filter(|p| p[2] == 0xff).count());
        assert!(mesh == vertex, "another picture at {right} with {triangles}");
    }
    // Half the target's 64 x 64, but for the two half triangles at its ends; and about a half of that.
    assert!((1900..=2048).contains(&covered[0]) && (900..=1100).contains(&covered[1]), "{covered:?}");
    assert_eq!(d.r.corners.as_ref().expect("given").counts.drawn.load(Relaxed), 2, "{}", d.r.line());
    d.r.frame();
    d.quiet();
}
