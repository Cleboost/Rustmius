import { readonly, ref } from 'vue'

export type Os = 'linux' | 'macos' | 'windows'
export type MacArch = 'arm64' | 'x86_64'

interface UserAgentData {
  platform?: string
  getHighEntropyValues?: (hints: string[]) => Promise<{ architecture?: string }>
}

const uaData = (navigator as Navigator & { userAgentData?: UserAgentData }).userAgentData

/* Phones, tablets and ChromeOS have no build: they stay neutral. */
function detectOs(): Os | null {
  const ua = navigator.userAgent || ''
  const hint = (uaData?.platform ?? '').trim().toLowerCase()
  const touchMac = /macintosh/i.test(ua) && navigator.maxTouchPoints > 1
  if (touchMac || /iphone|ipad|ipod|android|cros/i.test(ua)) return null
  if (['ios', 'android', 'chrome os', 'chromeos'].includes(hint)) return null
  if (hint === 'macos' || hint === 'windows' || hint === 'linux') return hint
  if (/macintosh|mac os x/i.test(ua)) return 'macos'
  if (/windows/i.test(ua)) return 'windows'
  if (/linux/i.test(ua)) return 'linux'
  return null
}

/*
 * Safari does not say which CPU a Mac has. Apple silicon supports ASTC/ETC textures and
 * Intel Mac GPUs do not, so WebGL tells them apart. If WebGL is hidden, stay neutral.
 */
function detectSafariArch(): MacArch | null {
  const ua = navigator.userAgent || ''
  if (!/Safari/i.test(ua) || /(Chrome|Chromium|CriOS|FxiOS|Edg|OPR|Android)/i.test(ua)) return null
  try {
    const gl = document.createElement('canvas').getContext('webgl')
    const extensions = gl?.getSupportedExtensions()
    if (!gl || !extensions?.length) return null
    const apple =
      extensions.includes('WEBGL_compressed_texture_astc') ||
      extensions.includes('WEBGL_compressed_texture_etc')
    gl.getExtension('WEBGL_lose_context')?.loseContext()
    return apple ? 'arm64' : 'x86_64'
  } catch {
    return null
  }
}

async function detectMacArch(): Promise<MacArch | null> {
  try {
    const values = await uaData?.getHighEntropyValues?.(['architecture', 'bitness'])
    if (values?.architecture?.startsWith('arm')) return 'arm64'
    if (values?.architecture?.startsWith('x86')) return 'x86_64'
  } catch {
    /* Fall through to the Safari check. */
  }
  return detectSafariArch()
}

const os = detectOs()
const macArch = ref<MacArch | null>(null)
/* The install panel, shared with the platform links of the hero. */
const installOs = ref<Os>(os ?? 'linux')

document.documentElement.dataset.os = os ?? 'other'
if (os === 'macos') void detectMacArch().then((arch) => (macArch.value = arch))

export function usePlatform() {
  return { os, macArch: readonly(macArch), installOs }
}
