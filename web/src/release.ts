import { reactive, ref } from 'vue'
import type { MacArch } from './composables/usePlatform'

/*
 * The files of a release, as named by .github/workflows/release.yml.
 * Falls back to FALLBACK_VERSION until the latest GitHub release is fetched.
 */
const FALLBACK_VERSION = '3.3.0'
const FALLBACK_LINUX_SIZE_MB = 17.6

export const VERSION = ref(FALLBACK_VERSION)
export const LINUX_BINARY_SIZE_MB = ref(FALLBACK_LINUX_SIZE_MB)
export const STARS = ref<number | null>(null)

export const REPOSITORY = 'https://github.com/Cleboost/Rustmius'
export const RELEASES = `${REPOSITORY}/releases`

const latest = (file: string) => ({ file, url: `${RELEASES}/latest/download/${file}` })

const debianFor = (version: string) => {
  const file = `rustmius_${version}_amd64.deb`
  return { file, url: `${RELEASES}/download/v${version}/${file}` }
}

export const DOWNLOADS = reactive({
  linux: latest('rustmius-x86_64'),
  /* The .deb carries the version in its name, so it needs the exact release. */
  debian: debianFor(FALLBACK_VERSION),
  /*
   * 3.3.0 only ships the standalone program. The installer is built since #292: once it is
   * released, use latest('rustmius-windows-x86_64-setup.exe').
   */
  windows: latest('rustmius-windows-x86_64.exe'),
})

export const MAC_BUILDS: { arch: MacArch; key: string; file: string; url: string; meta: string }[] = [
  { arch: 'arm64', key: 'install.dlMacArm', meta: 'aarch64', ...latest('rustmius-macos-aarch64') },
  { arch: 'x86_64', key: 'install.dlMacIntel', meta: 'x86_64', ...latest('rustmius-macos-x86_64') },
]

interface GitHubRelease {
  tag_name?: string
  assets?: { name: string; browser_download_url: string; size?: number }[]
}

async function fetchLatestRelease() {
  try {
    const res = await fetch('https://api.github.com/repos/Cleboost/Rustmius/releases/latest', {
      headers: { Accept: 'application/vnd.github+json' },
    })
    if (!res.ok) return
    const data: GitHubRelease = await res.json()
    const tag = data.tag_name?.replace(/^v/, '')
    if (tag) {
      VERSION.value = tag
      DOWNLOADS.debian = debianFor(tag)
    }
    const debAsset = data.assets?.find((a) => a.name.endsWith('.deb'))
    if (debAsset) {
      DOWNLOADS.debian = { file: debAsset.name, url: debAsset.browser_download_url }
    }
    const linuxAsset = data.assets?.find((a) => a.name === 'rustmius-x86_64')
    if (typeof linuxAsset?.size === 'number' && linuxAsset.size > 0) {
      LINUX_BINARY_SIZE_MB.value = linuxAsset.size / 1_000_000
    }
  } catch {
    // Keep the fallback version if the request fails (offline, rate limit, etc.)
  }
}

async function fetchRepoStars() {
  try {
    const res = await fetch('https://api.github.com/repos/Cleboost/Rustmius', {
      headers: { Accept: 'application/vnd.github+json' },
    })
    if (!res.ok) return
    const data: { stargazers_count?: number } = await res.json()
    if (typeof data.stargazers_count === 'number') {
      STARS.value = data.stargazers_count
    }
  } catch {
    // Ignore errors (offline, rate limit, etc.)
  }
}

if (typeof window !== 'undefined') {
  void fetchLatestRelease()
  void fetchRepoStars()
}
