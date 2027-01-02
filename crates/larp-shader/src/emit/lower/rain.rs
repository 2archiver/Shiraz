/*later{*/
//! Shiraz: falling rain that can be seen.
//!
//! The title draws each falling drop as a small quad, and two vertex programs place its corners ([`super::super::by_hash::RAIN`]). At the size this renderer draws
//! at (960x544 with XeSS Performance on a full HD screen) such a quad is thinner than a pixel: it lies between the points the card looks at, and nothing
//! of it is drawn. The corners move apart here until the drop is [`WIDE`] by [`LONG`] pixels, along its own way through the picture. A drop that is larger
//! already stays as it is, and so do splashes and every other spark the same programs draw.
//!
//! That the drops are there and too thin, where a drop's place, speed and kind stand, and the two sizes are LarpCity's finding (66822712, GPL-3.0-or-later);
//! the corner goes there once, in the program's own position, so the depth and what the pixels are given stay the title's.

use super::*;

/// Two words of the host's: half the width and half the height of the first viewport, in pixels (`f32`). Nought: drops stay as the title draws them.
pub const USER_RAIN: u32 = 0x111;

/// The least a drop measures, in pixels drawn.
const WIDE: f32 = 1.05;
const LONG: f32 = 3.25;

/// The title's tables of a drop's program: entries of table 1. The drops, each [`STRIDE`] bytes; the numbers of those alive; the camera.
const TABLE: u8 = 1;
const DROPS: u32 = 3;
const ALIVE: u32 = 4;
const CAMERA: u32 = 10;
const STRIDE: u32 = 68;
/// So many drops at most.
const MOST: u32 = 16_384;
/// Words of a drop: its place, its speed, and the one whose low byte says what it is.
const PLACE: u32 = 0;
const SPEED: u32 = 7;
const KIND: u32 = 15;
const FALLS: u32 = 5;

/// The sums of a corner, for the program and for the tests.
trait Sums {
    type N: Copy;
    fn of(&mut self, x: f32) -> Self::N;
    fn two(&mut self, op: Bin, a: Self::N, b: Self::N) -> Self::N;
    fn larger(&mut self, a: Self::N, b: Self::N) -> Self::N;
    fn size(&mut self, a: Self::N) -> Self::N;
    fn root(&mut self, a: Self::N) -> Self::N;
    /// `a` with the sign of `like`.
    fn signed(&mut self, a: Self::N, like: Self::N) -> Self::N;

    /// `a * b + c * d`
    fn pair(&mut self, [a, b, c, d]: [Self::N; 4]) -> Self::N {
        let (x, y) = (self.two(Bin::Mul, a, b), self.two(Bin::Mul, c, d));
        self.two(Bin::Add, x, y)
    }
}

/// Where a drop is for the camera (which looks down -z), how fast it goes there, and how the camera shows it.
struct Seen<N> {
    place: [N; 3],
    speed: [N; 3],
    lens: [N; 2],
    /// How far the picture is moved for the upscaler.
    moved: [N; 2],
    /// Half the viewport, in pixels.
    half: [N; 2],
}

/// The corner `[x, y]` at depth `w` where it belongs for the drop to be large enough.
fn apart<S: Sums>(s: &mut S, drop: &Seen<S::N>, corner: [S::N; 2], w: S::N) -> [S::N; 2] {
    let nought = s.of(0.0);
    let deep = s.two(Bin::Sub, nought, drop.place[2]);
    // In pixels: how far the corner is from the drop's middle, and which way the drop goes in the picture. (A drop beside the middle of the picture also
    // moves outwards as it comes nearer.)
    let (mut from, mut way) = ([nought; 2], [nought; 2]);
    for i in 0..2 {
        let middle = s.two(Bin::SDiv, drop.place[i], deep);
        let shown = s.two(Bin::Mul, middle, drop.lens[i]);
        let shown = s.two(Bin::Sub, shown, drop.moved[i]);
        let at = s.two(Bin::SDiv, corner[i], w);
        let off = s.two(Bin::Sub, at, shown);
        from[i] = s.two(Bin::Mul, off, drop.half[i]);
        let nearer = s.two(Bin::Mul, middle, drop.speed[2]);
        let speed = s.two(Bin::Add, drop.speed[i], nearer);
        let scale = s.two(Bin::Mul, drop.lens[i], drop.half[i]);
        way[i] = s.two(Bin::Mul, speed, scale);
    }
    let least = s.of(1e-12);
    let fast = s.pair([way[0], way[0], way[1], way[1]]);
    let fast = s.larger(fast, least);
    let fast = s.root(fast);
    let along = way.map(|x| s.two(Bin::SDiv, x, fast));
    let across = [s.two(Bin::Sub, nought, along[1]), along[0]];
    // How much further out along each of the two.
    let more = [(across, WIDE), (along, LONG)].map(|(axis, least)| {
        let out = s.pair([axis[0], from[0], axis[1], from[1]]);
        let (is, least) = (s.size(out), s.of(least / 2.0));
        let to = s.larger(is, least);
        let by = s.two(Bin::Sub, to, is);
        s.signed(by, out)
    });
    [0, 1].map(|i| {
        let pixels = s.pair([more[0], across[i], more[1], along[i]]);
        let shown = s.two(Bin::SDiv, pixels, drop.half[i]);
        let clip = s.two(Bin::Mul, shown, w);
        s.two(Bin::Add, corner[i], clip)
    })
}

impl Sums for Lower<'_> {
    type N = V;
    fn of(&mut self, x: f32) -> V {
        self.s.m.f32(x.to_bits())
    }
    fn two(&mut self, op: Bin, a: V, b: V) -> V {
        self.s.m.bin(self.cur, op, a, b)
    }
    fn larger(&mut self, a: V, b: V) -> V {
        self.binary(35, a, b)
    }
    fn size(&mut self, a: V) -> V {
        self.unary(6, a)
    }
    fn root(&mut self, a: V) -> V {
        self.unary(24, a)
    }
    fn signed(&mut self, a: V, like: V) -> V {
        let nought = self.of(0.0);
        let other = self.two(Bin::Sub, nought, a);
        let below = self.s.m.cmp(self.cur, pred::OLT, like, nought);
        self.s.m.select(self.cur, below, other, a)
    }
}

/// A view the program itself reads, and whether as typed numbers.
#[derive(Clone, Copy)]
struct Read<'a> {
    site: Site,
    source: &'a Source,
    typed: bool,
}

impl<'a> Lower<'a> {
    /// Where the program reads entry `entry` of its table in whole words: what the host binds for it is then there for the drop's numbers too.
    fn rain_read(&self, entry: u32) -> Option<Read<'a>> {
        let x = self.x;
        x.res.descriptors.iter().find_map(|d| {
            let kind = if entry == CAMERA { ResourceType::Cbv } else { ResourceType::Srv };
            if d.role != Role::Resource || self.table_place(&d.source) != Some((TABLE, entry * 8)) || self.used_kind(&d.source)?.kind != kind {
                return None;
            }
            let name = x.p.blocks[d.site.0].insts[d.site.1].name();
            let typed = entry == ALIVE && name == "buffer_load_format_x";
            let whole = entry == CAMERA || name.starts_with("buffer_load_dword") || name.starts_with("s_buffer_load_dword");
            (typed || whole).then_some(Read { site: d.site, source: &d.source, typed })
        })
    }

    /// `N` words at byte `at` of a buffer, in the current block.
    fn rain_words<const N: usize>(&mut self, read: Read<'a>, at: V) -> Result<[V; N], Why> {
        // (Bound with its own end, so that nothing is read past it.)
        self.note_slot(read.source);
        let h = self.handle(read.site, read.source, false, (11, 0))?;
        let at = match self.view_shift(read.source)? {
            Some(shift) => self.shifted(at, shift),
            None => at,
        };
        let (c, no) = (self.cur, self.s.m.undef(self.s.t.i32));
        let (mask, align) = (self.s.m.i8((1u8 << N) - 1), self.s.m.i32(4));
        let r = self.s.op(c, "rawBufferLoad.f32", Attr::ReadOnly, self.s.t.res_ret, 139, &[h, at, no, mask, align]);
        Ok(std::array::from_fn(|i| self.s.m.extract(c, r, i as u32)))
    }

    /// Words of row `row` of the camera's constants.
    fn rain_row(&mut self, camera: Read<'a>, row: u32) -> Result<[V; 3], Why> {
        let c = self.cur;
        self.note_constants(camera.source, Some((row + 1) * 16));
        if let Some(register) = self.promoted_cbv_reg(camera.source) {
            let h = self.s.root_cbv_handle(register);
            let at = self.s.m.i32(row);
            let at = self.unknown_row(c, at);
            let r = self.s.op(c, "cbufferLoadLegacy.i32", Attr::ReadOnly, self.s.t.cbuf_ret, 59, &[h, at]);
            return Ok([0, 1, 2].map(|i| {
                let x = self.s.m.extract(c, r, i);
                self.as_float(x)
            }));
        }
        let (h, at) = self.table_constants(camera.source)?.ok_or("a drop's camera that is not in its table")?;
        let r = self.constants_row(h, at, row);
        Ok([0, 1, 2].map(|i| self.s.m.extract(c, r, i)))
    }

    /// The position a drop's program gives a corner, where the drop is too thin: its `x` and `y`. `None`: this is not the program that was read, and
    /// all stays as it is.
    pub(super) fn rain_corner(&mut self, corner: [Option<Value>; 4]) -> Result<Option<[V; 2]>, Why> {
        let (Some(drops), Some(alive), Some(camera)) = (self.rain_read(DROPS), self.rain_read(ALIVE), self.rain_read(CAMERA)) else { return Ok(None) };
        let (Val::I32(instance), [Some(x), Some(y), _, Some(w)]) = (self.input(Input::InstanceId), corner) else { return Ok(None) };
        let [x, y, w] = [self.float_of(x)?, self.float_of(y)?, self.float_of(w)?];
        let half = [0, 1].map(|i| {
            let word = self.host_word(RootType::Other(USER_RAIN), 0, i);
            self.as_float(word)
        });

        let (most, nought) = (self.s.m.i32(MOST), self.of(0.0));
        let c = self.cur;
        let wanted = self.s.m.cmp(c, pred::OGT, half[0], nought);
        let before = self.s.m.cmp(c, pred::OGT, w, nought);
        let there = self.s.m.cmp(c, pred::IULT, instance, most);
        let any = self.s.m.bin(c, Bin::And, wanted, before);
        let any = self.s.m.bin(c, Bin::And, any, there);
        let drawn = self.begin_guarded(Some(any));
        let number = if alive.typed {
            let h = self.handle(alive.site, alive.source, false, (10, 0x409))?;
            let (c, no) = (self.cur, self.s.m.undef(self.s.t.i32));
            let r = self.s.op(c, "bufferLoad.f32", Attr::ReadOnly, self.s.t.res_ret, 68, &[h, instance, no]);
            self.s.m.extract(c, r, 0)
        } else {
            let four = self.s.m.i32(4);
            let at = self.s.m.bin(self.cur, Bin::Mul, instance, four);
            let [number] = self.rain_words(alive, at)?;
            number
        };
        let number = self.as_int(number);

        let there = self.s.m.cmp(self.cur, pred::IULT, number, most);
        let known = self.begin_guarded(Some(there));
        let stride = self.s.m.i32(STRIDE);
        let first = self.s.m.bin(self.cur, Bin::Mul, number, stride);
        let word = |l: &mut Self, k: u32| {
            let k = l.s.m.i32(4 * k);
            l.s.m.bin(l.cur, Bin::Add, first, k)
        };
        let at = [PLACE, SPEED, KIND].map(|k| word(self, k));
        let place: [V; 3] = self.rain_words(drops, at[0])?;
        let speed: [V; 3] = self.rain_words(drops, at[1])?;
        let [kind] = self.rain_words(drops, at[2])?;
        let (kind, low, falls) = (self.as_int(kind), self.s.m.i32(0xff), self.s.m.i32(FALLS));
        let c = self.cur;
        let kind = self.s.m.bin(c, Bin::And, kind, low);
        let rain = self.s.m.cmp(c, pred::EQ, kind, falls);
        let down = self.s.m.cmp(c, pred::OLT, speed[2], nought);

        let eye = self.rain_row(camera, 12)?;
        let axes = [self.rain_row(camera, 8)?, self.rain_row(camera, 9)?, self.rain_row(camera, 10)?];
        let lens = [self.rain_row(camera, 4)?[0], self.rain_row(camera, 5)?[1]];
        let [left, up, _] = self.rain_row(camera, 6)?;
        let from: [V; 3] = std::array::from_fn(|i| self.two(Bin::Add, place[i], eye[i]));
        let turned = |l: &mut Self, v: [V; 3]| {
            axes.map(|axis| {
                let two = l.pair([v[0], axis[0], v[1], axis[1]]);
                let third = l.two(Bin::Mul, v[2], axis[2]);
                l.two(Bin::Add, two, third)
            })
        };
        let seen = Seen { place: turned(self, from), speed: turned(self, speed), lens, moved: [left, up], half };
        let ahead = self.s.m.cmp(c, pred::OLT, seen.place[2], nought);
        let falling = self.s.m.bin(c, Bin::And, rain, down);
        let falling = self.s.m.bin(c, Bin::And, falling, ahead);
        let falls = self.begin_guarded(Some(falling));
        let mut out = apart(self, &seen, [x, y], w);
        for to in [falls, known, drawn] {
            let both = self.end_guarded(to, &[(out[0], x), (out[1], y)]);
            out = [both[0], both[1]];
        }
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain;

    impl Sums for Plain {
        type N = f32;
        fn of(&mut self, x: f32) -> f32 {
            x
        }
        fn two(&mut self, op: Bin, a: f32, b: f32) -> f32 {
            match op {
                Bin::Add => a + b,
                Bin::Sub => a - b,
                Bin::Mul => a * b,
                Bin::SDiv => a / b,
                _ => unreachable!(),
            }
        }
        fn larger(&mut self, a: f32, b: f32) -> f32 {
            a.max(b)
        }
        fn size(&mut self, a: f32) -> f32 {
            a.abs()
        }
        fn root(&mut self, a: f32) -> f32 {
            a.sqrt()
        }
        fn signed(&mut self, a: f32, like: f32) -> f32 {
            if like < 0.0 { -a } else { a }
        }
    }

    /// The width and length in pixels of a drop of 2 by 16 mm, `deep` metres away, and the same before.
    fn drawn([width, height]: [f32; 2], deep: f32, place: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let half = [width / 2.0, height / 2.0];
        let lens = [height / width, 1.0];
        let moved = [0.3 / width, -0.2 / height];
        // It falls slanted, 3 to the side for 4 down.
        let way = [0.6, -0.8];
        let seen = Seen { place: [place[0] * deep, place[1] * deep, -deep], speed: [way[0], way[1], 0.0], lens, moved, half };
        let corner = |across: f32, along: f32| {
            let at = [seen.place[0] + along * way[0] - across * way[1], seen.place[1] + along * way[1] + across * way[0]];
            [0, 1].map(|i| at[i] * lens[i] - moved[i] * deep)
        };
        let pixels = |c: [f32; 2]| [0, 1].map(|i| c[i] / deep * half[i]);
        let long = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let all = [(-0.001, -0.008), (0.001, -0.008), (-0.001, 0.008)].map(|(a, b)| corner(a, b));
        let was = all.map(pixels);
        let is = all.map(|c| pixels(apart(&mut Plain, &seen, c, deep)));
        ([long(was[0], was[1]), long(was[0], was[2])], [long(is[0], is[1]), long(is[0], is[2])])
    }

    #[test]
    fn a_drop_is_never_thinner_than_a_pixel_and_a_large_one_stays() {
        let (mut thin, mut large) = (0, 0);
        for size in [[960.0, 544.0], [1120.0, 624.0], [1920.0, 1080.0], [3840.0, 2160.0]] {
            for deep in [0.2, 1.0, 4.0, 25.0] {
                for place in [[0.0, 0.0], [0.7, -0.4]] {
                    let (was, is) = drawn(size, deep, place);
                    for (i, least) in [WIDE, LONG].into_iter().enumerate() {
                        assert!((is[i] - was[i].max(least)).abs() < 0.02, "{size:?} {deep} {place:?}: {was:?} {is:?}");
                        if was[i] < least { thin += 1 } else { large += 1 }
                    }
                }
            }
        }
        assert!(thin > 20 && large > 4, "{thin} {large}");
    }

    /// (What the title draws at 4 metres with XeSS Performance: a seventh of a pixel.)
    #[test]
    fn the_titles_own_drop_is_too_thin_to_be_seen() {
        let (was, _) = drawn([960.0, 544.0], 4.0, [0.0, 0.0]);
        assert!(was[0] < 0.15, "{was:?}");
    }
    /// A vertex program laid out as the title's two are, in what counts: it reads entries 3, 4 and 10 of its table (the last is another entry
    /// where `camera` is) and gives a position.
    fn made(hash: u64, camera: u32) -> (Vec<u8>, Vec<u32>) {
        use crate::emit::by_hash::{enter_lowering, lowering_of};
        use crate::native::RootParam;
        use crate::{io, ir, resource, structure};

        let table = |dword, kind| UsedResource { kind, root: RootType::Table, table_offset_dwords: dword, lower_bound: 0, stride: 0, dwords: 8, user_data: 4, slot: 1 };
        let root = |root, sgprs, user_data, slot| RootParam { root, table_offset_dwords: 0, sgprs, base_register: 0, user_data, slot };
        let mut words = vec![0xBE80_0000u32 | 5 << 16 | 0x03 << 8 | 0x80]; // s_mov_b32 s5, 0
        for (i, entry) in [DROPS, ALIVE, camera].into_iter().enumerate() {
            // s_load_dwordx4 s[12:15], s[4:5], the entry; s_buffer_load_dword s<16 + i>, s[12:15]; v_mov_b32 v<i>, s<16 + i>
            words.extend([0x3D << 26 | 0x02 << 18 | 12 << 6 | 2, 125 << 25 | 32 * entry]);
            words.extend([0x3D << 26 | 0x08 << 18 | (16 + i as u32) << 6 | 6, 125 << 25]);
            words.push(0x7E00_0000 | (i as u32) << 17 | 1 << 9 | (16 + i as u32));
        }
        words.push(0x7E00_0000 | 3 << 17 | 1 << 9 | 242); // v_mov_b32 v3, 1.0
        words.extend([0xF800_08CF, 0x0302_0100, 0xBF81_0000]); // exp pos0 v0, v1, v2, v3 done; s_endpgm
        let native = NativeProgram {
            stage: HwStage::Vs,
            wave64: false,
            vgprs: 8,
            layout: vec![root(RootType::Constants, 4, 0, 0), root(RootType::Table, 1, 4, 1)],
            used: vec![table(DROPS * 8, ResourceType::Srv), table(ALIVE * 8, ResourceType::Srv), table(camera * 8, ResourceType::Cbv)],
            io: StageIo::Vs { inputs: vec![], outputs: vec![] },
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, false, native.vgprs).expect("the program");
        let st = structure::structure(&p).expect("its branches");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("its views");
        let position = SigElement { name: "SV_Position".into(), index: 0, kind: 3, comp: 9, interp: 4, row: Some(0), col: 0, cols: 4, usage: 0, half: false };
        let _rules = enter_lowering(lowering_of(hash));
        let lowered = super::super::lower(&Parts {
            io: &io::raise(&p, &native).expect("its position"),
            native: &native,
            p: &p,
            st: &st,
            res: &res,
            inputs: vec![],
            outputs: vec![position],
            prims: vec![],
            mesh_stride: 0,
        });
        let lowered = lowered.expect("the drop's program");
        use crate::emit::validator::Validator;
        if let Ok(mut v) = Validator::load(Validator::default_path().as_deref()) {
            v.validate(&mut lowered.dxil.clone()).expect("a program Microsoft's validator takes");
        }
        let mut sides: Vec<u32> = lowered.user_data.iter().filter(|u| u.root == RootType::Other(USER_RAIN)).map(|u| u.dword).collect();
        sides.sort_unstable();
        (lowered.dxil, sides)
    }

    #[test]
    fn only_the_two_programs_of_drops_change_and_only_if_laid_out_as_they_were() {
        let [one, two] = crate::emit::by_hash::RAIN;
        let (changed, sides) = made(one, CAMERA);
        assert_eq!(sides, [0, 1]);
        assert!(made(two, CAMERA).0 == changed);
        let (other, none) = made(one ^ 1, CAMERA);
        assert!(none.is_empty() && other != changed && other.len() < changed.len());
        // Another layout: as if it were any program.
        let (strange, none) = made(one, CAMERA + 1);
        assert!(none.is_empty() && strange == made(one ^ 1, CAMERA + 1).0);
    }
}
/*}later*/