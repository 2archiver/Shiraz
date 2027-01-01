// Stands in for the launcher's own program, so that a browser can show its pages: index.html loads it before the launcher's script
// (.github/workflows/check.yml, `pictures`). The address says what to show: ?renderer=native&prepared&running
;(() => {
  const asked = new URLSearchParams(location.search)
  const version = asked.get('version') ?? '4.2.0'
  const renderer = asked.get('renderer') ?? 'compatibility'
  const launch = {
    console: 'series-s', resolution: 'default', skipIntro: true, renderer, dlssInt8: 'off', dlssPreset: 'default', dsInput: 'auto', gameLanguage: 'auto',
    hardwareRt: true, rainFix: true, quickStart: false, prepareMode: 'full', subrenderWorkers: 0, mipBias: null, gameMonitor: '', useMfgUnlocker: false,
  }
  const definition = (key, label, choices) => ({ key, label, description: '', choices, defaultDetail: null, advanced: false, launchOnly: key === 'resolution' })
  const paths = { gameDir: 'D:\\Games\\Game', larpExe: 'D:\\Shiraz\\vodka.exe', dataDir: 'D:\\Shiraz\\data', cacheDir: 'D:\\Shiraz\\cache', bindings: '', shaderReplace: '', modsDir: '' }
  const answers = {
    bootstrap: () => ({
      appVersion: version, systemLanguage: 'en-US', configPath: '', singleKeyActions: [], notice: null, defaultLaunch: launch,
      config: { paths, launch, theme: { preset: 'shiraz', colors: {} }, language: asked.get('language') ?? 'en', preparedFor: asked.has('prepared') ? { [renderer]: version } : {} },
      definitions: [
        definition('resolution', 'Resolution', ['default', '1280x720', '1920x1080']),
        definition('upscaler', 'Upscaler', ['default', 'off', 'fsr', 'xess', 'ditto']),
        definition('upscaler_mode', 'Upscaler quality', ['default', 'quality', 'balanced', 'performance', 'ultra_performance']),
        definition('frame_generation', 'Frame generation', ['default', 'off', '2x']),
        definition('frame_generator', 'Frame generator', ['default', 'fsr', 'xess', 'ditto']),
        definition('frame_rate', 'FPS cap', ['default', '30', '60']),
      ],
    }),
    load_settings: () => ({ values: { upscaler: 'xess', upscaler_mode: 'performance', frame_generation: 'off' }, resolution: '1920x1080', skipIntro: true, mipBias: null }),
    load_bindings: () => ({ source: { path: '', digest: null }, bindings: { keys: {} }, error: null }),
    hardware_info: () => ({ gpu: 'NVIDIA GeForce GTX 1650', vendorId: 0x10de, vramBytes: 4 * 2 ** 30, logicalCores: 12, os: 'Windows 11', rtTier: 0, monitors: [] }),
    runtime_status: () => ['agility', 'xess'].map(id => ({ id, title: id, detail: '', folder: '', status: 'Verified', missing: [], mismatched: [] })),
    check_update: () => ({ currentVersion: version, latestVersion: version, updateAvailable: false, releaseName: '', releaseUrl: '', notes: '', assetUrl: null, assetSize: null, checksumsUrl: null }),
    pc_checks: () => [], find_saves: () => [], list_mods: () => ({ mods: [] }), previous_releases: () => [],
  }
  const calls = new Map()
  let next = 1
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
    transformCallback(callback) { calls.set(next, callback); return next++ },
    unregisterCallback(id) { calls.delete(id) },
    convertFileSrc: path => path,
    async invoke(command, args) {
      if (command === 'plugin:event|listen') {
        if (args.event === 'process-status' && asked.has('running')) {
          const payload = { kind: 'play', active: true, message: 'The game is running', done: null, total: null, percent: null, failed: false, cancelled: false, startupError: null }
          setTimeout(() => calls.get(args.handler)?.({ event: args.event, id: 1, payload }), 400)
        }
        return next++
      }
      return answers[command]?.(args) ?? null
    },
  }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
})()
