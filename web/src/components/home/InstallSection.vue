<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from '../../composables/useI18n'
import { usePlatform, type Os } from '../../composables/usePlatform'
import { useTabs } from '../../composables/useTabs'
import { vReveal } from '../../directives/reveal'
import { DOWNLOADS, MAC_BUILDS, RELEASES } from '../../release'
import CopyCommand from '../CopyCommand.vue'

const { t } = useI18n()
const { macArch, installOs } = usePlatform()

const tabs: { id: Os; name: string }[] = [
  { id: 'linux', name: 'Linux' },
  { id: 'macos', name: 'macOS' },
  { id: 'windows', name: 'Windows' },
]

const { onKeydown } = useTabs(['linux', 'macos', 'windows'] as const, installOs, 'os-tab', 'horizontal')

/* Both systems save a plain binary: it has to be made executable first. */
const runCommand = (file: string) => `chmod +x ${file} && ./${file}`
const macFile = computed(() => (MAC_BUILDS.find((build) => build.arch === macArch.value) ?? MAC_BUILDS[0]!).file)
</script>

<template>
  <section class="section" id="install" aria-labelledby="install-title">
    <div class="wrap install-grid">
      <div class="install-copy" v-reveal="'left'">
        <h2 class="section-title" id="install-title">{{ t('install.title') }}</h2>
        <p class="section-lede">{{ t('install.lede') }}</p>
        <p class="install-meta"><span>{{ t('install.version') }}</span> <span class="dot" aria-hidden="true">·</span> <a :href="RELEASES" target="_blank" rel="noopener noreferrer">{{ t('install.allReleases') }}</a></p>
      </div>

      <div class="install-panel" v-reveal="'right'">
        <div class="os-tabs" role="tablist" :aria-label="t('a11y.installPlatforms')" @keydown="onKeydown">
          <button
            v-for="tab in tabs"
            :id="`os-tab-${tab.id}`"
            :key="tab.id"
            class="os-tab"
            type="button"
            role="tab"
            :aria-selected="tab.id === installOs"
            :aria-controls="`os-panel-${tab.id}`"
            :tabindex="tab.id === installOs ? 0 : -1"
            @click="installOs = tab.id"
          >{{ tab.name }}</button>
        </div>

        <div class="os-panel" id="os-panel-linux" role="tabpanel" aria-labelledby="os-tab-linux" :hidden="installOs !== 'linux'">
          <CopyCommand id="cmd-arch" label="Arch Linux (AUR)" command="yay -S rustmius-bin" />
          <CopyCommand id="cmd-nix" label="Nix / NixOS" command="nix run github:Cleboost/Rustmius/cachix" />
          <div class="dl-list">
            <a class="dl-item" :href="DOWNLOADS.linux.url" download>
              <span>{{ t('install.dlLinux') }}</span><span class="dl-meta">x86_64</span>
            </a>
            <a class="dl-item" :href="DOWNLOADS.debian.url" download>
              <span>{{ t('install.dlDebian') }}</span><span class="dl-meta">.deb · amd64</span>
            </a>
          </div>
          <CopyCommand id="cmd-run-linux" :label="t('install.run')" :command="runCommand(DOWNLOADS.linux.file)" />
        </div>

        <div class="os-panel" id="os-panel-macos" role="tabpanel" aria-labelledby="os-tab-macos" :hidden="installOs !== 'macos'">
          <p class="panel-note">{{ t('install.noteMac') }}</p>
          <div class="dl-list">
            <a
              v-for="build in MAC_BUILDS"
              :key="build.arch"
              class="dl-item"
              :class="{ 'is-recommended': build.arch === macArch }"
              :href="build.url"
              download
            >
              <span class="dl-label"><span>{{ t(build.key) }}</span><span class="dl-badge" :hidden="build.arch !== macArch">{{ t('install.recommended') }}</span></span>
              <span class="dl-meta">{{ build.meta }}</span>
            </a>
          </div>
          <CopyCommand id="cmd-run-macos" :label="t('install.run')" :command="runCommand(macFile)" />
        </div>

        <div class="os-panel" id="os-panel-windows" role="tabpanel" aria-labelledby="os-tab-windows" :hidden="installOs !== 'windows'">
          <p class="panel-note">{{ t('install.noteWindows') }}</p>
          <div class="dl-list">
            <a class="dl-item" :href="DOWNLOADS.windows.url" download>
              <span>{{ t('install.dlWindows') }}</span><span class="dl-meta">x86_64 · .exe</span>
            </a>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>
