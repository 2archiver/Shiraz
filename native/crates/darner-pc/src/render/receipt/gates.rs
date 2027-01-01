//! The receipt's gates, from what was counted ([`Seen`]): plain numbers in, lines out, so that it is all tested without a card.
use std::time::Duration;

/// Who makes the engine's picture as large as the screen (`super::super::upscaler::Who`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Up {
    #[default]
    Own,
    Dlss,
    Fsr,
    Xess,
}

impl Up {
    fn name(self) -> &'static str {
        match self {
            Up::Own => "the game's own",
            Up::Dlss => "DLSS",
            Up::Fsr => "AMD FSR",
            Up::Xess => "XeSS",
        }
    }
}

/// A console the run is held to: what its picture is, and who makes it that large from what.
#[derive(Debug, PartialEq)]
pub(super) struct Preset {
    pub(super) name: &'static str,
    pub(super) output: [u32; 2],
    pub(super) upscaler: Up,
    /// The size drawn for an upscaler of ours; none: the game's own decides.
    pub(super) render: Option<[u32; 2]>,
}

pub(super) const SERIES_S: Preset = Preset { name: "Series S", output: [1920, 1080], upscaler: Up::Fsr, render: Some([1280, 720]) };
pub(super) const SERIES_X: Preset = Preset { name: "Series X", output: [3840, 2160], upscaler: Up::Own, render: None };

/// The preset `DARNER_CONSOLE` declares, if it is one.
pub(super) fn preset_of(console: Option<&str>) -> Option<&'static Preset> {
    match console?.trim().to_ascii_lowercase().as_str() {
        "series-s" => Some(&SERIES_S),
        "series-x" => Some(&SERIES_X),
        _ => None,
    }
}

/// What a receipt is written from. Every count is from the start of the run.
#[derive(Default, Clone)]
pub(super) struct Seen {
    // G0
    pub(super) version: String,
    /// SHA-256 of the running program, of the library it begins in and of the shader pack (none: still being taken), and what the pack was made for.
    pub(super) program: Option<String>,
    pub(super) library: Option<String>,
    pub(super) pack: Option<String>,
    pub(super) pack_for: Option<String>,
    // G1
    pub(super) left_out: u64,
    pub(super) not_made: u64,
    pub(super) masked: u64,
    pub(super) light_left_out: u64,
    pub(super) late: u64,
    pub(super) refused: u64,
    pub(super) no_list: u64,
    pub(super) indirect_dropped: u64,
    pub(super) lists_lost: u64,
    pub(super) lists_stale: u64,
    /// Whether a draw waits for its pipeline as long as the driver takes.
    pub(super) wait_without_limit: bool,
    /// Programs of the title that run as rewrites of ours.
    pub(super) rewrites: u64,
    // G2
    /// Whether there is a card yet, whether it traces rays out of ordinary programs (DXR 1.1), its tier (11 is 1.1) and whether rays are on.
    pub(super) card_known: bool,
    pub(super) traces: bool,
    pub(super) tier: Option<i32>,
    pub(super) rays_on: bool,
    pub(super) ray_passes_left_out: u64,
    pub(super) misses_without_rays: u64,
    pub(super) structures_without_memory: u64,
    pub(super) traced_before_built: u64,
    // G3
    pub(super) waits_not_made: u64,
    pub(super) engine_waits_timed_out: u64,
    // G4
    /// 0: none.
    pub(super) loop_limit: u64,
    pub(super) over_limit: u64,
    /// Shiraz: loops of vertex, mesh and compute programs the limit stopped at least once ([`super::super::loops`]).
    pub(super) loops_stopped: u64,
    // G5
    pub(super) frames: u64,
    pub(super) shown: u64,
    pub(super) given_real: u64,
    pub(super) given_generated: u64,
    pub(super) presents_taken: u64,
    pub(super) presents_hidden: u64,
    pub(super) presents_failed: u64,
    pub(super) not_shown: u64,
    pub(super) generated_left_out: u64,
    pub(super) frames_dropped: u64,
    pub(super) generation_asked: u32,
    // G6
    pub(super) console: Option<String>,
    /// The engine's picture shown last ([0, 0] before the first).
    pub(super) output: [u32; 2],
    /// Who makes it as large as the screen (none: the engine has not asked yet).
    pub(super) upscaler: Option<Up>,
    /// The last upscale of ours: from which size to which.
    pub(super) upscale: Option<[u32; 4]>,
    pub(super) upscales_failed: u64,
    /// How much of the output's width the game's own upscaler draws from (`crate::scale`).
    pub(super) own_part: f32,
    pub(super) mip_bias: f32,
    pub(super) coarser_levels: u32,
    pub(super) sharper_textures: bool,
    pub(super) anisotropy: u32,
    pub(super) sharpening: f32,
    pub(super) hdr: bool,
    // Cold or warm
    pub(super) pipelines_loaded: u64,
    pub(super) pipelines_made: u64,
}

/// A gate's state, in the rubric's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Every counter of it is 0 so far.
    Pass,
    Fail,
    /// Something this run cannot show, or has not shown yet.
    Hold,
    /// The card has no DXR tier 1.1 (G2 only). Not a pass.
    NotThisCard,
}

impl Verdict {
    fn text(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Hold => "HOLD",
            Verdict::NotThisCard => "N/A-CARD",
        }
    }

    /// PASS where every one of `counters` is 0, else FAIL.
    fn of(counters: &[(&str, u64)]) -> Verdict {
        if counters.iter().all(|&(_, n)| n == 0) { Verdict::Pass } else { Verdict::Fail }
    }

    /// HOLD where every one is 0, else FAIL: for a gate whose counters may not be all there is.
    fn at_best_held(counters: &[(&str, u64)]) -> Verdict {
        match Verdict::of(counters) {
            Verdict::Pass => Verdict::Hold,
            v => v,
        }
    }
}

pub(super) struct Gate {
    pub(super) name: &'static str,
    title: &'static str,
    pub(super) verdict: Verdict,
    /// The violation counters: any above 0 fails the gate.
    counters: Vec<(&'static str, u64)>,
    /// What passed a true limit of Direct3D: any above 0 holds the gate where nothing fails it.
    limits: Vec<(&'static str, u64)>,
    note: String,
}

impl Gate {
    pub(super) fn line(&self) -> String {
        let counters: Vec<String> = self.counters.iter().chain(&self.limits).map(|(k, v)| format!("{k}={v}")).collect();
        let note = if self.note.is_empty() { String::new() } else { format!(" ({})", self.note) };
        let counters = if counters.is_empty() { String::new() } else { format!(" | {}", counters.join(" ")) };
        format!("{} {}: {}{counters}{note}", self.name, self.title, self.verdict.text())
    }
}

fn hash(of: &Option<String>) -> &str {
    of.as_deref().unwrap_or("being taken")
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Why a run of this renderer is in the rubric's track for builds with a renderer of their own or rewritten shaders.
fn track(s: &Seen) -> String {
    format!(
        "native-enhanced (a renderer of its own in the engine's place; {} of the game's programs run as the rewrites render.pack is made with, \
         native/darner/shaders/replace, in place of their translation and all the time, never while something compiles)",
        s.rewrites
    )
}

pub(super) fn gates(s: &Seen) -> [Gate; 7] {
    let g0 = Gate {
        name: "G0",
        title: "Provenance (check 1)",
        // A program's log cannot prove which program wrote it.
        verdict: Verdict::Hold,
        counters: Vec::new(),
        limits: Vec::new(),
        note: format!(
            "Shiraz {}, native renderer; shiraz_native.dll SHA-256 {}: compare it with the release's SHA256SUMS.txt; shiraz-game.exe SHA-256 {} and \
             render.pack SHA-256 {} (made for {}) are made on this PC from the game's own files, so compare them with other runs of the same release, game \
             build and kind of card; source of the tag, GPL-3.0 licence and lineage: github.com/2archiver/Shiraz, LICENSE, UPSTREAMS.md, docs/CREDITS.md, \
             native/IMPORTED.md",
            s.version,
            hash(&s.library),
            hash(&s.program),
            hash(&s.pack),
            s.pack_for.as_deref().unwrap_or("not known"),
        ),
    };
    let counted = |name, title, counters: Vec<(&'static str, u64)>, note| Gate { name, title, verdict: Verdict::of(&counters), counters, limits: Vec::new(), note };
    let g1 = counted(
        "G1",
        "Whole world (check 2)",
        vec![
            ("draws_and_dispatches_left_out", s.left_out),
            ("work_without_a_list", s.no_list),
            ("indirect_dropped", s.indirect_dropped),
            ("lists_not_run", s.lists_lost),
            ("pipeline_wait_limited", u64::from(!s.wait_without_limit)),
        ],
        format!(
            "of those left out: {} with no pipeline of the engine's yet, {} by a quad mask that leaves no pixel, {} in light passes the player left out, \
             {} whose pipeline was not there in time, {} whose pipeline the driver refused; lists the engine began anew and dropped itself: {}; \
             every wait for a pipeline is without a limit in Benchmark mode, and jobs the card finds empty run all the same",
            s.not_made,
            s.masked,
            s.light_left_out,
            s.late,
            s.refused,
            s.lists_stale,
        ),
    );
    let tier = s.tier.map_or("not known".to_owned(), |t| format!("{}.{}", t / 10, t % 10));
    let g2 = if s.card_known && !s.traces {
        Gate {
            name: "G2",
            title: "Ray tracing (check 2)",
            verdict: Verdict::NotThisCard,
            counters: Vec::new(),
            limits: Vec::new(),
            note: format!(
                "this card's ray-tracing tier is {tier}, below DXR 1.1: the game runs with ray tracing off. This is not a pass; the gate needs a run on a \
                 DXR 1.1 card"
            ),
        }
    } else {
        let counters = vec![
            ("rays_off", u64::from(s.card_known && !s.rays_on)),
            ("ray_passes_left_out", s.ray_passes_left_out),
            ("misses_without_rays", s.misses_without_rays),
            ("structures_without_memory", s.structures_without_memory),
            ("traced_before_built", s.traced_before_built),
        ];
        let verdict = match Verdict::of(&counters) {
            Verdict::Pass if !s.card_known => Verdict::Hold,
            v => v,
        };
        Gate {
            name: "G2",
            title: "Ray tracing (check 2)",
            verdict,
            counters,
            limits: Vec::new(),
            note: format!(
                "card ray-tracing tier {tier}; rays run on the card, never in software; not counted: how the card's own builder builds a structure \
                 against the console's, and frames with as many new structures as the engine itself allows"
            ),
        }
    };
    let g3 = {
        let counters = vec![("waits_not_made", s.waits_not_made)];
        Gate {
            name: "G3",
            title: "Present sync (check 4)",
            verdict: Verdict::at_best_held(&counters),
            counters,
            limits: Vec::new(),
            note: format!(
                "the queues' waits for each other's words, the engine's fence waits and the present's wait for the card are made without a limit; \
                 counted are waits no queue was given because no fence could be made for the word; the engine's own waits for its frame events end \
                 at the time it gives them, as on the console ({} did); this is from a reading of the code, not a proof, so the gate is HOLD at best",
                s.engine_waits_timed_out
            ),
        }
    };
    let g4 = {
        let counters = vec![("loop_limit", s.loop_limit), ("loops_stopped", s.loops_stopped)];
        Gate {
            name: "G4",
            title: "Loops & mesh (check 3)",
            verdict: Verdict::at_best_held(&counters),
            counters,
            limits: vec![("groups_over_api_limit", s.over_limit)],
            note: "render.pack's translated loops are left after 128 passes in a pixel program, 256 in a vertex or mesh one and loop_limit in a compute one \
                   unless they count to a constant (darner-shader, made into the pack); \
                   loops_stopped is how many loops of vertex, mesh and compute programs the limit has stopped at least once, each named once in the \
                   log's loop report lines (pixel programs don't report, since a view written could cost them the early depth test); \
                   the game's shapes are drawn with its mesh programs; direct dispatches and mesh draws are passed as given, none is cut or split, and the count is of those above Direct3D's 65,535 groups \
                   in a dimension; the groups of indirect ones lie in the card's memory and are not looked at"
                .to_owned(),
        }
    };
    let g5 = counted(
        "G5",
        "Honest frames (check 4)",
        vec![
            ("frame_generation_asked", u64::from(s.generation_asked)),
            ("generated", s.given_generated),
            ("generated_left_out", s.generated_left_out),
            ("title_frames_dropped", s.frames_dropped),
            ("title_frames_not_shown", s.not_shown),
            ("presents_failed", s.presents_failed),
        ],
        format!(
            "raw frames: the game ended {}, the window showed {} of them, Windows took {} presents, {} of them with the window hidden; pictures given \
             to the window: {} of the game's, {} generated; what NVIDIA's Streamline or Intel's XeSS drop themselves is not counted; a PresentMon \
             capture of shiraz-game.exe has to agree",
            s.frames, s.shown, s.presents_taken, s.presents_hidden, s.given_real, s.given_generated
        ),
    );
    [g0, g1, g2, g3, g4, g5, preset_gate(s)]
}

/// G6: the run against the preset `DARNER_CONSOLE` declares.
fn preset_gate(s: &Seen) -> Gate {
    let title = "Fair defaults (check 5)";
    let console = s.console.as_deref().unwrap_or("not set");
    let Some(p) = preset_of(s.console.as_deref()) else {
        return Gate {
            name: "G6",
            title,
            verdict: Verdict::Fail,
            counters: vec![("no_declared_preset", 1)],
            limits: Vec::new(),
            note: format!("DARNER_CONSOLE is {console}, which is no preset"),
        };
    };
    let shown = s.output != [0, 0];
    let counters = vec![
        ("picture_of_another_size", u64::from(shown && s.output != p.output)),
        ("wrong_upscaler", u64::from(s.upscaler.is_some_and(|u| u != p.upscaler))),
        (
            "wrong_render_size",
            u64::from(s.upscale.is_some_and(|[rw, rh, ow, oh]| [ow, oh] != p.output || p.render.is_some_and(|render| render != [rw, rh]))),
        ),
        ("upscales_failed", s.upscales_failed),
        ("texture_lod_bias", u64::from(s.mip_bias != 0.0)),
        ("textures_coarser", u64::from(s.coarser_levels)),
        ("sharper_textures", u64::from(s.sharper_textures)),
        ("anisotropy_forced", u64::from(s.anisotropy >= 2)),
        ("sharpening", u64::from(s.sharpening > 0.0)),
        ("hdr", u64::from(s.hdr)),
    ];
    // Nothing shown, or nothing upscaled where the preset has it, shows nothing yet.
    let seen = shown && s.upscaler.is_some() && (p.render.is_none() || s.upscale.is_some());
    let verdict = match Verdict::of(&counters) {
        Verdict::Pass if !seen => Verdict::Hold,
        v => v,
    };
    let render = match s.upscale {
        Some([rw, rh, ow, oh]) => format!("upscaled from {rw}x{rh} to {ow}x{oh}"),
        None if p.render.is_none() => format!("the game's own upscaler from {:.3} of the width (not checked against the console's)", s.own_part),
        None => "nothing upscaled yet".to_owned(),
    };
    let [ow, oh] = p.output;
    let from = p.render.map_or(String::new(), |[w, h]| format!(" from {w}x{h}"));
    Gate {
        name: "G6",
        title,
        verdict,
        counters,
        limits: Vec::new(),
        note: format!(
            "entry point scored: shiraz-game.exe in Benchmark mode (SHIRAZ_BENCHMARK=1, the launcher's Benchmark mode with the Native renderer), not \
             normal play; declared preset {} (DARNER_CONSOLE={console}): {ow}x{oh} by {}{from}; seen: picture {}x{}, {render}, upscaler {}; texture LOD bias {:+}, \
             {} levels coarser, sharper textures {}, anisotropic filtering {}, sharpening {}, HDR {}; the game's own display options are not locked. \
             Benchmark mode is itself a switch, off by default: normal play does not run this preset and is non-parity",
            p.name,
            p.upscaler.name(),
            s.output[0],
            s.output[1],
            s.upscaler.map_or("not asked for yet", Up::name),
            s.mip_bias,
            s.coarser_levels,
            on_off(s.sharper_textures),
            if s.anisotropy >= 2 { format!("at least {}x", s.anisotropy) } else { "as the game asks".to_owned() },
            if s.sharpening > 0.0 { format!("{}", s.sharpening) } else { "off".to_owned() },
            on_off(s.hdr),
        ),
    }
}

/// The rubric's score for `gates`, as far as one log can say it: never a full pass.
pub(super) fn result(gates: &[Gate]) -> String {
    let with = |v: Verdict| -> Vec<&str> { gates.iter().filter(|g| g.verdict == v).map(|g| g.name).collect() };
    let (failed, held) = (with(Verdict::Fail), with(Verdict::Hold));
    let card = if with(Verdict::NotThisCard).is_empty() { String::new() } else { "; G2 is N/A-CARD, so this card cannot give a full pass".to_owned() };
    if !failed.is_empty() {
        return format!("REJECT ({}){card}", failed.join(", "));
    }
    let left = "a full pass is the reviewers' to give, on Series S and Series X runs, each cold and warm, on a DXR 1.1 card, with PresentMon captures";
    match held.as_slice() {
        [] => format!("no violation counted so far{card}; {left}"),
        ["G0"] => format!("HOLD (G0 only: the hashes are for the reviewers to compare); no violation counted so far{card}; {left}"),
        held => format!("HOLD ({}); no violation counted so far{card}", held.join(", ")),
    }
}

/// The receipt's text.
pub(super) fn text(s: &Seen, elapsed: Duration) -> String {
    let gates = gates(s);
    let lines: Vec<String> = gates.iter().map(|g| format!("  {}", g.line())).collect();
    format!(
        "Shiraz benchmark receipt (native renderer, rubric v4) after {} frames, {:.0} s; every counter counts from the start of the run:\n  track: {}\n{}\n  \
         pipelines: {} from the disk, {} made this run (none from the disk is a cold run)\n  result: {}",
        s.frames,
        elapsed.as_secs_f64(),
        track(s),
        lines.join("\n"),
        s.pipelines_loaded,
        s.pipelines_made,
        result(&gates),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Series S run on a DXR 1.1 card with nothing dropped, as far as the native renderer can show it: its loops still have their limit.
    fn clean() -> Seen {
        Seen {
            version: "3.6".into(),
            program: Some("00ff".into()),
            library: Some("11ee".into()),
            pack: Some("22dd".into()),
            card_known: true,
            traces: true,
            tier: Some(11),
            rays_on: true,
            wait_without_limit: true,
            frames: 100,
            shown: 100,
            given_real: 100,
            presents_taken: 100,
            console: Some("series-s".into()),
            output: [1920, 1080],
            upscaler: Some(Up::Fsr),
            upscale: Some([1280, 720, 1920, 1080]),
            ..Seen::default()
        }
    }

    fn verdict(s: &Seen, name: &str) -> Verdict {
        gates(s).iter().find(|g| g.name == name).unwrap().verdict
    }

    #[test]
    fn benchmark_receipt_of_a_clean_run_holds_on_the_hashes_and_the_waits_and_claims_no_pass() {
        let s = clean();
        for name in ["G1", "G2", "G5", "G6"] {
            assert_eq!(verdict(&s, name), Verdict::Pass, "{name}");
        }
        for name in ["G0", "G3", "G4"] {
            assert_eq!(verdict(&s, name), Verdict::Hold, "{name}");
        }
        let text = text(&s, Duration::from_secs(15));
        assert!(text.contains("result: HOLD (G0, G3, G4); no violation counted so far"), "{text}");
        assert!(!text.to_ascii_lowercase().contains("full pass;") && !text.contains("PASS-C"), "{text}");
        for name in ["G0", "G1", "G2", "G3", "G4", "G5", "G6"] {
            assert!(text.contains(&format!("\n  {name} ")), "{name}: {text}");
        }
        assert!(text.contains("shiraz-game.exe SHA-256 00ff") && text.contains("shiraz_native.dll SHA-256 11ee"), "{text}");
    }

    /// The native renderer's loops have their limit: G4 fails whenever it is there, which is always so far.
    #[test]
    fn benchmark_receipt_fails_g4_on_the_loop_limit() {
        let s = Seen { loop_limit: 1 << 20, ..clean() };
        assert_eq!(verdict(&s, "G4"), Verdict::Fail);
        assert_eq!(result(&gates(&s)), "REJECT (G4)");
        assert!(gates(&s)[4].line().contains("loop_limit=1048576"));
        // Direct3D's own limit is counted and only holds the gate, which is held at best anyway.
        let over = Seen { over_limit: 2, ..clean() };
        assert_eq!(verdict(&over, "G4"), Verdict::Hold);
        assert!(gates(&over)[4].line().contains("groups_over_api_limit=2"));
    }

    /// Any one counted drop, limit or change fails its gate and the run: a counter is never a note.
    #[test]
    fn benchmark_receipt_fails_the_gate_of_every_violation() {
        type Break = fn(&mut Seen);
        let breaks: &[(&str, Break)] = &[
            ("G1", |s| s.left_out = 1),
            ("G1", |s| s.no_list = 1),
            ("G1", |s| s.indirect_dropped = 1),
            ("G1", |s| s.lists_lost = 1),
            ("G1", |s| s.wait_without_limit = false),
            ("G2", |s| s.rays_on = false),
            ("G2", |s| s.ray_passes_left_out = 1),
            ("G2", |s| s.misses_without_rays = 1),
            ("G2", |s| s.structures_without_memory = 1),
            ("G2", |s| s.traced_before_built = 1),
            ("G3", |s| s.waits_not_made = 1),
            ("G4", |s| s.loops_stopped = 1),
            ("G5", |s| s.generation_asked = 1),
            ("G5", |s| s.given_generated = 1),
            ("G5", |s| s.generated_left_out = 1),
            ("G5", |s| s.frames_dropped = 1),
            ("G5", |s| s.not_shown = 1),
            ("G5", |s| s.presents_failed = 1),
            ("G6", |s| s.console = None),
            ("G6", |s| s.console = Some("pc".into())),
            ("G6", |s| s.output = [1280, 720]),
            ("G6", |s| s.upscaler = Some(Up::Dlss)),
            ("G6", |s| s.upscale = Some([960, 540, 1920, 1080])),
            ("G6", |s| s.upscales_failed = 1),
            ("G6", |s| s.mip_bias = -1.0),
            ("G6", |s| s.coarser_levels = 1),
            ("G6", |s| s.sharper_textures = true),
            ("G6", |s| s.anisotropy = 16),
            ("G6", |s| s.sharpening = 0.2),
            ("G6", |s| s.hdr = true),
        ];
        for (n, (name, change)) in breaks.iter().enumerate() {
            let mut s = clean();
            change(&mut s);
            assert_eq!(verdict(&s, name), Verdict::Fail, "{n}: {name}");
            assert_eq!(result(&gates(&s)), format!("REJECT ({name})"), "{n}");
        }
    }

    #[test]
    fn benchmark_receipt_says_not_this_card_below_dxr_1_1_and_never_a_pass() {
        let s = Seen { traces: false, tier: Some(10), rays_on: false, ..clean() };
        assert_eq!(verdict(&s, "G2"), Verdict::NotThisCard);
        let line = gates(&s)[2].line();
        assert!(line.starts_with("G2 Ray tracing (check 2): N/A-CARD"), "{line}");
        assert!(result(&gates(&s)).contains("cannot give a full pass"));
        // Before there is a card nothing is known of it, which is not a pass either.
        assert_eq!(verdict(&Seen { card_known: false, ..clean() }, "G2"), Verdict::Hold);
    }

    #[test]
    fn benchmark_receipt_holds_the_preset_until_a_picture_shows_it() {
        assert_eq!(verdict(&Seen { upscale: None, ..clean() }, "G6"), Verdict::Hold);
        assert_eq!(verdict(&Seen { output: [0, 0], ..clean() }, "G6"), Verdict::Hold);
        assert_eq!(verdict(&Seen { upscaler: None, ..clean() }, "G6"), Verdict::Hold);
        let x = Seen { console: Some(" Series-X ".into()), output: [3840, 2160], upscaler: Some(Up::Own), upscale: None, ..clean() };
        assert_eq!(verdict(&x, "G6"), Verdict::Pass);
        // The game's own upscaler is the Series X's: one of ours there is the wrong one.
        assert_eq!(verdict(&Seen { upscaler: Some(Up::Fsr), ..x }, "G6"), Verdict::Fail);
    }

    #[test]
    fn benchmark_result_line_names_failed_gates_first_and_never_says_pass() {
        let mut s = Seen { loop_limit: 1 << 20, ..clean() };
        s.left_out = 3;
        s.presents_failed = 1;
        let result = result(&gates(&s));
        assert_eq!(result, "REJECT (G1, G4, G5)");
        let held = super::result(&gates(&Seen { loop_limit: 0, ..clean() }));
        assert!(held.starts_with("HOLD (G0, G3, G4)"), "{held}");
        for text in [result, held] {
            assert!(!text.contains("PASS"), "{text}");
        }
    }
}
