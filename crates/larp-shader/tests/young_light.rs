//! `young_light` (`shaders/replace/young_light.hlsli`): the bounced light of a pixel that has just come into
//! view, evened out with that of the pixels round it on the same surface. The header's own code runs here on
//! made-up pictures, on Windows' software card and on any other there is. After LarpCity's test of the same name (f72da684e, 56f63a372,
//! GPL-3.0-or-later). `cargo test -p larp-shader --features host --test young_light`.

#[cfg(all(windows, feature = "host"))]
#[path = "support/probe.rs"]
mod probe;

#[cfg(all(windows, feature = "host"))]
mod card {
    use super::probe;
    use std::sync::{Mutex, PoisonError};

    /// Windows' software device takes new shaders of one thread at a time.
    static TURN: Mutex<()> = Mutex::new(());

    const HEADER: &str = include_str!("../../../shaders/replace/young_light.hlsli");
    /// Pixels of a picture's side.
    const SIDE: usize = 32;
    /// Words the probe stores for a pixel: this frame's light in the first channel, and the light it is given in
    /// the first and the third, which is a quarter of the first.
    const WORDS: usize = 4;

    /// The pictures, by their number in the probe.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Scene {
        /// A wall, its light grain from 0 to 1.
        Wall,
        /// A road to the horizon with the same grain, under a very bright sky.
        Road,
        /// The left half of the wall, and to the right of it something bright far behind.
        Edge,
        /// Two kinds of surface in one plane, 0.25 and 8.
        Kinds,
        /// Two surfaces at one depth that face different ways, 0.25 and 8.
        Turned,
        /// The wall with lights among the grain that are infinite or no number.
        Broken,
        /// A wall of 0.25 with one pixel of 900.
        Spot,
        /// The wall, of leaves.
        Leaves,
        /// Repeating dark rows, columns and checks on a single surface.
        Rows,
        Columns,
        Checks,
    }

    /// What the probe says of one picture: this frame's light and the light given, row by row.
    struct Said {
        raw: Vec<f32>,
        given: Vec<f32>,
        third: Vec<f32>,
    }

    impl Said {
        /// Of the pixels `inside` names (x, y): this frame's lights and those given.
        fn of(&self, inside: impl Fn(usize, usize) -> bool) -> (Vec<f32>, Vec<f32>) {
            let picked = |all: &[f32]| {
                let at = all.iter().enumerate().filter(|(i, _)| inside(i % SIDE, i / SIDE));
                at.map(|(_, &light)| light).collect::<Vec<f32>>()
            };
            (picked(&self.raw), picked(&self.given))
        }

        fn untouched(&self) -> bool {
            self.raw.iter().zip(&self.given).all(|(a, b)| a.to_bits() == b.to_bits())
        }
    }

    /// The standard deviation.
    fn spread(lights: &[f32]) -> f32 {
        let mean = lights.iter().sum::<f32>() / lights.len() as f32;
        (lights.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / lights.len() as f32).sqrt()
    }

    /// The header with its textures replaced by the pictures above, as a compute shader for `cases` of (scene,
    /// frames of the pixels' light).
    fn source(cases: &[(Scene, u32)]) -> String {
        let mut header = HEADER.to_owned();
        for (texture, stand_in) in [
            ("Texture2D<float4> depths", "Depths depths"),
            ("Texture2D<float4> normals", "Normals normals"),
            ("Texture2D<float4> kinds", "Kinds kinds"),
            ("Texture2D<float4> lights", "Lights lights"),
        ] {
            assert_eq!(header.matches(texture).count(), 1, "{texture}");
            header = header.replace(texture, stand_in);
        }
        let table: Vec<String> = cases.iter().map(|&(scene, frames)| format!("uint2({}u, {frames}u)", scene as u32)).collect();
        // A camera at the origin that looks along z: the place of a pixel is its ray times its depth, and the
        // depth buffer holds 1 - 1 / depth. The road is a metre below it.
        format!(
            r#"
static uint SCENE;
bool inside(int2 at) {{ return all(at >= 0) && all(at < {SIDE}); }}
float2 ndc(int2 at) {{ return float2(-1.0f, 1.0f) + (float2(at) + 0.5f) * float2(2.0f, -2.0f) / {SIDE}.0f; }}
float grain(int2 at)
{{
    uint h = (uint(at.x) * 0x9e3779b1u) ^ (uint(at.y) * 0x85ebca6bu);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return float((h ^ (h >> 15u)) & 1023u) / 1023.0f;
}}
float stored_depth(int2 at)
{{
    if (!inside(at)) return 0.9f;
    float away = 10.0f;
    if (SCENE == 1u)
    {{
        const float below = -ndc(at).y;
        if (below <= 0.0f) return 0.0f;
        away = 1.0f / below;
    }}
    if (SCENE == 2u && at.x >= {SIDE} / 2) away = 30.0f;
    return 1.0f - 1.0f / away;
}}
// Two numbers of 12 bits in three bytes: towards z, and upwards.
float3 stored_normal(int2 at)
{{
    const bool up = SCENE == 1u || (SCENE == 4u && at.x >= {SIDE} / 2);
    return (up ? float3(0.25f, 248.25f, 255.0f) : float3(0.25f, 8.25f, 128.25f)) / 255.0f;
}}
uint flags(int2 at) {{ return SCENE == 7u ? 3u : (SCENE == 3u && at.x >= {SIDE} / 2) ? 1u : 0u; }}
float first_light(int2 at)
{{
    // (Outside the picture nothing may be read.)
    if (!inside(at)) return 500.0f;
    if (SCENE == 1u && ndc(at).y >= 0.0f) return 1000.0f;
    if (SCENE == 2u && at.x >= {SIDE} / 2) return 400.0f;
    if (SCENE == 3u || SCENE == 4u) return at.x >= {SIDE} / 2 ? 8.0f : 0.25f;
    if (SCENE == 5u && at.x % 7 == 3 && at.y % 5 == 2) return asfloat(0x7f800000u);
    if (SCENE == 5u && at.x % 11 == 5 && at.y % 3 == 1) return asfloat(0x7fc00000u);
    if (SCENE == 6u) return all(at == 12) ? 900.0f : 0.25f;
    if (SCENE == 8u) return at.y % 3 == 0 ? 0.125f : 0.5f;
    if (SCENE == 9u) return at.x % 3 == 0 ? 0.125f : 0.5f;
    if (SCENE == 10u) return ((at.x + at.y) & 1) == 0 ? 0.125f : 0.5f;
    return grain(at);
}}
float3 light(int2 at) {{ return first_light(at) * float3(1.0f, 0.5f, 0.25f); }}
struct Depths {{ uint unused; float4 Load(int3 at) {{ return stored_depth(at.xy).xxxx; }} }};
struct Normals {{ uint unused; float4 Load(int3 at) {{ return float4(stored_normal(at.xy), 0.0f); }} }};
struct Kinds {{ uint unused; float4 Load(int3 at) {{ return asfloat(uint4(0u, flags(at.xy), 0u, 0u)); }} }};
struct Lights {{ uint unused; float4 Load(int3 at) {{ return float4(light(at.xy), 0.0f); }} }};
{header}
RWByteAddressBuffer found : register(u0);
static const uint2 CASES[{count}] = {{ {table} }};
[RootSignature("UAV(u0)")]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{{
    SCENE = CASES[id.z].x;
    const int frames = int(CASES[id.z].y);
    const int2 at = int2(id.xy);
    YoungPoint spot;
    spot.pixel = at;
    spot.last = int2({SIDE} - 1, {SIDE} - 1);
    spot.kind = young_kind(flags(at));
    spot.normal = young_normal(stored_normal(at));
    spot.toDepth = float2(1.0f, 0.0f);
    spot.depth = spot.toDepth.x / ((spot.toDepth.y + 1.0f) - stored_depth(at));
    spot.ray = float3(ndc(at), 1.0f);
    spot.right = float3(2.0f / {SIDE}.0f, 0.0f, 0.0f);
    spot.down = float3(0.0f, -2.0f / {SIDE}.0f, 0.0f);
    spot.exposure = 1.0f;
    const float3 own = light(at);
    float3 given = own;
    // (The program itself leaves the sky out before.)
    if (stored_depth(at) != 0.0f && young(frames, spot.kind))
    {{
        given = young_light((Depths)0, (Normals)0, (Kinds)0, (Lights)0, spot, own, frames);
    }}
    found.Store3(((id.z * {SIDE}u + id.y) * {SIDE}u + id.x) * {bytes}u, asuint(float3(own.x, given.x, given.z)));
}}
"#,
            count = cases.len(),
            table = table.join(", "),
            bytes = WORDS * 4,
        )
    }

    /// `check` on what the header says of `cases`, on every adapter there is.
    fn on_every_card(cases: &[(Scene, u32)], check: impl Fn(&str, &[Said])) {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let scenes = format!("{cases:?}");
        let program = match probe::compile(&source(cases)) {
            Ok(program) => program,
            Err(why) => {
                eprintln!("SKIPPED {scenes}, the light was not computed: {why}");
                return;
            }
        };
        let groups = (SIDE / 8) as u32;
        let picture = SIDE * SIDE * WORDS;
        let runs = probe::run(&program, [groups, groups, cases.len() as u32], cases.len() * picture);
        if runs.is_empty() {
            eprintln!("SKIPPED {scenes}, the light was not computed: no adapter with shader model 6");
        }
        for (adapter, words) in runs {
            eprintln!("ran on {adapter}");
            let said: Vec<Said> = words
                .chunks_exact(picture)
                .map(|words| {
                    let channel = |n: usize| words.iter().skip(n).step_by(WORDS).map(|&w| f32::from_bits(w)).collect::<Vec<f32>>();
                    Said { raw: channel(0), given: channel(1), third: channel(2) }
                })
                .collect();
            check(&adapter, &said);
        }
    }

    /// Young light has less grain than its one sample; light of more than three frames has every bit it had.
    #[test]
    fn young_light_is_evened_out_and_settled_light_is_not_touched() {
        // The share of the sample's spread that may be left, frame by frame. By hand, for even weights: 1/3 of 9 samples, and in the last two frames 2/3
        // and 1/3 of the way there.
        let left: [f32; 3] = [0.45, 0.65, 0.87];
        for scene in [Scene::Wall, Scene::Road] {
            let frames = [1, 2, 3, 4, 5, 15];
            on_every_card(&frames.map(|n| (scene, n)), |adapter, said| {
                for (said, frames) in said.iter().zip(frames) {
                    let what = format!("{adapter}: {scene:?}, light of {frames} frames");
                    let Some(&left) = left.get(frames as usize - 1) else {
                        assert!(said.untouched(), "{what}: changed");
                        continue;
                    };
                    if scene == Scene::Wall {
                        let colour = said.given.iter().zip(&said.third);
                        assert!(colour.clone().all(|(first, third)| (first * 0.25 - third).abs() < 1e-3), "{what}: another colour");
                    }
                    // (The road's far end is a few pixels high.)
                    let (raw, given) = said.of(|x, y| (6..26).contains(&x) && (24..32).contains(&y));
                    let share = spread(&given) / spread(&raw);
                    eprintln!("{what}: {share:.2} of the grain is left");
                    assert!(share < left, "{what}: {share} of the grain is left");
                    let mean = |l: &[f32]| l.iter().sum::<f32>() / l.len() as f32;
                    assert!((mean(&given) - mean(&raw)).abs() < 0.1, "{what}: brighter or darker");
                    // Neither the sky nor what lies outside the picture is in it.
                    let (_, ground) = said.of(|_, y| y >= SIDE / 2);
                    assert!(ground.iter().all(|l| (0.0..=1.0).contains(l)), "{what}: light from elsewhere");
                }
            });
        }
    }

    #[test]
    fn repeating_grain_does_not_survive_every_place() {
        for scene in [Scene::Rows, Scene::Columns, Scene::Checks] {
            on_every_card(&[(scene, 1), (scene, 15)], |adapter, said| {
                let (raw, given) = said[0].of(|x, y| (6..26).contains(&x) && (6..26).contains(&y));
                assert!(spread(&raw) > 0.15);
                assert!(spread(&given) < 0.7 * spread(&raw), "{adapter}: {scene:?} survived: {} of {}", spread(&given), spread(&raw));
                assert!(said[1].untouched(), "{adapter}: settled {scene:?} changed");
            });
        }
    }

    #[test]
    fn two_surfaces_do_not_mix() {
        let cases = [Scene::Edge, Scene::Kinds, Scene::Turned].map(|scene| (scene, 1));
        on_every_card(&cases, |adapter, said| {
            for (said, (scene, _)) in said.iter().zip(cases) {
                let (_, left) = said.of(|x, _| x < SIDE / 2);
                let (raw, right) = said.of(|x, _| x >= SIDE / 2);
                let most = left.iter().copied().fold(0.0, f32::max);
                let bound = if scene == Scene::Edge { 1.0 } else { 0.2501 };
                assert!(most <= bound, "{adapter}: {scene:?}: {most} on the dark side");
                for (raw, light) in raw.iter().zip(right) {
                    assert!((light / raw - 1.0).abs() < 1e-3, "{adapter}: {scene:?}: {light} for {raw}");
                }
            }
        });
    }

    #[test]
    fn a_sample_that_is_no_number_or_stands_out_does_not_spread() {
        on_every_card(&[(Scene::Broken, 1), (Scene::Spot, 1)], |adapter, said| {
            assert!(said[0].raw.iter().any(|l| l.is_nan()) && said[0].raw.iter().any(|l| l.is_infinite()));
            assert!(said[0].given.iter().all(|l| (0.0..=1.0).contains(l)), "{adapter}: not a number, or out of range");
            assert!(said[1].raw.contains(&900.0));
            assert!(said[1].given.iter().all(|l| (l - 0.25).abs() < 1e-3), "{adapter}: a bright spot");
        });
    }

    #[test]
    fn leaves_keep_the_light_they_had() {
        on_every_card(&[(Scene::Leaves, 1), (Scene::Wall, 1)], |adapter, said| {
            assert!(said[0].untouched(), "{adapter}");
            assert!(!said[1].untouched(), "{adapter}: the same wall of another kind is evened out");
        });
    }
}
