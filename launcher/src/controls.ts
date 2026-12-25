import type { Definition, LaunchOptions, PathCheckState, Paths, ProcessKind, SettingsTab } from './types'

const requiredPaths: Record<ProcessKind, (keyof Paths)[]> = {
  play: ['gameDir', 'larpExe', 'dataDir', 'cacheDir'],
  shaders: ['gameDir', 'larpExe', 'cacheDir'],
  profile: ['larpExe'],
}

export function pathsReady(kind: ProcessKind, states: Record<keyof Paths, PathCheckState>): boolean {
  return requiredPaths[kind].every(key => states[key].state === 'ok')
}

export interface PathFieldMeta {
  key: keyof Paths
  label: string
  shortLabel: string
  optional?: boolean
  advanced?: boolean
  ext?: string
  help: string
}

export const pathFields: PathFieldMeta[] = [
  {
    key: 'gameDir',
    label: 'Game Folder',
    shortLabel: 'Game',
    help: 'Folder containing game_scarlett_master.exe',
  },
  {
    key: 'larpExe',
    label: 'Shiraz Core (vodka.exe)',
    shortLabel: 'vodka.exe',
    ext: 'exe',
    help: 'Path to vodka.exe',
  },
  {
    key: 'dataDir',
    label: 'Data Directory',
    shortLabel: 'Data',
    help: 'Saves and settings.ini',
  },
  {
    key: 'cacheDir',
    label: 'Shader Cache Directory',
    shortLabel: 'Cache',
    help: 'Compiled shaders and pipeline cache',
  },
  {
    key: 'bindings',
    label: 'Mouse & Keyboard Bindings',
    shortLabel: 'Bindings',
    optional: true,
    ext: 'ini',
    help: 'Optional custom bindings.ini file',
  },
  {
    key: 'shaderReplace',
    label: 'Shader Replacements Folder',
    shortLabel: 'Shaders',
    optional: true,
    advanced: true,
    help: 'Leave blank to use bundled shader-replace/',
  },
]

export type LaunchControlType = 'segmented' | 'select' | 'toggle' | 'integer' | 'decimal' | 'dll'

export interface LaunchFieldMeta {
  key: keyof LaunchOptions
  label: string
  description: string
  control: LaunchControlType
  choices?: [string, string][]
  placeholder?: string
  unit?: string
  min?: number
  max?: number
}

const pairChoices = (...values: string[]): [string, string][] => values.map(v => [v, v])

export const launchFields: LaunchFieldMeta[] = [
  {
    key: 'console',
    label: 'Console Profile',
    description: 'Series S uses less video memory. Series X shows more detail.',
    control: 'segmented',
    choices: [
      ['series-s', 'Series S'],
      ['series-x', 'Series X'],
    ],
  },
  {
    key: 'useMfgUnlocker',
    label: 'Frame generation unlocker',
    description: 'Enables DLSS frame generation on RTX 20, 30 and 40 series cards.',
    control: 'toggle',
  },
  {
    key: 'gameMonitor',
    label: 'Monitor',
    description: 'The monitor the game opens on. In borderless fullscreen it fills that monitor.',
    control: 'select',
    choices: [['', 'Main monitor']],
  },
  {
    key: 'perfOverlay',
    label: 'Performance Overlay',
    description: 'Press F9 to show FPS, frame time and video memory use.',
    control: 'toggle',
  },
  {
    key: 'hidePipelineBanner',
    label: 'Hide compilation progress',
    description: 'Hides the progress bar. Compilation continues in the background.',
    control: 'toggle',
  },
  {
    key: 'dsInput',
    label: 'PlayStation input',
    description: 'Auto keeps your input overrides. Try SDL if your controller does not respond.',
    control: 'select',
    choices: [
      ['auto', 'Auto'],
      ['native', 'Native input'],
      ['sdl', 'SDL'],
    ],
  },
  {
    key: 'dsTriggers',
    label: 'DualSense Adaptive Triggers',
    description: 'Feel resistance in the L2 and R2 triggers.',
    control: 'toggle',
  },
  {
    key: 'dsTriggerStrength',
    label: 'Trigger Strength',
    description: 'Adjusts trigger resistance.',
    control: 'select',
    choices: [
      ['strong', 'Strong (PS5)'],
      ['medium', 'Medium'],
      ['weak', 'Weak'],
      ['off', 'Off'],
    ],
  },
  {
    key: 'dsLightbar',
    label: 'Light Bar',
    description: 'Dynamic changes color with the game.',
    control: 'select',
    choices: [
      ['dynamic', 'Dynamic (game)'],
      ['off', 'Off'],
      ['blue', 'Blue'],
      ['red', 'Red'],
      ['amber', 'Amber'],
      ['magenta', 'Magenta'],
      ['white', 'White'],
    ],
  },
  {
    key: 'dsHaptics',
    label: 'DualSense Haptics (USB)',
    description: 'Connect by USB for detailed vibration effects.',
    control: 'toggle',
  },
  {
    key: 'xboxAccurateVibration',
    label: 'Accurate Xbox Vibration',
    description: "Off: the game's usual rumble in the two grip motors, as before Shiraz 1.7. On: the game's trigger rumble and car feedback (braking, wheel spin, shifts, crashes) in the trigger motors too. Needs one Xbox pad on USB or the Xbox wireless adapter. Pads without trigger motors only feel the usual rumble.",
    control: 'toggle',
  },
  {
    key: 'xboxTriggerStrength',
    label: 'Trigger Rumble Strength',
    description: 'How strongly the trigger motors run.',
    control: 'select',
    choices: [
      ['100', '100%'],
      ['75', '75%'],
      ['50', '50%'],
      ['25', '25%'],
    ],
  },
  {
    key: 'xboxCarFeedback',
    label: 'Car Feedback in Triggers',
    description: 'Braking, ABS, wheel spin, drifts, gear shifts and crashes felt in the triggers while driving.',
    control: 'toggle',
  },
  {
    key: 'xboxRumbleBraking',
    label: 'Braking and ABS',
    description: 'Left trigger hums while braking and pulses under hard braking.',
    control: 'toggle',
  },
  {
    key: 'xboxRumbleTraction',
    label: 'Wheel Spin and Drifts',
    description: 'Right trigger rumbles when the wheels spin or the car slides.',
    control: 'toggle',
  },
  {
    key: 'xboxRumbleShifts',
    label: 'Gear Shifts',
    description: 'A short pulse in the right trigger at each upshift.',
    control: 'toggle',
  },
  {
    key: 'xboxRumbleDamage',
    label: 'Engine Damage',
    description: 'Right trigger shakes when the engine is badly damaged.',
    control: 'toggle',
  },
  {
    key: 'xboxRumbleCrashes',
    label: 'Crashes',
    description: 'Both triggers pulse on impacts.',
    control: 'toggle',
  },
  {
    key: 'xboxRumbleLandings',
    label: 'Landings',
    description: 'Both triggers pulse when the car lands from a jump.',
    control: 'toggle',
  },
  {
    key: 'ultrawide',
    label: 'Ultrawide',
    description: 'Fits the game and menus to a wide screen.',
    control: 'toggle',
  },
  {
    key: 'allowTearing',
    label: 'Allow tearing',
    description: 'Reduces input delay. Turn off if you see horizontal lines.',
    control: 'toggle',
  },
  {
    key: 'vsync',
    label: 'VSync',
    description: 'Prevents screen tearing but can add input delay.',
    control: 'toggle',
  },
  {
    key: 'gameLanguage',
    label: 'Game Language',
    description: 'Changes game text and subtitles.',
    control: 'select',
    choices: [
      ['auto', 'System Default'],
      ['en-US', 'English'],
      ['fr-FR', 'Français'],
      ['de-DE', 'Deutsch'],
      ['it-IT', 'Italiano'],
      ['es-ES', 'Español (España)'],
      ['es-MX', 'Español (Latinoamérica)'],
      ['pt-BR', 'Português (Brasil)'],
      ['pt-PT', 'Português (Portugal)'],
      ['ru-RU', 'Русский'],
      ['pl-PL', 'Polski'],
      ['ko-KR', '한국어'],
      ['zh-CN', '简体中文'],
      ['zh-TW', '繁體中文'],
    ],
  },
  {
    key: 'minimizeWhilePlaying',
    label: 'Minimize Launcher While Playing',
    description: 'Off: the launcher stays where it is when the game starts. On: it minimizes and comes back when you quit.',
    control: 'toggle',
  },
  {
    key: 'skipIntro',
    label: 'Skip Intro Movies',
    description: 'Skips the startup logos.',
    control: 'toggle',
  },
  {
    key: 'weatherFix',
    label: 'Dynamic Weather Fix (Experimental)',
    description: 'Try this if the weather stops changing.',
    control: 'toggle',
  },
  {
    key: 'rainFix',
    label: 'Rain Fix (Experimental)',
    description: 'Restores missing rain in free roam on build 1.0.2.1. Missions and cutscenes keep their own weather.',
    control: 'toggle',
  },
  {
    key: 'asyncCompute',
    label: 'Async Compute Queue',
    description: 'Can improve smoothness. Turn off if your graphics driver crashes.',
    control: 'toggle',
  },
  {
    key: 'prepareMode',
    label: 'Shader preparation',
    description: 'Full prepares the most before play. Balanced uses your play history. Fast saves time but may cause more stutter in new areas.',
    control: 'select',
    choices: [['full', 'Full'], ['balanced', 'Balanced'], ['fast', 'Fast']],
  },
  {
    key: 'gpuCrashDiagnostics',
    label: 'GPU crash details',
    description: 'Save extra details in launcher.log after a GPU crash. May reduce performance.',
    control: 'toggle',
  },
  {
    key: 'quickStart',
    label: 'Quick Start',
    description: 'Starts the game after 30 seconds of loading and builds the remaining shaders while you play. Objects can pop in at first.',
    control: 'toggle',
  },
  {
    key: 'driverCompiles',
    label: 'Shader compiles at once',
    description: 'How many new shaders the graphics driver builds at the same time. Fewer finishes each one sooner, so the shaders a scene needs show up faster. 4 is the default.',
    control: 'select',
    choices: [['2', '2'], ['4', '4'], ['8', '8'], ['0', 'No limit']],
  },
  {
    key: 'askEarly',
    label: 'Build on-screen shaders first',
    description: 'When the game stops to wait for a shader, builds the other shaders that frame needs at the same time, ahead of the background ones. These skip the limit above.',
    control: 'toggle',
  },
  {
    key: 'adaptiveWorkers',
    label: 'Use spare CPU for shaders',
    description: 'Adds shader threads while the CPU has room, during play too.',
    control: 'toggle',
  },
  {
    key: 'thinThreads',
    label: 'Command translation threads',
    description: 'Threads that turn the game\'s GPU commands into PC ones. Auto uses half your CPU threads, 6 on a 6-core CPU. 4 measured faster on 6-core CPUs in DarlingLucia.',
    control: 'select',
    choices: [['auto', 'Auto'], ['4', '4'], ['6', '6'], ['8', '8']],
  },
  {
    key: 'useSpareRam',
    label: 'Use spare RAM',
    description: 'For PCs with 24 GB or more. Keeps the driver shader cache, built shaders and loaded data in memory instead of freeing them. Does not rebuild the shaders.',
    control: 'toggle',
  },
  {
    key: 'waitWorldShaders',
    label: 'Wait for world shaders',
    description: 'Objects whose shaders are not built yet wait for them instead of being skipped. Nothing is missing, but expect more pauses on a cold cache.',
    control: 'toggle',
  },
  {
    key: 'hardwareRt',
    label: 'Hardware ray tracing',
    description: "Uses the card's ray tracing hardware (DXR 1.1: RTX cards, Radeon RX 6000 and newer, Intel Arc). Off uses Shiraz's no-RT lighting instead. Turning it on or off rebuilds the shaders once.",
    control: 'toggle',
  },
  {
    key: 'benchmark',
    label: 'Benchmark mode',
    description: 'For testers who send runs to Activity.wtf. Every shader is waited for and nothing is skipped or cut short, frame generation is off, and the log gets a benchmark receipt every 15 seconds. Hardware ray tracing stays on; a card without DXR 1.1 cannot pass the ray tracing check, and the receipt says so. Loads and plays slower. Turning it on or off rebuilds the shaders once. The run is locked to the declared Series S or Series X preset of the console you pick; picture settings, memory budgets and mods are not used.',
    control: 'toggle',
  },
  {
    key: 'zeroDiscarded',
    label: 'Clear discarded textures',
    description: 'Gives reused textures a clean start, as the console does. Turn off only to test lighting flicker.',
    control: 'toggle',
  },
  {
    key: 'maxFps',
    label: 'Max FPS',
    description: 'Trades picture for speed: the game\'s own lower settings for draw distance, people and cars, render size, shadows, fog and particles. Things look plainer and softer while it is on, except in cutscenes, which keep the game\'s own draw distance. Lighting, the focus fix and the phone stay as they are. Takes effect at the next start.',
    control: 'toggle',
  },
  {
    key: 'longSessionFixes',
    label: 'Long session fixes (testing)',
    description: 'Fixes for the slowdown over a long session, together: textures far from the camera leave the card first, small textures stop taking memory the game never gives back, buffer copies are made before the draw that needs them, and spare copies of depth textures are made only when the game uses them. Meant to leave the picture as it is. Off by default while they are tested. Takes effect at the next start.',
    control: 'toggle',
  },
  {
    key: 'firstWorldWait',
    label: 'Wait for the world to load (testing)',
    description: 'For the first load after starting: the game waits until the disk has caught up, up to 15 seconds, before you are put in the world. Meant for starting on top of your own car. Off by default while it is tested. Takes effect at the next start.',
    control: 'toggle',
  },
  {
    key: 'reverseRebar',
    label: 'Reverse ReBAR',
    description: 'For a card with little video memory: when it is nearly full, textures and copies of game memory are kept in the PC\'s memory instead, so the card stays under its limit. Leave it off if your card has room.',
    control: 'toggle',
  },
  {
    key: 'hideNotResponding',
    label: 'Hide "Not responding"',
    description: 'Stops Windows covering the game with a "Not responding" window while a shader is built. The game can still pause.',
    control: 'toggle',
  },
  {
    key: 'submitAhead',
    label: 'Submit ahead (Experimental)',
    description: 'Sends GPU work from a thread of its own. Can help a busy CPU. Turn off if the game crashes.',
    control: 'toggle',
  },
  {
    key: 'fineTimer',
    label: 'Fine timer',
    description: 'Asks Windows for a 0.5 ms timer so short waits end on time.',
    control: 'toggle',
  },
  {
    key: 'patchWaits',
    label: 'Intel wait fix',
    description: 'On Intel CPUs, rewrites the game\'s AMD-only wait loops once instead of catching every pass. Less CPU time. From LarpCity. Does not rebuild the shaders.',
    control: 'toggle',
  },
  {
    key: 'lazyPipelines',
    label: 'Lazy Pipeline Compilation',
    description: 'Loads faster but new areas may stutter the first time.',
    control: 'toggle',
  },
  {
    key: 'subrenderWorkers',
    label: 'Rendering threads',
    description: 'Choose Auto to match your CPU or select 5 to 8 rendering threads.',
    control: 'select',
    choices: [['0', 'Auto'], ...pairChoices('5', '6', '7', '8')],
  },
  {
    key: 'dlssPreset',
    label: 'DLSS model preset',
    description: 'Changes how DLSS rebuilds the image. Leave on Auto if unsure.',
    control: 'select',
    choices: [['default', 'Default (K)'], ...pairChoices('M', 'L', 'K', 'J', 'E', 'D', 'C', 'B', 'A')],
  },
  {
    key: 'dlssInt8',
    label: 'DLSS INT8 Acceleration (RTX 20/30)',
    description: 'Speeds up DLSS on RTX 20 and 30 series cards. Replaces the frame generation unlocker when active.',
    control: 'select',
    choices: [
      ['off', 'Off (Stock FP16)'],
      ['auto-precision', 'Auto · Precision (INT8)'],
      ['auto-performance', 'Auto · Performance (INT8 2:4)'],
      ['m-int8', 'Preset M · Precision (INT8)'],
      ['m-perf', 'Preset M · Performance (INT8 2:4)'],
      ['l-int8', 'Preset L · Precision (INT8)'],
      ['l-perf', 'Preset L · Performance (INT8 2:4)'],
    ],
  },
  {
    key: 'mipBias',
    label: 'Texture Mip Bias',
    description: 'Lower values sharpen textures but may cause shimmer.',
    control: 'decimal',
    placeholder: 'Auto',
  },
  {
    key: 'streamBudget',
    label: 'Stream Budget',
    description: 'Memory for loading textures and objects.',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'cardBudget',
    label: 'Video memory limit',
    description: 'Limits how much video memory the game can use.',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'keptMipsMb',
    label: 'Texture cache',
    description: 'Keeps textures in video memory to reduce reloading. Leave blank for Auto.',
    control: 'integer',
    min: 1,
    placeholder: 'Auto',
    unit: 'MiB',
  },
  {
    key: 'dstorageCacheGb',
    label: 'DirectStorage Cache Cap',
    description: 'Disk space for recently loaded game data.',
    control: 'integer',
    min: 0,
    placeholder: '256',
    unit: 'GB',
  },
  {
    key: 'mfgUnlocker',
    label: 'Custom MFG-Unlocker DLL',
    description: 'Leave blank to use the built-in file.',
    control: 'dll',
  },
  {
    key: 'ultimateEdition',
    label: 'Ultimate Edition',
    description: 'Enable if you own this edition.',
    control: 'toggle',
  },
  {
    key: 'viceCityPack',
    label: 'Vice City Pack',
    description: 'Enable if you own this pack.',
    control: 'toggle',
  },
]

export const settingsTabs: { id: SettingsTab; label: string }[] = [
  { id: 'graphics', label: 'Graphics' },
  { id: 'upscaling', label: 'Upscaling & Frame Gen' },
  { id: 'keybinds', label: 'Controls' },
  { id: 'game', label: 'Game & Paths' },
  { id: 'advanced', label: 'Advanced' },
]

export interface KeybindActionMeta {
  key: string
  label: string
  pad: string
  description: string
}

export interface KeybindGroupMeta {
  title: string
  collapsible?: boolean
  actions: KeybindActionMeta[]
}

export const sprintModeOptions: SegmentedOption[] = [
  { value: 'tap', label: 'Tap A' },
  { value: 'holda', label: 'Hold A' },
  { value: 'click', label: 'Click LS' },
  { value: 'hold', label: 'Hold LS' },
]

export const promptStyleOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (PC)' },
  { value: 'keys', label: 'PC Keys' },
  { value: 'xbox', label: 'Xbox' },
  { value: 'playstation', label: 'PlayStation' },
]

export const autoCenterOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (1.5s)' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'Stock' },
]

// This changes how on-foot bindings are interpreted. It has no key capture.
export const autoPadLayoutControl = {
  key: 'autoPadLayout',
  label: 'Automatic controller layout',
  description: 'Match on-foot keyboard controls to the in-game controller layout. Turn off to use your button bindings directly.',
} as const

export const keybindGroups: KeybindGroupMeta[] = [
  {
    title: 'Native PC Actions',
    actions: [
      { key: 'Headlights', label: 'Headlights', pad: 'Native action', description: 'Toggles vehicle headlights without ducking (H by default).' },
      { key: 'QuickThrow', label: 'Quick Throw / Detonate', pad: 'Native action', description: 'Throws equipped throwable while aiming and detonates explosives (G by default).' },
      { key: 'SwitchShoulder', label: 'Swap Camera Shoulder', pad: 'Native action', description: 'Swaps left/right aiming shoulder without jumping (X by default).' },
      { key: 'Dive', label: 'Dive Underwater', pad: 'Native action', description: 'Dives underwater while swimming (Ctrl by default).' },
      { key: 'VehicleAim', label: 'Drive-By Aim', pad: 'Native action', description: 'Aims from cars and boats without braking or opening the Weapon Wheel (RMB by default).' },
      { key: 'Focus', label: 'Focus / Special Ability', pad: 'LS+RS', description: 'Single-button Focus / Special trigger (CapsLock or Mouse4 by default).' },
    ],
  },
  {
    title: 'Vehicles & Aircraft',
    actions: [
      { key: 'Horn', label: 'Horn', pad: 'LS', description: 'Sound the horn while driving.' },
      { key: 'Handbrake', label: 'Handbrake', pad: 'Car A', description: 'Car handbrake while driving; Space stays Jump on foot and boats.' },
      { key: 'AircraftYawLeft', label: 'Aircraft Yaw Left', pad: 'Air X', description: 'Rudder yaw left while flying planes, helicopters, or blimps (Q by default).' },
      { key: 'AircraftYawRight', label: 'Aircraft Yaw Right', pad: 'Air B', description: 'Rudder yaw right while flying planes, helicopters, or blimps (E by default).' },
      { key: 'AircraftPitchForward', label: 'Aircraft Pitch Forward', pad: 'LS Up', description: 'Lower the nose. Bind both pitch directions to use forward/back for throttle.' },
      { key: 'AircraftPitchBack', label: 'Aircraft Pitch Back', pad: 'LS Down', description: 'Raise the nose. Clear either pitch direction to restore forward/back for pitch.' },
      { key: 'AircraftGear', label: 'Aircraft Landing Gear', pad: 'LS', description: 'Toggle landing gear while piloting. This key takes priority over Quick Throw.' },
    ],
  },
  {
    title: 'Movement & Sprint',
    actions: [
      { key: 'MoveUp', label: 'Move Forward / Accelerate', pad: 'LS Up', description: 'Walk, run, or accelerate vehicles forward.' },
      { key: 'MoveDown', label: 'Move Backward / Brake', pad: 'LS Down', description: 'Walk backward or brake/reverse vehicles.' },
      { key: 'MoveLeft', label: 'Move Left / Steer Left', pad: 'LS Left', description: 'Strafe or steer left.' },
      { key: 'MoveRight', label: 'Move Right / Steer Right', pad: 'LS Right', description: 'Strafe or steer right.' },
      { key: 'Sprint', label: 'Auto-Sprint Key (Optional)', pad: 'Sprint', description: 'Extra key for automatic sprinting.' },
    ],
  },
  {
    title: 'Combat & Actions',
    actions: [
      { key: 'RT', label: 'Fire / Attack', pad: 'RT', description: 'Fire or increase throttle. Hold O for 50% in detected trigger minigames. Elsewhere (including single-axis throttle or missed prompts), also hold RightStickMouse (default Alt). With O held, use top-row 9/0 for less/more pressure. Release digits to maintain pressure, O to reset. Bound keys keep their actions.' },
      { key: 'LT', label: 'Aim / Brake', pad: 'LT', description: 'Aim or brake. Hold U for 50% in detected trigger minigames. Elsewhere (including single-axis throttle or missed prompts), also hold RightStickMouse (default Alt). With U held, use top-row 7/8 for less/more pressure. Release digits to maintain pressure, U to reset. Bound keys keep their actions.' },
      { key: 'A', label: 'Run / Sprint / Confirm', pad: 'A', description: 'Shift sprints. Enter confirms menus.' },
      { key: 'B', label: 'Reload / Cancel / Melee', pad: 'B', description: 'Reload weapon, melee, or go back in menus.' },
      { key: 'X', label: 'Jump / Climb / Boat Jump', pad: 'X', description: 'Jump, climb, boat jump, or Cinematic Auto Drive.' },
      { key: 'Y', label: 'Enter / Exit Vehicle', pad: 'Y', description: 'Enter, hijack, or exit vehicles.' },
      { key: 'LB', label: 'Weapon Wheel', pad: 'LB', description: 'Hold Tab for Weapon Wheel (mouse selects; scroll cycles items).' },
      { key: 'RB', label: 'Cover / Car Fire', pad: 'RB', description: 'Take cover on foot or fire from vehicles.' },
      { key: 'LS', label: 'Crouch / Gear', pad: 'LS', description: 'Ctrl and Shift only lean while driving.' },
      { key: 'RS', label: 'Look Behind', pad: 'RS', description: 'Look behind on foot and in vehicles (C or Middle Click).' },
    ],
  },
  {
    title: 'Menus & D-Pad',
    actions: [
      { key: 'Menu', label: 'Pause Menu', pad: 'Menu', description: 'Opens the game pause menu and map.' },
      { key: 'View', label: 'Map / View', pad: 'View', description: 'Sends the View button to open the map. For Quick Navigation, hold D-Pad Down and press Space to cycle cameras. Press F7 for first-person view.' },
      { key: 'DpadUp', label: 'D-Pad Up / Phone', pad: 'D-Up', description: 'Opens phone / navigates up.' },
      { key: 'DpadDown', label: 'D-Pad Down', pad: 'D-Down', description: 'Hold for Quick Navigation. Press Space while holding to cycle cameras.' },
      { key: 'DpadLeft', label: 'D-Pad Left', pad: 'D-Left', description: 'Left contextual action / radio.' },
      { key: 'DpadRight', label: 'Interact / D-Pad Right', pad: 'D-Right', description: 'Context interact, partner menu, and headlights fallback (E or Right).' },
    ],
  },
  {
    title: 'Minigame Right-Stick Controls',
    collapsible: true,
    actions: [
      { key: 'RightStickMouse', label: 'Hold for Mouse Right-Stick', pad: '360° RS', description: 'Hold Alt to steer the 360° Right Stick with mouse during hotwiring, lockpicking, or fishing (auto-activates in detected minigames).' },
      { key: 'LookUp', label: 'Right Stick Up', pad: 'RS Up', description: 'Keyboard Right Stick up fallback (I by default).' },
      { key: 'LookDown', label: 'Right Stick Down', pad: 'RS Down', description: 'Keyboard Right Stick down fallback (K by default).' },
      { key: 'LookLeft', label: 'Right Stick Left', pad: 'RS Left', description: 'Keyboard Right Stick left fallback (J by default).' },
      { key: 'LookRight', label: 'Right Stick Right', pad: 'RS Right', description: 'Keyboard Right Stick right fallback (L by default).' },
    ],
  },
]

/** Player-facing primary Graphics tab fields (in clean player priority order). */
export const graphicsTabFields: string[] = [
  'console',
  'display_mode',
  'gameMonitor',
  'hdr',
  'resolution',
  'ultrawide',
  'allowTearing',
  'vsync',
  'frame_rate',
  'texture_detail',
  'gamma',
  'exposure',
  'first_person',
  'first_person_fov',
  'perfOverlay',
  'panel_scale',
  'hidePipelineBanner',
]

/** DualSense options shown on the Controls page. */
export const dualsenseFields: string[] = ['dsInput', 'dsTriggers', 'dsTriggerStrength', 'dsLightbar', 'dsHaptics']

/** Xbox impulse trigger options (from Darner) shown on the Controls page. */
export const xboxFields: string[] = [
  'xboxAccurateVibration',
  'xboxTriggerStrength',
  'xboxCarFeedback',
  'xboxRumbleBraking',
  'xboxRumbleTraction',
  'xboxRumbleShifts',
  'xboxRumbleDamage',
  'xboxRumbleCrashes',
  'xboxRumbleLandings',
]

/** Post-processing & screen effect toggles shown under Graphics. */
export const postfxFields: string[] = [
  'motion_blur',
  'depth_of_field',
  'vignette',
  'aim_vignette',
  'dark_edges',
  'heat_haze',
]

/** World detail & population: lower to cut CPU load in the city (applied live). */
export const worldFields: string[] = ['draw_scale', 'crowd_density', 'traffic_density']

/** Dedicated Upscaling & Frame Gen tab fields. */
export const upscalingTabFields: string[] = [
  'upscaler',
  'upscaler_mode',
  'upscaler_sharpening',
  'frame_generation',
  'frame_generator',
  'reflex',
]

/** Game & everyday paths tab (launch preference + core user directories). */
export const gameTabLaunchFields: string[] = ['gameLanguage', 'minimizeWhilePlaying', 'skipIntro', 'weatherFix', 'rainFix']
export const gameTabPathKeys: (keyof Paths)[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings']

/** One group of the Advanced tab: its title and its rows, in order. */
export interface AdvancedSection {
  title: string
  keys: string[]
  /** Shown folded, with this line under its title (open while filtering). */
  folded?: string
  /** Also shows the shader replacements folder row. */
  shaderFolder?: boolean
}

/**
 * Shiraz 3.1: the Advanced tab by what each row is for (it was Performance, Shiraz and
 * Overrides, 35 rows open at once). Every row of 3.0 is still here, with the same key,
 * saved value and default; rows for testers and for finding faults are folded away.
 * No DLSS preset, INT8, sharpener, Ray Reconstruction or MFG rows.
 */
export const advancedSections: AdvancedSection[] = [
  {
    title: 'Speed & picture',
    keys: [
      'maxFps',
      'longSessionFixes',
      'reverseRebar',
      'asyncCompute',
      'mipBias',
      'taa',
      'scaling_mode',
      'sync_interval',
      'motion_blur_limit',
      'motion_blur_scale',
    ],
  },
  {
    title: 'Startup & shaders',
    keys: [
      'quickStart',
      'firstWorldWait',
      'prepareMode',
      'lazyPipelines',
      'waitWorldShaders',
      'driverCompiles',
      'askEarly',
      'adaptiveWorkers',
      'hideNotResponding',
    ],
  },
  {
    title: 'Memory & streaming',
    keys: ['useSpareRam', 'streamBudget', 'cardBudget', 'keptMipsMb', 'dstorageCacheGb'],
  },
  {
    title: 'Testing & troubleshooting',
    folded: 'For testers and for finding faults: most players never need these',
    shaderFolder: true,
    keys: [
      'benchmark',
      'gpuCrashDiagnostics',
      'zeroDiscarded',
      'submitAhead',
      'fineTimer',
      'patchWaits',
      'thinThreads',
      'subrenderWorkers',
      'hardwareRt',
      'ultimateEdition',
      'viceCityPack',
    ],
  },
]

/** Every row of the Advanced tab's groups (its reset, and tests). */
export const advancedEngineFields: string[] = advancedSections.flatMap(section => section.keys)

/** Friendly player-facing description overrides for common settings.ini fields. */
export const friendlyDescriptions: Record<string, string> = {
  display_mode: 'Press Alt+Enter to switch between windowed and borderless.',
  hdr: 'Turn on HDR in Windows first. Restart the game to apply.',
  resolution: 'Higher resolutions look sharper and use more video memory.',
  frame_rate: 'Limits FPS for steadier motion.',
  upscaler: 'Boosts FPS by rendering fewer pixels.',
  upscaler_mode: 'Choose Quality for detail, Performance for speed or DLAA for native resolution.',
  ray_reconstruction: 'Uses DLSS to reduce noise in reflections and lighting.',
  upscaler_sharpening: 'Adjusts edge sharpness after upscaling.',
  upscaler_sharpener: 'RCAS reduces halos. CAS brings out fine detail.',
  frame_generation: 'Adds extra frames for smoother motion.',
  frame_generator: 'FSR and Optical flow work on most GPUs.',
  reflex: 'Reduces the delay between input and what you see.',
  texture_detail: 'Lower this if you run out of video memory.',
  motion_blur: 'Blurs movement to make it look smoother.',
  depth_of_field: 'Blurs objects outside the focus area.',
  vignette: 'Darkens the corners of the screen.',
  aim_vignette: 'Darkens corners when aiming or driving fast.',
  dark_edges: 'Turn back on if you see blocky edges.',
  heat_haze: 'Adds a shimmer above hot surfaces.',
  draw_scale: 'Lower this to show fewer distant objects and improve FPS.',
  crowd_density: 'Fewer pedestrians can improve FPS in busy areas.',
  traffic_density: 'Fewer vehicles can improve FPS in busy areas.',
  panel_scale: 'Size of the F9 performance overlay. Smaller covers less of the HUD.',
  gamma: 'Adjusts brightness in shadows and midtones.',
  exposure: 'Brightens or darkens dark rooms. 0 is off. Menus and HUD stay the same.',
  scaling_mode: 'Sets the render resolution when upscaling is off.',
  taa: 'Smooths jagged edges over several frames.',
  motion_blur_limit: 'Limits how far moving objects blur.',
  motion_blur_scale: 'Adjusts the strength of motion blur.',
  sync_interval: 'How many screen refreshes each frame stays visible.',
}

export interface SegmentedOption {
  value: string
  label: string
  matches?: string[]
  disabled?: boolean
  title?: string
}

// These two settings already present "default" and "off" as one position.
// Keep their distinct write values. Other off/on definitions also expose Auto.
export const titleSwitchOff: Partial<Record<string, string>> = {
  hdr: 'default',
  first_person: 'off',
  ray_reconstruction: 'off',
}

export const automaticSwitchOptions: SegmentedOption[] = [
  { value: 'default', label: 'Auto' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'On' },
]

export const segmentedTitleControls: Record<string, SegmentedOption[]> = {
  display_mode: [
    { value: 'default', label: 'Borderless', matches: ['default', 'borderless'] },
    { value: 'windowed', label: 'Windowed' },
  ],
  frame_rate: [
    { value: 'default', label: 'Auto' },
    { value: '20', label: '20' },
    { value: '30', label: '30' },
    { value: '40', label: '40' },
    { value: '60', label: '60' },
  ],
  upscaler: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Game Default (TAAU)' },
    { value: 'fsr', label: 'FSR' },
    { value: 'xess', label: 'XeSS' },
  ],
  upscaler_sharpener: [
    { value: 'default', label: 'RCAS', matches: ['default', 'rcas'] },
    { value: 'cas', label: 'CAS' },
  ],
  frame_generation: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: '2x', label: '2×' },
    { value: '3x', label: '3×' },
    { value: '4x', label: '4×' },
  ],
  frame_generator: [
    { value: 'default', label: 'Auto' },
    { value: 'fsr', label: 'FSR' },
    { value: 'xess', label: 'XeSS' },
    { value: 'flow', label: 'Optical flow', matches: ['flow', 'neural'] },
    // Neural (Open-Frame-Gen) was removed in Shiraz 1.7.0: it hung a GTX 1650.
    { value: 'ditto', label: 'DittoSR' },
  ],
  reflex: [
    { value: 'default', label: 'Auto' },
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On' },
    { value: 'boost', label: 'Boost' },
  ],
  texture_detail: [
    { value: 'default', label: 'Full', matches: ['default', 'full'] },
    { value: '1 level down', label: '−1 Level' },
    { value: '2 levels down', label: '−2 Levels' },
  ],
  taa: [
    { value: 'default', label: 'Auto' },
    { value: '0', label: 'Off (0)' },
    { value: '1', label: '1' },
    { value: '2', label: '2' },
  ],
  motion_blur: automaticSwitchOptions,
}

export function isBinarySwitchDef(def: Definition): boolean {
  return def.choices.length === 2 && def.choices[0] === 'off' && def.choices[1] === 'on'
}

export function advancedGroup({ key }: Definition): string {
  if (key.includes('shadow') || key.startsWith('rt_') || key === 'bvh_quality') return 'Shadows & Ray Tracing'
  if (
    /(lighting|illumination|transmission|subsurface|volumetrics|lens_flares|timecycle)/.test(key) &&
    !key.startsWith('water_')
  ) {
    return 'Lighting & Global Illumination'
  }
  if (/(water|mirror|reflection|ssro)/.test(key)) return 'Water & Reflections'
  if (key.startsWith('vehicle_') || key.startsWith('ped_')) return 'World, Vehicles & Peds'
  if (/(lod|texture|tex_|mip|cull|imposter)/.test(key) && !key.startsWith('weapon_')) return 'LOD & Streaming'
  return 'World, Vehicles & Peds'
}

export const advancedGroups = [
  'Shadows & Ray Tracing',
  'Lighting & Global Illumination',
  'Water & Reflections',
  'LOD & Streaming',
  'World, Vehicles & Peds',
]

export const runtimeHighlights: Record<string, string> = {
  agility: 'Core D3D12',
  sdl: 'Window & Input',
  dlss: 'RTX Upscaling',
  'dlss-rr': 'RTX Ray Reconstruction',
  'dlss-int8': 'RTX 20/30 INT8 Acceleration',
  fsr: 'Universal FSR',
  xess: 'Intel XeSS SR + FG',
  streamline: 'DLSS Frame Gen + Reflex',
  mfg: 'RTX 20/30/40 DLSS FG Unlocker',
}

/* Crisp 1.5px stroke monochrome SVG icons (100% inline, CSP 'self' compliant) */
export const icons = {
  mods: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 5.5h2.2a1.4 1.4 0 1 1 2.6 0H10v2.3a1.4 1.4 0 1 1 0 2.6V13H3V5.5Z"/></svg>`,
  setup: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.8 13.2 4v3.6c0 3.1-2.2 5.6-5.2 6.6-3-1-5.2-3.5-5.2-6.6V4L8 1.8Z"/><path d="m5.6 8 1.7 1.7 3.2-3.4"/></svg>`,
  brand: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7.5 7.5 12 16.5l4.5-9" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  play: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M4.2 2.8a.6.6 0 0 1 .9-.52l8.1 4.8a.6.6 0 0 1 0 1.04l-8.1 4.8a.6.6 0 0 1-.9-.52V2.8Z"/></svg>`,
  stop: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1.2"/></svg>`,
  shaders: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2 13.5 5.4v5.2L8 13.8 2.5 10.6V5.4L8 2.2Z"/><path d="M2.5 5.4 8 8.6l5.5-3.2M8 8.6v5.2"/></svg>`,
  settings: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M2.5 4.2h11M2.5 8h11M2.5 11.8h11"/><circle cx="5.5" cy="4.2" r="1.5" fill="var(--bg-elevated)"/><circle cx="10.5" cy="8" r="1.5" fill="var(--bg-elevated)"/><circle cx="6.8" cy="11.8" r="1.5" fill="var(--bg-elevated)"/></svg>`,
  runtimes: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13.5 5 8 8 2.5 5 8 2Z"/><path d="M2.5 8 8 11l5.5-3"/><path d="M2.5 11 8 14l5.5-3"/></svg>`,
  console: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="2.5" width="12" height="11" rx="1.8"/><path d="M4.8 6.4 7 8.4l-2.2 2M8.4 10.4h2.8"/></svg>`,
  palette: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 2.2a5.8 5.8 0 0 1 0 11.6V2.2Z" fill="currentColor"/></svg>`,
  search: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="7.2" cy="7.2" r="4.5"/><path d="m10.8 10.8 2.8 2.8"/></svg>`,
  revert: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5.5H10a3.5 3.5 0 1 1 0 7H6.5"/><path d="M6.2 3.2 3.8 5.5l2.4 2.3"/></svg>`,
  folder: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 4.2A1.2 1.2 0 0 1 3.2 3h3l1.3 1.5h5.3A1.2 1.2 0 0 1 14 5.7v6.1a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 11.8V4.2Z"/></svg>`,
  copy: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5V3.7A1.2 1.2 0 0 0 9.3 2.5H3.7a1.2 1.2 0 0 0-1.2 1.2v5.6a1.2 1.2 0 0 0 1.2 1.2h1.8"/></svg>`,
  check: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3.5 8.4 3 3 6-6.4"/></svg>`,
  shieldCheck: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13 4v4c0 3.1-2.1 5.1-5 6-2.9-.9-5-2.9-5-6V4l5-2Z"/><path d="m5.8 8.1 1.5 1.5 3.1-3.3"/></svg>`,
  chevron: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4.5 6.2 3.5 3.6 3.5-3.6"/></svg>`,
  close: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="m4.2 4.2 7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  spark: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2v11.6M2.2 8h11.6M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  refresh: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.3-3.4L13 6"/><path d="M13 2.8V6H9.8"/></svg>`,
  download: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.5v7.8M5 7.5 8 10.6l3-3.1M3 13h10"/></svg>`,
  upload: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 10.5V2.7M5 5.6 8 2.5l3 3.1M3 13h10"/></svg>`,
  info: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 7.3v3.5"/><circle cx="8" cy="5.1" r=".6" fill="currentColor" stroke="none"/></svg>`,
  arrowRight: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 8h9M8.8 4.2 12.5 8l-3.7 3.8"/></svg>`,
  chat: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1.8 3.6A1.4 1.4 0 0 1 3.2 2.2h6.2a1.4 1.4 0 0 1 1.4 1.4v3.8a1.4 1.4 0 0 1-1.4 1.4H5.6L3.2 10.6V8.8A1.4 1.4 0 0 1 1.8 7.4V3.6Z"/><path d="M12.6 5.6h.2a1.4 1.4 0 0 1 1.4 1.4v3.6a1.4 1.4 0 0 1-1.4 1.4v1.8l-2.4-1.8H7.8a1.4 1.4 0 0 1-1.3-.9"/></svg>`,
  kofi: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.2 4.4h9v5.2a3 3 0 0 1-3 3h-3a3 3 0 0 1-3-3V4.4Z"/><path d="M11.2 5.6h.9a1.9 1.9 0 0 1 0 3.8h-1"/><path d="M6.7 10.2S4.6 9 4.6 7.6a1.05 1.05 0 0 1 2.1-.4 1.05 1.05 0 0 1 2.1.4c0 1.4-2.1 2.6-2.1 2.6Z" fill="currentColor" stroke="none"/></svg>`,
  winMin: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M3.5 8.5h9"/></svg>`,
  winMax: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1"/></svg>`,
  winRestore: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.2" y="5" width="7.8" height="7.8" rx="1"/><path d="M5.5 5V3.8a1 1 0 0 1 1-1h5.8a1 1 0 0 1 1 1v5.8a1 1 0 0 1-1 1H11"/></svg>`,
  winClose: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8"/></svg>`,
}

// Mirror the title presets. Runtime eligibility also requires working DLSS and
// verified memory budgets for the output that the game actually creates.
const seriesSNative = new Set(['1280x720', '1280x800', '1664x936', '1680x1050', '1920x1080', '1920x1200', '2560x1440'])

function outputSize(profile: string, resolution: string): string {
  if (resolution !== 'default') return resolution
  return profile === 'series-s' ? '1920x1080' : '3840x2160'
}

export function allowsNative(profile: string, resolution: string, upscaler: string, nvidia: boolean): boolean {
  if (profile !== 'series-s') return true
  return nvidia && (upscaler === 'dlss' || upscaler === 'default')
    && seriesSNative.has(outputSize(profile, resolution))
}

const renderScales = new Map([
  ['default', 0.5], ['native', 1], ['ultra quality', 0.77], ['quality', 2 / 3],
  ['balanced', 0.58], ['performance', 0.5], ['ultra performance', 1 / 3],
])

// Preview the requested size. F9 reports the actual dispatch after any backend fallback.
export function renderDimensions(profile: string, resolution: string, mode: string, upscaler: string, nvidia: boolean): string {
  const output = outputSize(profile, resolution)
  const backend = upscaler === 'default' ? (nvidia ? 'dlss' : 'fsr') : upscaler
  const effective = mode === 'native' && !allowsNative(profile, resolution, upscaler, nvidia) ? 'quality' : mode
  const scale = renderScales.get(effective)
  if (!scale || !/^\d+x\d+$/.test(output) || !['dlss', 'fsr', 'xess'].includes(backend)) return ''
  const unit = backend === 'dlss' && scale === 1 ? 1 : 16
  return output.split('x').map(Number).map(side =>
    Math.max(1, Math.min(Math.floor(side / unit), Math.round(side * Math.fround(scale) / unit))) * unit
  ).join('×')
}

// Position zero restores the game camera. Every other position selects one
// choice from the runtime's settings table, including the lowest angle.
export function fovSlider(choices: string[], value: string, defaultLabel: string) {
  const index = choices.indexOf(value) + 1
  const max = choices.length
  return {
    index, min: 0, max, isDefault: index === 0,
    text: index ? `${choices[index - 1]}°` : defaultLabel,
    pct: max ? 100 * index / max : 0,
  }
}

export function fovSetting(choices: string[], position: number): string {
  return choices[position - 1] ?? 'default'
}
