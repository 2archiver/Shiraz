import type { Hardware, Package } from './types'

export function vendor(gpu?: Hardware): 'nvidia' | 'amd' | 'intel' | 'unknown' {
  switch (gpu?.vendorId) {
    case 0x10de: return 'nvidia'
    case 0x1002: return 'amd'
    case 0x8086: return 'intel'
  }
  const name = gpu?.gpu ?? ''
  if (/nvidia|geforce|rtx|gtx/i.test(name)) return 'nvidia'
  if (/amd|radeon/i.test(name)) return 'amd'
  if (/intel|\barc\b/i.test(name)) return 'intel'
  return 'unknown'
}

interface Selection {
  upscaler: string
  generator: string
  generation: string
  rr: string
  int8: boolean
  unlocker: boolean
}

// Shiraz has no DLSS or Streamline, so no card is ever offered their runtimes:
// a saved `dlss` choice reads as the default, which is FSR.
export function runtimePlan(packages: Package[], _gpu: Hardware | undefined, selected: Selection) {
  const automatic = 'fsr'
  const dropped = new Set(['dlss', 'dlss-rr', 'dlss-int8', 'streamline', 'mfg'])
  const provider = (value: string) => value === 'default' || value === 'dlss' ? automatic : value
  const up = provider(selected.upscaler)
  const fg = provider(selected.generator)
  const wanted = new Set(['agility', 'sdl'])
  if (up !== 'off') wanted.add(up)
  if (!['default', 'off'].includes(selected.generation)) wanted.add(fg)
  for (const id of dropped) wanted.delete(id)
  const recommended = packages.filter(pkg => wanted.has(pkg.id))
  const optional = packages.filter(pkg => !wanted.has(pkg.id))
  const pending = recommended.filter(pkg => pkg.status !== 'Verified')
  return { recommended, optional, pending, verified: recommended.length - pending.length }
}
