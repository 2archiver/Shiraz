//! Impulse triggers on Xbox pads (build 1.0.2.1 for the vehicle part,
//! Windows only). Xbox One and Series pads have a motor in each trigger.
//! XInput cannot drive them, so the title's own trigger levels
//! (`SetRumble`'s third and fourth values) were dropped for these pads. Here
//! they reach the pad, together with feedback made from the player's vehicle
//! in the style of racing games:
//!
//! - left trigger: a light hum while braking, and 15 Hz ABS pulses under hard
//!   braking that slows the car fast or lets it slide;
//! - right trigger: traction loss at launch, the drift angle (above about
//!   29 km/h), a pulse at each upshift (estimated from the speed), and a shake
//!   from a damaged engine;
//! - both: a short pulse on impacts and landings.
//!
//! The vehicle is read once per script update, on the title's script thread
//! (`crate::scripthook`): six of the title's script functions are called (the
//! player, the vehicle they are in, its speed, its speed in its own frame,
//! whether it is in the air, its engine health), each checked by the hash its
//! argument-count guard names. The pad's own trigger pulls are gas and brake.
//!
//! The four motors go out through Windows.Gaming.Input, every 12 ms, while
//! exactly one Xbox pad is connected (one gamepad there and one XInput slot
//! taken); otherwise nothing changes and the grips stay on XInput.
//! Bluetooth pads may not expose their trigger motors to Windows; USB and the
//! Xbox wireless adapter do. The in-game Vibration strength at 0 mutes them.
//!
//! Launcher, Controls > Xbox Controller > Accurate Xbox Vibration (no `setx`
//! needed): off by default since Shiraz 1.7.2, so the pad keeps the title's
//! two-motor rumble on XInput as before 1.7.0; `LARP_IMPULSE_TRIGGERS=1`
//! turns it on; `LARP_IMPULSE_STRENGTH`
//! (0 to 1) is the trigger motors' strength; `LARP_IMPULSE_CAR=0` turns the
//! vehicle feedback off (the title's own trigger levels stay);
//! `LARP_IMPULSE_OFF` lists the cases left out (`braking`, `traction`,
//! `shifts`, `damage`, `crashes`, `landings`). Diagnostics only:
//! `LARP_IMPULSE_GAIN=<0..2>` scales the vehicle feedback (1),
//! `LARP_IMPULSE_TEST=1` cycles the motors every 12 s, `LARP_IMPULSE_LOG=1`
//! writes the vehicle readings and trigger levels once a second.
//!
//! Ported from Darner (TrustNo1, GPL-3.0; `crates/darner-hle/src/impulse.rs`
//! at 58987f79, with 04f7b76b's drift threshold; credited in NOTICE.md): the
//! vehicle feedback model and its defaults, the script functions it reads,
//! and the output. Darner's F1 > Controls > Vibration rows are launcher
//! settings here.
//!
//! Shiraz 1.7.1 (its own tuning, from a report that the triggers felt harsh
//! and odd on a wired Xbox One pad even at 50%): the trigger motors follow a
//! felt curve ([`felt`]: low levels are much weaker, full stays full), so the
//! strength setting reads as it says; levels ramp up and down
//! ([`Ramp`]) instead of jumping every 12 ms; the pad is only written
//! when a level changes; and the steady hums (light braking, drifting in an
//! ordinary corner) start later and run softer.
//!
//! Shiraz 3.1: the curve and the ramps are for the car feedback only; the title's own trigger
//! levels reach the motors as the title sets them, as on the console ([`trigger_levels`]).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::scripthook::{self, Native};

use scripthook::BUILD_1_0_2_1;

const PLAYER_PED_ID: Native = Native { rva: 0x450_4480, hash: 0x6471_f11f_f69d_8a77 };
const GET_VEHICLE_PED_IS_IN: Native = Native { rva: 0x4bf_5050, hash: 0xe5d1_5782_9f6b_52fe };
const GET_ENTITY_SPEED: Native = Native { rva: 0x3c0_a900, hash: 0x5acc_207e_0494_5aef };
const GET_ENTITY_SPEED_VECTOR: Native = Native { rva: 0x3c0_a880, hash: 0x95be_623a_0d24_f67e };
const IS_ENTITY_IN_AIR: Native = Native { rva: 0x3c0_ded0, hash: 0xb68d_ff49_7791_c813 };
const GET_VEHICLE_ENGINE_HEALTH: Native = Native { rva: 0x4a8_65d0, hash: 0xbc4d_df7e_6f24_0053 };

const NATIVES: [Native; 6] = [
    PLAYER_PED_ID,
    GET_VEHICLE_PED_IS_IN,
    GET_ENTITY_SPEED,
    GET_ENTITY_SPEED_VECTOR,
    IS_ENTITY_IN_AIR,
    GET_VEHICLE_ENGINE_HEALTH,
];

/// The output period (about 80 Hz) and how often the pad is looked for.
const OUTPUT: Duration = Duration::from_millis(12);
const LOOK_FOR_PAD: Duration = Duration::from_secs(2);

/// The script update is hooked and the six functions were found.
static HOOKED: AtomicBool = AtomicBool::new(false);
/// An Xbox pad's four motors are ours (slot 0); see [`takes_slot`].
static DRIVING: AtomicBool = AtomicBool::new(false);
/// The vehicle feedback's trigger levels, f32 bits.
static VEHICLE_LT: AtomicU32 = AtomicU32::new(0);
static VEHICLE_RT: AtomicU32 = AtomicU32::new(0);
/// The title's trigger levels and grip motor speeds for slot 0, f32 bits
/// and two u16s.
static TITLE_LT: AtomicU32 = AtomicU32::new(0);
static TITLE_RT: AtomicU32 = AtomicU32::new(0);
static GRIP: AtomicU32 = AtomicU32::new(0);
/// Last time (ms since start) the readings were logged.
static LOGGED: AtomicU64 = AtomicU64::new(0);

/// The vehicle feedback's cases, each with a launcher switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Braking,
    Traction,
    Shifts,
    Damage,
    Crashes,
    Landings,
}

/// Every case and its name in `LARP_IMPULSE_OFF`.
pub(crate) const SOURCES: [(Source, &str); 6] = [
    (Source::Braking, "braking"),
    (Source::Traction, "traction"),
    (Source::Shifts, "shifts"),
    (Source::Damage, "damage"),
    (Source::Crashes, "crashes"),
    (Source::Landings, "landings"),
];

/// The cases named in `off` (comma or space separated), as a bit set.
fn parse_off(off: &str) -> u8 {
    off.split([',', ' ', ';'])
        .map(|word| word.trim().to_ascii_lowercase())
        .filter_map(|word| SOURCES.iter().position(|(_, name)| *name == word))
        .fold(0, |bits, i| bits | (1 << i))
}

/// Whether `source` is on (not listed in `LARP_IMPULSE_OFF`).
fn source_on(source: Source) -> bool {
    static OFF: std::sync::LazyLock<u8> =
        std::sync::LazyLock::new(|| env("LARP_IMPULSE_OFF").map_or(0, |v| parse_off(&v)));
    let i = SOURCES.iter().position(|(s, _)| *s == source).unwrap_or(0);
    (*OFF & (1 << i)) == 0
}

/// The trigger motors' strength, 0 to 1 (`LARP_IMPULSE_STRENGTH`, 1).
fn strength() -> f32 {
    static STRENGTH: std::sync::LazyLock<f32> = std::sync::LazyLock::new(|| {
        env("LARP_IMPULSE_STRENGTH")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|g| g.is_finite())
            .map_or(1.0, |g| g.clamp(0.0, 1.0))
    });
    *STRENGTH
}

/// Whether the vehicle feedback is wanted (`LARP_IMPULSE_CAR`, on unless `0`).
pub fn car_feedback() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| env("LARP_IMPULSE_CAR").is_none_or(|v| v != "0"));
    enabled() && *ON
}

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::default());
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// Whether impulse triggers are wanted (`LARP_IMPULSE_TRIGGERS`, off unless `1`/`on`).
pub fn enabled() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        env("LARP_IMPULSE_TRIGGERS").is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    });
    *ON
}

fn test_mode() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| env("LARP_IMPULSE_TEST").is_some_and(|v| v == "1"));
    *ON
}

fn log_wanted() -> bool {
    static ON: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| env("LARP_IMPULSE_LOG").is_some_and(|v| v == "1"));
    *ON
}

fn gain() -> f32 {
    static GAIN: std::sync::LazyLock<f32> = std::sync::LazyLock::new(|| {
        env("LARP_IMPULSE_GAIN")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|g| g.is_finite())
            .map_or(1.0, |g| g.clamp(0.0, 2.0))
    });
    *GAIN
}

fn start() -> Instant {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    *START
}

fn now_ms() -> u64 {
    start().elapsed().as_millis() as u64
}

fn load(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

/// The pad slot whose motors the impulse output sets (all four, grips
/// included): the rumble thread leaves it alone and hands its grip speeds
/// over with [`grip`].
pub(crate) fn takes_slot(slot: usize) -> bool {
    slot == 0 && DRIVING.load(Ordering::Acquire)
}

/// The trigger level a motor is driven at for `level` (0 to 1): the motors are felt strongly
/// at low levels, so the level is raised to 1.5 (0.25 is driven at 0.125, 0.5 at 0.35, 1 at 1).
fn felt(level: f32) -> f32 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    level.min(1.0).powf(1.5)
}

/// The trigger motors' ramps: a level rises over about three output periods (36 ms) and
/// falls over about eight (100 ms), so the motors do not jump between levels each period.
#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    now: [f32; 2],
}

impl Ramp {
    const RISE: f32 = 0.55;
    const FALL: f32 = 0.25;

    fn step(&mut self, target: [f32; 2]) -> [f32; 2] {
        for (n, t) in self.now.iter_mut().zip(target) {
            let t = t.clamp(0.0, 1.0);
            *n += (t - *n) * if t > *n { Self::RISE } else { Self::FALL };
            if *n < 0.004 {
                *n = 0.0;
            }
        }
        self.now
    }
}

/// The grip motor speeds the title asked for on slot 0.
pub(crate) fn grip(low: u16, high: u16) {
    GRIP.store(u32::from(low) << 16 | u32::from(high), Ordering::Relaxed);
}

/// The title's trigger levels from `SetRumble` for `slot`.
pub(crate) fn title_triggers(slot: usize, left: f32, right: f32) {
    if slot == 0 {
        TITLE_LT.store(left.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        TITLE_RT.store(right.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

/// Hooks the script update and starts the output thread.
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, _base: usize) {
    if !enabled() {
        tracing::info!("impulse triggers: off (launcher)");
        return;
    }
    if !cfg!(windows) {
        return;
    }
    let _ = start();
    // The output works on any build: it forwards the title's own levels.
    std::thread::Builder::new()
        .name("impulse triggers".into())
        .spawn(output_loop)
        .ok();
    if !car_feedback() {
        tracing::info!("impulse triggers: the title's own trigger levels only (car feedback off in the launcher)");
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::info!(
            "impulse triggers: the title's own trigger levels only (the vehicle feedback is for build 1.0.2.1)"
        );
        return;
    }
    if !scripthook::check(&NATIVES) {
        tracing::warn!("impulse triggers: the script update is not hooked or a script function is not where 1.0.2.1 has it; vehicle feedback off");
        return;
    }
    HOOKED.store(true, Ordering::Release);
    tracing::info!("impulse triggers: vehicle feedback on the script update");
}

/// Calls `native` (see [`scripthook::call`]).
///
/// # Safety
/// On the script thread, after its update; functions checked in [`install`].
unsafe fn call(native: Native, args: &[u64]) -> [u64; 4] {
    // SAFETY: the caller's promise.
    unsafe { scripthook::call(native, args) }
}

fn f32_low(word: u64) -> f32 {
    f32::from_bits(word as u32)
}

/// After each script update: reads the player's vehicle and updates the
/// trigger levels the output sends.
pub(crate) fn tick() {
    if !HOOKED.load(Ordering::Acquire) {
        return;
    }
    if !DRIVING.load(Ordering::Acquire) || test_mode() {
        ENGINE.with(|e| e.borrow_mut().reset());
        return;
    }
    // SAFETY: on the script thread, after its update; functions checked.
    let sample = unsafe {
        let ped = call(PLAYER_PED_ID, &[]);
        if ped[0] == 0 && ped[1] == 0 {
            None
        } else {
            let vehicle = call(GET_VEHICLE_PED_IS_IN, &[ped[0], ped[1], 0]);
            if vehicle[0] == 0 && vehicle[1] == 0 {
                Some(Sample::default())
            } else {
                let v = [vehicle[0], vehicle[1]];
                let speed = f32_low(call(GET_ENTITY_SPEED, &v)[0]);
                let air = call(IS_ENTITY_IN_AIR, &v)[0] & 0xff != 0;
                let health = f32_low(call(GET_VEHICLE_ENGINE_HEALTH, &v)[0]);
                let local = call(GET_ENTITY_SPEED_VECTOR, &[v[0], v[1], 1]);
                let (brake, throttle) = pad_triggers();
                Some(Sample {
                    valid: true,
                    airborne: air,
                    speed,
                    local: [f32_low(local[0]), f32_low(local[0] >> 32), f32_low(local[1])],
                    // The title's scale is 0 to 1000; 1 or below is taken as 0 to 1.
                    engine_health: if health > 1.0 { health / 1000.0 } else { health },
                    throttle,
                    brake,
                    now_ms: now_ms(),
                })
            }
        }
    };
    let sample = sample.unwrap_or_default();
    let config = Config::with_gain(gain()).only(source_on);
    let (lt, rt) = ENGINE.with(|e| e.borrow_mut().update(&sample, &config));
    VEHICLE_LT.store(lt.to_bits(), Ordering::Relaxed);
    VEHICLE_RT.store(rt.to_bits(), Ordering::Relaxed);
    if log_wanted() {
        let now = now_ms();
        if now >= LOGGED.load(Ordering::Relaxed) + 1000 {
            LOGGED.store(now, Ordering::Relaxed);
            tracing::info!(
                in_vehicle = sample.valid,
                speed = sample.speed,
                air = sample.airborne,
                health = sample.engine_health,
                throttle = sample.throttle,
                brake = sample.brake,
                local = ?sample.local,
                vehicle = ?(lt, rt),
                title = ?(load(&TITLE_LT), load(&TITLE_RT)),
                "impulse triggers: readings"
            );
        }
    }
}

/// Brake and gas: the left and right trigger pulls of XInput slot 0.
#[cfg(windows)]
fn pad_triggers() -> (f32, f32) {
    use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
    // SAFETY: a plain out struct.
    if unsafe { XInputGetState(0, &mut state) } != 0 {
        return (0.0, 0.0);
    }
    (
        f32::from(state.Gamepad.bLeftTrigger) / 255.0,
        f32::from(state.Gamepad.bRightTrigger) / 255.0,
    )
}

#[cfg(not(windows))]
fn pad_triggers() -> (f32, f32) {
    (0.0, 0.0)
}

/// Any XInput slot taken.
#[cfg(windows)]
fn xinput_pad_present() -> bool {
    use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    (0..4u32).any(|s| {
        let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
        // SAFETY: a plain out struct.
        unsafe { XInputGetState(s, &mut state) == 0 }
    })
}

/// One Xbox pad connected: one XInput slot taken and one Windows.Gaming.Input
/// gamepad (the same pad, then).
#[cfg(windows)]
fn find_pad() -> Option<windows::Gaming::Input::Gamepad> {
    use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    let slots = (0..4u32)
        .filter(|&s| {
            let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
            // SAFETY: a plain out struct.
            unsafe { XInputGetState(s, &mut state) == 0 }
        })
        .collect::<Vec<_>>();
    if slots != [0] {
        return None;
    }
    let pads = windows::Gaming::Input::Gamepad::Gamepads().ok()?;
    if pads.Size().ok()? != 1 {
        return None;
    }
    pads.GetAt(0).ok()
}

#[cfg(windows)]
fn output_loop() {
    use windows::Gaming::Input::GamepadVibration;
    let mut pad: Option<windows::Gaming::Input::Gamepad> = None;
    let mut looked = Instant::now().checked_sub(LOOK_FOR_PAD).unwrap_or_else(Instant::now);
    let mut said_none = false;
    let off = GamepadVibration { LeftMotor: 0.0, RightMotor: 0.0, LeftTrigger: 0.0, RightTrigger: 0.0 };
    let mut ramp = Ramp::default();
    let mut sent: Option<([f32; 4], Instant)> = None;
    loop {
        std::thread::sleep(OUTPUT);
        if looked.elapsed() >= LOOK_FOR_PAD {
            looked = Instant::now();
            let found = find_pad();
            match (&pad, &found) {
                (None, Some(_)) => {
                    tracing::info!("impulse triggers: an Xbox pad's trigger motors are driven (Windows.Gaming.Input)");
                    said_none = false;
                }
                (Some(old), None) => {
                    let _ = old.SetVibration(off);
                    sent = None;
                    tracing::info!("impulse triggers: no single Xbox pad any more; grips back on XInput");
                }
                _ => {}
            }
            if found.is_none() && pad.is_none() && !said_none && xinput_pad_present() {
                said_none = true;
                tracing::info!(
                    "impulse triggers: waiting for exactly one Xbox pad (more than one, or none that Windows.Gaming.Input lists)"
                );
            }
            pad = found;
            DRIVING.store(pad.is_some(), Ordering::Release);
        }
        let Some(p) = &pad else { continue };
        let (low, high, lt, rt) = if test_mode() {
            test_levels(now_ms())
        } else if !crate::modules::gameinput::feedback_on() {
            // The in-game Vibration strength is 0.
            ramp = Ramp::default();
            (0.0, 0.0, 0.0, 0.0)
        } else {
            let grip = GRIP.load(Ordering::Relaxed);
            // Shiraz 3.1: only the car feedback is curved and ramped; the
            // title's own levels reach the motors as it sets them.
            let car = ramp.step([load(&VEHICLE_LT), load(&VEHICLE_RT)].map(felt));
            let [lt, rt] = trigger_levels(car, [load(&TITLE_LT), load(&TITLE_RT)], strength());
            (f32::from((grip >> 16) as u16) / 65535.0, f32::from(grip as u16) / 65535.0, lt, rt)
        };
        let now = [low, high, lt, rt].map(|v| v.clamp(0.0, 1.0));
        // Written when a level changes, and again every 250 ms.
        let due = sent.is_none_or(|(last, at)| {
            at.elapsed() >= Duration::from_millis(250) || last.iter().zip(now).any(|(a, b)| (a - b).abs() > 0.002)
        });
        if !due {
            continue;
        }
        sent = Some((now, Instant::now()));
        let _ = p.SetVibration(GamepadVibration {
            LeftMotor: f64::from(now[0]),
            RightMotor: f64::from(now[1]),
            LeftTrigger: f64::from(now[2]),
            RightTrigger: f64::from(now[3]),
        });
    }
}

#[cfg(not(windows))]
fn output_loop() {}

/// The trigger motors' levels: the car feedback (`car`, already on the [`felt`] curve and
/// ramped) or the title's own levels (`title`, which the title scales itself), whichever is
/// stronger, times the launcher's strength.
///
/// Shiraz 3.1: the title's levels are no longer bent by the curve or ramped. The title sends
/// them through `IGameInputDevice::SetRumbleState` (`GameInputRumbleParams`' `leftTrigger` and
/// `rightTrigger`, each a motor level from 0 to 1) and on the console they reach the motors
/// as set; Windows.Gaming.Input's `GamepadVibration::LeftTrigger` and `RightTrigger` take the
/// same 0 to 1 level. The curve and the ramp (Shiraz 1.7.1) were made for Darner's car
/// feedback, which is no console effect, and stay on it alone.
fn trigger_levels(car: [f32; 2], title: [f32; 2], launcher: f32) -> [f32; 2] {
    [0, 1].map(|i| car[i].max(title[i].clamp(0.0, 1.0)) * launcher.clamp(0.0, 1.0))
}

/// Stops the pad's four motors (on exit).
pub fn stop() {
    if DRIVING.swap(false, Ordering::AcqRel) {
        stop_pad();
    }
}

#[cfg(windows)]
fn stop_pad() {
    use windows::Gaming::Input::GamepadVibration;
    if let Some(p) = find_pad() {
        let _ = p.SetVibration(GamepadVibration { LeftMotor: 0.0, RightMotor: 0.0, LeftTrigger: 0.0, RightTrigger: 0.0 });
    }
}

#[cfg(not(windows))]
fn stop_pad() {}

/// `LARP_IMPULSE_TEST=1`: grips low/high and triggers left/right over a
/// 12 s cycle.
fn test_levels(now: u64) -> (f32, f32, f32, f32) {
    match now % 12_000 {
        0..2_000 => (0.0, 0.0, 1.0, 0.0),
        2_000..4_000 => (0.0, 0.0, 0.0, 1.0),
        4_000..6_000 => (0.0, 0.0, 1.0, 1.0),
        6_000..8_000 => (0.5, 0.5, 0.0, 0.0),
        8_000..10_000 => (1.0, 1.0, 1.0, 1.0),
        _ => (0.0, 0.0, 0.0, 0.0),
    }
}

/// One reading of the player's vehicle.
#[derive(Clone, Copy, Debug, Default)]
struct Sample {
    /// The player is in a vehicle.
    valid: bool,
    airborne: bool,
    /// m/s.
    speed: f32,
    /// Speed in the vehicle's frame: right, forward, up (m/s).
    local: [f32; 3],
    /// 0 to 1.
    engine_health: f32,
    throttle: f32,
    brake: f32,
    now_ms: u64,
}

/// The feedback's tuning (the defaults of the model this is ported from).
#[derive(Clone, Copy, Debug)]
struct Config {
    gain: f32,
    brake_gain: f32,
    abs_freq_hz: f32,
    abs_min_brake: f32,
    abs_gain: f32,
    abs_min_decel: f32,
    abs_min_slip_deg: f32,
    launch_min_throttle: f32,
    launch_gain: f32,
    launch_min_speed: f32,
    launch_max_speed: f32,
    drift_min_angle: f32,
    drift_gain: f32,
    drift_min_speed: f32,
    shift_gain: f32,
    damage_gain: f32,
    impact_gain: f32,
    landing_gain: f32,
    motor_floor: f32,
    max_trigger: f32,
}

impl Config {
    fn with_gain(gain: f32) -> Self {
        Self {
            gain,
            // Shiraz 1.7.1: softer and only from a firmer pull (was 0.14 from 0.18).
            brake_gain: 0.12,
            abs_freq_hz: 15.0,
            abs_min_brake: 0.55,
            abs_gain: 0.25,
            abs_min_decel: 3.0,
            abs_min_slip_deg: 6.0,
            launch_min_throttle: 0.75,
            launch_gain: 0.45,
            launch_min_speed: 1.0,
            launch_max_speed: 22.0,
            // Shiraz 1.7.1: from 12 degrees (was 8) and softer (was 0.55), so an ordinary
            // fast corner, where the title's cars slide a little, does not hum.
            drift_min_angle: 12.0,
            drift_gain: 0.42,
            // About 29 km/h: below it a slow vehicle that steers by its rear
            // wheels (a forklift) slides sideways at its centre in every turn.
            drift_min_speed: 8.0,
            shift_gain: 0.28,
            damage_gain: 0.22,
            impact_gain: 0.60,
            landing_gain: 0.55,
            motor_floor: 0.05,
            max_trigger: 1.0,
        }
    }

    /// The feedback with the cases switched off in the launcher (`on` says
    /// which are on) left out.
    fn only(mut self, on: impl Fn(Source) -> bool) -> Self {
        if !on(Source::Braking) {
            self.brake_gain = 0.0;
            self.abs_gain = 0.0;
        }
        if !on(Source::Traction) {
            self.launch_gain = 0.0;
            self.drift_gain = 0.0;
        }
        if !on(Source::Shifts) {
            self.shift_gain = 0.0;
        }
        if !on(Source::Damage) {
            self.damage_gain = 0.0;
        }
        if !on(Source::Crashes) {
            self.impact_gain = 0.0;
        }
        if !on(Source::Landings) {
            self.landing_gain = 0.0;
        }
        self
    }
}

/// A pulse that fades linearly from `strength` to 0 over `[start, end)`.
#[derive(Clone, Copy, Debug, Default)]
struct Pulse {
    start: u64,
    end: u64,
    strength: f32,
}

impl Pulse {
    fn at(&self, now: u64) -> f32 {
        if self.end <= self.start || now >= self.end {
            return 0.0;
        }
        let t = (now.saturating_sub(self.start)) as f32 / (self.end - self.start) as f32;
        self.strength * (1.0 - t.clamp(0.0, 1.0))
    }

    fn start(now: u64, ms: u64, strength: f32) -> Self {
        Self { start: now, end: now + ms, strength }
    }
}

/// The vehicle feedback model: trigger levels from successive readings.
#[derive(Clone, Copy, Debug, Default)]
struct Engine {
    have_prev: bool,
    prev_ms: u64,
    prev_speed: f32,
    prev_forward: f32,
    prev_vertical: f32,
    a_long: f32,
    was_air: bool,
    prev_gear: u32,
    abs_phase: f32,
    damage_phase: f32,
    shift: Pulse,
    impact: Pulse,
    landing: Pulse,
}

/// A gear guessed from the speed (m/s), for upshift pulses.
fn gear_for_speed(speed: f32) -> u32 {
    match speed {
        s if s < 5.0 => 1,
        s if s < 12.0 => 2,
        s if s < 22.0 => 3,
        s if s < 35.0 => 4,
        _ => 5,
    }
}

const TAU: f32 = std::f32::consts::TAU;

impl Engine {
    fn reset(&mut self) {
        *self = Self::default();
    }

    /// The left and right trigger levels for this reading.
    fn update(&mut self, s: &Sample, c: &Config) -> (f32, f32) {
        if !s.valid {
            self.reset();
            return (0.0, 0.0);
        }
        let [lateral, forward, vertical] = s.local;
        if !self.have_prev {
            *self = Self {
                have_prev: true,
                prev_ms: s.now_ms,
                prev_speed: s.speed,
                prev_forward: forward,
                prev_vertical: vertical,
                was_air: s.airborne,
                prev_gear: gear_for_speed(s.speed),
                ..Self::default()
            };
            return (0.0, 0.0);
        }
        let mut dt = s.now_ms.saturating_sub(self.prev_ms) as f32 / 1000.0;
        if dt <= 0.0001 || dt > 0.15 {
            dt = 1.0 / 60.0;
        }
        self.prev_ms = s.now_ms;

        let speed = s.speed.max(0.0);
        let slip = lateral.abs().atan2(forward.abs().max(2.5)).to_degrees();
        let raw_long = (forward - self.prev_forward) / dt;
        self.a_long += (raw_long.clamp(-60.0, 60.0) - self.a_long) * 0.25;

        let drop = self.prev_speed - speed;
        if !s.airborne && drop > 5.0 {
            self.impact = Pulse::start(s.now_ms, 250, c.impact_gain * (drop / 20.0).clamp(0.3, 1.0));
        }
        if self.was_air && !s.airborne {
            self.landing = Pulse::start(
                s.now_ms,
                180,
                c.landing_gain * (self.prev_vertical.abs() / 15.0).clamp(0.2, 1.0),
            );
        }
        let gear = gear_for_speed(speed);
        if gear > self.prev_gear && s.throttle > 0.25 {
            self.shift = Pulse::start(s.now_ms, 120, c.shift_gain * s.throttle);
        }
        self.prev_gear = gear;

        let throttle = s.throttle.clamp(0.0, 1.0);
        let brake = s.brake.clamp(0.0, 1.0);

        // Left: a light hum while braking, and ABS pulses.
        let mut lt = 0.0f32;
        if !s.airborne && brake > 0.3 && speed > 3.0 {
            lt = c.brake_gain * brake;
        }
        let abs = !s.airborne
            && brake > c.abs_min_brake
            && speed > 3.0
            && (self.a_long < -c.abs_min_decel || slip > c.abs_min_slip_deg);
        if abs {
            self.abs_phase += TAU * c.abs_freq_hz.max(1.0) * dt;
            if self.abs_phase > TAU {
                self.abs_phase -= TAU;
            }
            lt = lt.max(c.abs_gain * brake * (0.5 + 0.5 * self.abs_phase.sin()));
        }

        // Right: launch slip, drift, upshifts and engine damage.
        let mut rt = 0.0f32;
        if !s.airborne
            && throttle > c.launch_min_throttle
            && speed >= c.launch_min_speed
            && speed < c.launch_max_speed
            && self.a_long > 1.0
        {
            rt = rt.max(c.launch_gain * throttle * ((self.a_long - 1.0) / 5.0).clamp(0.0, 1.0));
        }
        if !s.airborne && speed > c.drift_min_speed && slip > c.drift_min_angle {
            let angle = ((slip - c.drift_min_angle) / (35.0 - c.drift_min_angle).max(1.0)).clamp(0.0, 1.0);
            rt = rt.max(c.drift_gain * angle * (speed / 15.0).clamp(0.0, 1.0));
        }
        if s.engine_health < 0.4 && throttle > 0.1 {
            self.damage_phase += TAU * 9.0 * dt;
            if self.damage_phase > TAU {
                self.damage_phase -= TAU;
            }
            rt = rt.max(
                c.damage_gain * ((0.4 - s.engine_health) / 0.4) * throttle * (0.5 + 0.5 * self.damage_phase.sin()),
            );
        }
        rt = rt.max(self.shift.at(s.now_ms));
        let both = self.impact.at(s.now_ms).max(self.landing.at(s.now_ms));
        lt = lt.max(both);
        rt = rt.max(both);

        self.prev_speed = speed;
        self.prev_forward = forward;
        self.prev_vertical = vertical;
        self.was_air = s.airborne;
        (shape(lt, c), shape(rt, c))
    }
}

/// Gain, a cut-off below 0.03, a floor the motors can be felt at, and the cap.
fn shape(v: f32, c: &Config) -> f32 {
    if v.is_nan() || v <= 0.0 || c.gain <= 0.0 {
        return 0.0;
    }
    let v = v * c.gain;
    if v < 0.03 {
        return 0.0;
    }
    v.max(c.motor_floor).clamp(0.0, c.max_trigger)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(ms: u64, speed: f32, forward: f32, lateral: f32, throttle: f32, brake: f32) -> Sample {
        Sample {
            valid: true,
            airborne: false,
            speed,
            local: [lateral, forward, 0.0],
            engine_health: 1.0,
            throttle,
            brake,
            now_ms: ms,
        }
    }

    fn run(samples: &[Sample]) -> Vec<(f32, f32)> {
        let mut e = Engine::default();
        let c = Config::with_gain(1.0);
        samples.iter().map(|s| e.update(s, &c)).collect()
    }

    #[test]
    fn on_foot_and_the_first_reading_are_silent() {
        assert_eq!(run(&[Sample::default()]), [(0.0, 0.0)]);
        assert_eq!(run(&[car(0, 20.0, 20.0, 0.0, 1.0, 0.0)]), [(0.0, 0.0)]);
    }

    #[test]
    fn steady_cruise_is_silent() {
        let s: Vec<_> = (0..60).map(|i| car(i * 16, 20.0, 20.0, 0.0, 0.3, 0.0)).collect();
        assert!(run(&s).iter().all(|&m| m == (0.0, 0.0)));
    }

    #[test]
    fn light_braking_hums_the_left_trigger_only() {
        let s: Vec<_> = (0..10).map(|i| car(i * 16, 20.0, 20.0, 0.0, 0.0, 0.4)).collect();
        let last = *run(&s).last().unwrap();
        // 0.12 x 0.4 is below the floor the motor is felt at, so the floor.
        assert_eq!(last, (0.05, 0.0));
    }

    #[test]
    fn hard_braking_that_slows_the_car_pulses() {
        // 1 m/s lost per 16 ms reading: about 60 m/s² of deceleration.
        let s: Vec<_> =
            (0..40).map(|i| car(i * 16, 30.0 - i as f32, 30.0 - i as f32, 0.0, 0.0, 1.0)).collect();
        let left: Vec<f32> = run(&s).iter().skip(5).map(|m| m.0).collect();
        let (lo, hi) = left.iter().fold((f32::MAX, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(hi > 0.2 && hi - lo > 0.05, "ABS should pulse: {left:?}");
    }

    #[test]
    fn a_drift_rumbles_the_right_trigger() {
        let s: Vec<_> = (0..10).map(|i| car(i * 16, 15.0, 10.0, 8.0, 0.5, 0.0)).collect();
        let last = *run(&s).last().unwrap();
        assert!(last.1 > 0.2, "{last:?}");
        assert_eq!(last.0, 0.0);
    }

    #[test]
    fn a_slow_turn_sliding_at_the_centre_is_no_drift() {
        // A rear-steered forklift turning at 6 m/s: its centre slides sideways
        // well past the drift angle, with no throttle (the game drives it).
        let s: Vec<_> = (0..30).map(|i| car(i * 16, 6.0, 4.5, 4.0, 0.0, 0.0)).collect();
        assert!(run(&s).iter().all(|&m| m == (0.0, 0.0)), "{:?}", run(&s));
    }

    #[test]
    fn an_impact_pulses_both_and_fades() {
        let mut s: Vec<_> = (0..5).map(|i| car(i * 16, 25.0, 25.0, 0.0, 0.0, 0.0)).collect();
        s.push(car(80, 5.0, 5.0, 0.0, 0.0, 0.0));
        s.push(car(400, 5.0, 5.0, 0.0, 0.0, 0.0));
        let out = run(&s);
        let hit = out[5];
        assert!(hit.0 > 0.5 && hit.1 > 0.5, "{hit:?}");
        assert_eq!(out[6], (0.0, 0.0), "faded after 250 ms");
    }

    #[test]
    fn gain_zero_silences_and_weak_levels_are_cut() {
        let c = Config { gain: 0.0, ..Config::with_gain(1.0) };
        assert_eq!(shape(0.5, &c), 0.0);
        let c = Config::with_gain(1.0);
        assert_eq!(shape(0.01, &c), 0.0);
        assert_eq!(shape(0.01, &c), 0.0);
        assert_eq!(shape(0.035, &c), 0.05, "raised to the floor");
        assert_eq!(shape(2.0, &c), 1.0);
    }

    fn car_in_air(ms: u64, speed: f32, vertical: f32) -> Sample {
        Sample { airborne: true, local: [0.0, speed, vertical], ..car(ms, speed, speed, 0.0, 0.0, 0.0) }
    }

    /// Runs `samples` with only `off` switched off; the peak of each trigger.
    fn peak_without(off: Option<Source>, samples: &[Sample]) -> (f32, f32) {
        let mut e = Engine::default();
        let c = Config::with_gain(1.0).only(|s| Some(s) != off);
        samples.iter().map(|s| e.update(s, &c)).fold((0.0f32, 0.0f32), |(l, r), (a, b)| (l.max(a), r.max(b)))
    }

    /// Each case's launcher switch silences its own feedback and no other's.
    #[test]
    fn each_vibration_switch_silences_its_own_case_only() {
        let braking: Vec<_> =
            (0..40).map(|i| car(i * 16, 30.0 - i as f32 * 0.5, 30.0 - i as f32 * 0.5, 0.0, 0.0, 1.0)).collect();
        // Full gas from 1.2 m/s, gaining 0.1 m/s per 16 ms reading (and staying
        // in the first gear the speed gives): wheel spin.
        let launch: Vec<_> =
            (0..30).map(|i| car(i * 16, 1.2 + i as f32 * 0.1, 1.2 + i as f32 * 0.1, 0.0, 1.0, 0.0)).collect();
        let drift: Vec<_> = (0..10).map(|i| car(i * 16, 15.0, 10.0, 8.0, 0.5, 0.0)).collect();
        // Gear 2 to 3 at 12 m/s, on light gas (below the launch's).
        let shift: Vec<_> = (0..6).map(|i| car(i * 16, 11.0 + i as f32 * 0.4, 11.0 + i as f32 * 0.4, 0.0, 0.5, 0.0)).collect();
        let damage: Vec<_> =
            (0..30).map(|i| Sample { engine_health: 0.1, ..car(i * 16, 10.0, 10.0, 0.0, 0.5, 0.0) }).collect();
        let mut crash: Vec<_> = (0..5).map(|i| car(i * 16, 25.0, 25.0, 0.0, 0.0, 0.0)).collect();
        crash.push(car(80, 5.0, 5.0, 0.0, 0.0, 0.0));
        let mut landing: Vec<_> = (0..5).map(|i| car_in_air(i * 16, 20.0, -12.0)).collect();
        landing.push(car(80, 20.0, 20.0, 0.0, 0.0, 0.0));

        let cases: [(Source, &[Sample], bool, bool); 7] = [
            (Source::Braking, &braking, true, false),
            (Source::Traction, &launch, false, true),
            (Source::Traction, &drift, false, true),
            (Source::Shifts, &shift, false, true),
            (Source::Damage, &damage, false, true),
            (Source::Crashes, &crash, true, true),
            (Source::Landings, &landing, true, true),
        ];
        for (source, samples, left, right) in cases {
            let on = peak_without(None, samples);
            assert_eq!((on.0 > 0.0, on.1 > 0.0), (left, right), "{source:?} with every switch on: {on:?}");
            assert_eq!(peak_without(Some(source), samples), (0.0, 0.0), "{source:?} switched off");
            for (other, _) in SOURCES {
                if other != source {
                    assert_eq!(peak_without(Some(other), samples), on, "{other:?} off changes {source:?}");
                }
            }
        }
    }

    #[test]
    fn a_light_pull_of_the_brake_is_silent() {
        let s: Vec<_> = (0..10).map(|i| car(i * 16, 20.0, 20.0, 0.0, 0.0, 0.25)).collect();
        assert_eq!(*run(&s).last().unwrap(), (0.0, 0.0));
    }

    #[test]
    fn the_felt_curve_keeps_full_and_softens_low_levels() {
        assert_eq!(felt(0.0), 0.0);
        assert_eq!(felt(1.0), 1.0);
        assert!((felt(0.25) - 0.125).abs() < 1e-6);
        assert!(felt(0.5) < 0.36 && felt(0.5) > 0.35);
        assert_eq!(felt(f32::NAN), 0.0);
    }

    #[test]
    fn the_louder_of_car_and_title_drives_each_trigger_at_the_launcher_strength() {
        assert_eq!(trigger_levels([1.0, 0.0], [0.0, 1.0], 1.0), [1.0, 1.0]);
        assert_eq!(trigger_levels([0.0, 0.0], [0.0, 0.0], 1.0), [0.0, 0.0]);
        assert_eq!(trigger_levels([1.0, 1.0], [0.0, 0.0], 0.5), [0.5, 0.5]);
        // The title's own levels go out as the title set them, as on the console.
        assert_eq!(trigger_levels([0.0, 0.0], [0.25, 0.6], 1.0), [0.25, 0.6]);
        assert_eq!(trigger_levels([0.0, 0.0], [0.5, 2.0], 0.5), [0.25, 0.5]);
        // The car feedback is curved before it gets here.
        assert!(trigger_levels([felt(0.25), 0.0], [0.0, 0.0], 1.0)[0] < 0.25);
    }

    #[test]
    fn the_ramp_rises_fast_and_falls_slower() {
        let mut r = Ramp::default();
        let up: Vec<f32> = (0..4).map(|_| r.step([1.0, 0.0])[0]).collect();
        assert!(up[0] > 0.5 && up[3] > 0.95, "{up:?}");
        let down: Vec<f32> = (0..4).map(|_| r.step([0.0, 0.0])[0]).collect();
        assert!(down[0] > 0.7 && down[3] > 0.25 && down[3] < 0.35, "{down:?}");
        let mut r = Ramp::default();
        for _ in 0..40 {
            r.step([1.0, 1.0]);
        }
        for _ in 0..40 {
            r.step([0.0, 0.0]);
        }
        assert_eq!(r.step([0.0, 0.0]), [0.0, 0.0], "settles at 0");
    }

    #[test]
    fn the_off_list_names_cases() {
        assert_eq!(parse_off(""), 0);
        assert_eq!(parse_off("shifts"), 1 << 2);
        assert_eq!(parse_off("Braking, landings"), 1 | (1 << 5));
        assert_eq!(parse_off("nonsense"), 0);
    }

    #[test]
    fn the_test_cycle_covers_every_motor() {
        assert_eq!(test_levels(0), (0.0, 0.0, 1.0, 0.0));
        assert_eq!(test_levels(2_500), (0.0, 0.0, 0.0, 1.0));
        assert_eq!(test_levels(9_000), (1.0, 1.0, 1.0, 1.0));
        assert_eq!(test_levels(11_000), (0.0, 0.0, 0.0, 0.0));
    }
}
