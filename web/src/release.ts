import type { MacArch } from './composables/usePlatform'

/*
 * The files of a release, as named by .github/workflows/release.yml.
 * On a new release, update VERSION. The binaries always point at the latest one.
 */
export const VERSION = '3.3.0'

export const REPOSITORY = 'https://github.com/Cleboost/Rustmius'
export const RELEASES = `${REPOSITORY}/releases`

const latest = (file: string) => ({ file, url: `${RELEASES}/latest/download/${file}` })

const debian = `rustmius_${VERSION}_amd64.deb`

export const DOWNLOADS = {
  linux: latest('rustmius-x86_64'),
  /* The .deb carries the version in its name, so it needs the exact release. */
  debian: { file: debian, url: `${RELEASES}/download/v${VERSION}/${debian}` },
  /*
   * 3.3.0 only ships the standalone program. The installer is built since #292: once it is
   * released, use latest('rustmius-windows-x86_64-setup.exe').
   */
  windows: latest('rustmius-windows-x86_64.exe'),
}

export const MAC_BUILDS: { arch: MacArch; key: string; file: string; url: string; meta: string }[] = [
  { arch: 'arm64', key: 'install.dlMacArm', meta: 'aarch64', ...latest('rustmius-macos-aarch64') },
  { arch: 'x86_64', key: 'install.dlMacIntel', meta: 'x86_64', ...latest('rustmius-macos-x86_64') },
]
