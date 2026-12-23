<script setup lang="ts">
import { useI18n } from '../../composables/useI18n'
import { usePlatform, type Os } from '../../composables/usePlatform'
import { VERSION } from '../../release'
import DownloadLink from '../DownloadLink.vue'
import OsIcon from '../OsIcon.vue'
import HeroDemo from './HeroDemo.vue'
import StarField from './StarField.vue'

const { t } = useI18n()
const { os } = usePlatform()

const platforms: { os: Os; name: string; size: number }[] = [
  { os: 'linux', name: 'Linux', size: 17 },
  { os: 'macos', name: 'macOS', size: 16 },
  { os: 'windows', name: 'Windows', size: 16 },
]
</script>

<template>
  <section class="hero" id="top" aria-labelledby="hero-title">
    <StarField />
    <div class="wrap hero-inner">
      <h1 id="hero-title">{{ t('hero.title') }}</h1>
      <p class="hero-lede">{{ t('hero.lede') }}</p>

      <div class="hero-actions">
        <DownloadLink class="btn btn-primary btn-lg" :os="os">
          <OsIcon v-if="os" class="btn-os-icon" :os="os" width="16" height="16" />
          <span>{{ t(os ? `download.${os}` : 'nav.download') }}</span>
        </DownloadLink>
        <a class="btn btn-outline btn-lg" href="https://github.com/Cleboost/Rustmius" target="_blank" rel="noopener noreferrer">
          <img src="../../assets/icons/github.svg" alt="" width="17" height="17" />
          <span>{{ t('hero.viewSource') }}</span>
        </a>
      </div>

      <div class="platform-row" :aria-label="t('a11y.platforms')">
        <DownloadLink v-for="item in platforms" :key="item.os" class="platform" :os="item.os" :label="t(`download.${item.os}`)">
          <OsIcon :os="item.os" :width="item.size" :height="item.size" />
          <span>{{ item.name }}</span>
        </DownloadLink>
        <span class="version-tag">v{{ VERSION }}</span>
      </div>

      <HeroDemo />

      <p class="hero-note"><span>{{ t('hero.noteOpen') }}</span><span class="dot" aria-hidden="true">·</span><span>{{ t('hero.noteAccount') }}</span></p>
    </div>
  </section>
</template>
