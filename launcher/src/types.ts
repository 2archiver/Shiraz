export type Values = Record<string, string>
export type Language =
  | 'auto'
  | 'ar'
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'es'
  | 'pt-BR'
  | 'fr'
  | 'de'
  | 'ru'
  | 'it'
  | 'pl'
  | 'tr'
  | 'ko'
export type Tab = 'Play' | 'Setup' | 'Settings' | 'Mods' | 'Runtimes' | 'Console'
export type ProcessKind = 'play' | 'shaders' | 'profile'
export type SettingsTab = 'graphics' | 'upscaling' | 'keybinds' | 'game' | 'advanced'
export type SprintMode = 'click' | 'hold' | 'tap' | 'holda'
export type PromptStyle = 'auto' | 'keys' | 'xbox' | 'playstation'
export type AutoCenterMode = 'auto' | 'off' | 'on'
export type LogFilter = 'all' | 'game' | 'shaders'
export type PresetId = 'shiraz' | 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk' | 'ink'
export type BackendPresetId = 'shiraz' | 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk'

export interface Paths {
  gameDir: string
  larpExe: string
  dataDir: string
  cacheDir: string
  bindings: string
  shaderReplace: string
  modsDir: string
}

export interface LaunchOptions {
  console: string
  resolution: string
  skipIntro: boolean
  streamBudget: number | null
  cardBudget: number | null
  keptMipsMb: number | null
  ultimateEdition: boolean
  viceCityPack: boolean
  dlssPreset: string
  dlssInt8: string
  rt: string
  mipBias: number | null
  subrenderWorkers: number
  lazyPipelines: boolean
  quickStart: boolean
  clampHdr: boolean
  adaptiveWorkers: boolean
  waitWorldShaders: boolean
  hardwareRt: boolean
  benchmark: boolean
  zeroDiscarded: boolean
  focusFix: boolean
  reverseRebar: boolean
  askEarly: boolean
  hideNotResponding: boolean
  driverCompiles: string
  useSpareRam: boolean
  submitAhead: boolean
  fineTimer: boolean
  patchWaits: boolean
  thinThreads: string
  prepareMode: 'full' | 'balanced' | 'fast'
  renderer: 'compatibility' | 'native'
  perfOverlay: boolean
  hidePipelineBanner: boolean
  minimizeWhilePlaying: boolean
  gameLanguage: string
  ultrawide: boolean
  disableNativeMods: boolean
  allowTearing: boolean
  vsync: boolean
  asyncCompute: boolean
  weatherFix: boolean
  rainFix: boolean
  gpuCrashDiagnostics: boolean
  dsInput: 'auto' | 'native' | 'sdl'
  dsTriggers: boolean
  dsTriggerStrength: string
  dsLightbar: string
  dsHaptics: boolean
  xboxAccurateVibration: boolean
  /** Shiraz 1.8.0: the monitor the game opens on; empty for the main monitor. */
  gameMonitor: string
  xboxTriggerStrength: string
  xboxCarFeedback: boolean
  xboxRumbleBraking: boolean
  xboxRumbleTraction: boolean
  xboxRumbleShifts: boolean
  xboxRumbleDamage: boolean
  xboxRumbleCrashes: boolean
  xboxRumbleLandings: boolean
  dstorageCacheGb: number | null
  useMfgUnlocker: boolean
  mfgUnlocker: string
}

export interface Theme {
  preset: string
  colors: Values
}

export interface Config {
  paths: Paths
  launch: LaunchOptions
  theme: Theme
  language: Language
  /** Shiraz 4.2: the version each renderer's shaders were last prepared for. */
  preparedFor: Partial<Record<string, string>>
}

export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
}

export interface Bootstrap {
  appVersion: string
  systemLanguage: string | null
  config: Config
  configPath: string
  defaultLaunch: LaunchOptions
  singleKeyActions: string[]
  definitions: Definition[]
  notice: string | null
}

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
  releaseName: string
  releaseUrl: string
  notes: string
  assetUrl: string | null
  assetSize: number | null
  /** The small update zip (without the FSR, XeSS and DittoSR files), when the release has one. */
  updateUrl?: string | null
  updateSize?: number | null
  checksumsUrl: string | null
  source?: string
}

export interface UpdateProgress {
  stage: string
  message: string
  bytes: number
  total: number | null
}

export interface Hardware {
  gpu: string | null
  vendorId: number | null
  vramBytes: number | null
  logicalCores: number
  os: string
  rtTier: number | null
  /** Shiraz 1.8.0: the monitors on the desktop, for the Monitor setting. */
  monitors: Monitor[]
}

export interface Monitor {
  /** The Windows display device, such as \\.\DISPLAY2. */
  device: string
  number: number
  width: number
  height: number
  primary: boolean
}

export interface ProcessStatus {
  kind: ProcessKind
  active: boolean
  message: string
  done: number | null
  total: number | null
  /** How far it is where the count alone does not say. */
  percent: number | null
  failed: boolean
  cancelled: boolean
  startupError: 'agility' | 'gameBuild' | 'enhancedBarriers' | { d3d12: number } | null
}

export interface LogLine {
  source: string
  text: string
  /** When the launcher read it, in milliseconds since 1970. */
  at?: number
}

export type LogLevel = 'out' | 'sys' | 'debug' | 'info' | 'warn' | 'error' | 'log'

export interface StoredLogLine extends LogLine {
  category: 'game' | 'shaders'
  timestamp: string
  /** Shiraz 1.6.3: what the line is, from its own level, not from the stream it came on. */
  level: LogLevel
}

export interface Package {
  id: string
  title: string
  detail: string
  folder: string
  status: 'Verified' | 'Installed' | 'Missing'
  missing: string[]
  mismatched: string[]
}

export interface RuntimeProgress {
  id: string
  message: string
  bytes: number
  total: number | null
}

export interface PathCheckState {
  state: 'ok' | 'missing' | 'optional' | 'error'
  detail: string
}

export interface LiveTelemetry {
  startedAt: number | null
  fps: number | null
  frameMs: number | null
  hasIntervalTotal?: boolean
}

export interface Bindings {
  /** bindings.ini `Enabled`; false when the user turned VODKA's mouse & keyboard off (e.g. for TrueKeys). Not editable in the UI, only round-tripped. */
  enabled: boolean
  sensitivity: number
  nativeAim: boolean
  aimSensitivity: number
  invertY: boolean
  menuMouse: boolean
  prompts: PromptStyle
  keyboardDriving: boolean
  vehicleAutoCenter: AutoCenterMode
  nativeActions: boolean
  autoPadLayout: boolean
  wheelWeaponSwitch: boolean
  sprintMode: SprintMode
  keys: Record<string, string[]>
}

export interface BindingsPayload {
  source: { path: string; digest: string | null }
  bindings: Bindings | null
  error: string | null
}

export interface SetupCheck {
  id: string
  title: string
  status: 'ok' | 'warn' | 'bad' | 'info'
  detail: string
  fix?: string | null
  admin: boolean
  reboot: boolean
}

export interface SaveSource {
  dataDir: string
  label: string
  slots: number
  newest: number
}
