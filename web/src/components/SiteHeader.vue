<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import { useI18n } from '../composables/useI18n'
import { usePlatform } from '../composables/usePlatform'
import { useTheme } from '../composables/useTheme'
import { STARS } from '../release'
import DownloadLink from './DownloadLink.vue'
import LanguagePicker from './LanguagePicker.vue'
import OsIcon from './OsIcon.vue'
import PageLink from './PageLink.vue'

const { t } = useI18n()
const { theme, toggleTheme } = useTheme()
const { os } = usePlatform()

const formattedStars = computed(() => {
  if (STARS.value === null) return null
  if (STARS.value >= 1000) return `${(STARS.value / 1000).toFixed(1).replace(/\.0$/, '')}k`
  return String(STARS.value)
})

const links = [
  { to: '/features', key: 'nav.features' },
  { to: '/benchmarks', key: 'nav.benchmarks' },
  { to: '/security', key: 'nav.security' },
  { to: '/install', key: 'nav.install' },
]

const menuOpen = ref(false)
const menuButton = useTemplateRef('menuButton')

const onKeydown = (event: KeyboardEvent) => {
  if (event.key !== 'Escape' || !menuOpen.value) return
  menuOpen.value = false
  menuButton.value?.focus()
}
const onResize = () => {
  if (window.innerWidth > 1020) menuOpen.value = false
}
const onMenuClick = (event: MouseEvent) => {
  if ((event.target as Element).closest('a')) menuOpen.value = false
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown)
  window.addEventListener('resize', onResize)
})
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown)
  window.removeEventListener('resize', onResize)
})
</script>

<template>
  <header class="site-header">
    <div class="wrap header-inner">
      <PageLink class="brand" to="/" :aria-label="t('a11y.brandHome')">
        <span class="brand-mark"><img class="on-dark" src="../assets/images/logo-mark-dark.svg" alt="" width="36" height="36" /><img class="on-light" src="../assets/images/logo-mark.svg" alt="" width="36" height="36" /></span>
        <span class="brand-word">Rustmius</span>
      </PageLink>

      <nav class="main-nav" :aria-label="t('a11y.primaryNav')">
        <PageLink v-for="link in links" :key="link.to" :to="link.to">{{ t(link.key) }}</PageLink>
      </nav>

      <div class="header-actions">
        <a class="gh-link" href="https://github.com/Cleboost/Rustmius" target="_blank" rel="noopener noreferrer">
          <img src="../assets/icons/github.svg" alt="" width="16" height="16" />
          <span>GitHub</span>
          <span v-if="formattedStars !== null" class="gh-stars">
            <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true" focusable="false">
              <path fill="currentColor" d="M8 .25a.75.75 0 0 1 .673.418l1.882 3.815 4.21.612a.75.75 0 0 1 .416 1.279l-3.046 2.97.719 4.192a.75.75 0 0 1-1.088.791L8 12.347l-3.766 1.98a.75.75 0 0 1-1.088-.79l.72-4.194L.818 6.374a.75.75 0 0 1 .416-1.28l4.21-.611L7.327.668A.75.75 0 0 1 8 .25Z" />
            </svg>
            <span>{{ formattedStars }}</span>
          </span>
        </a>
        <button
          class="theme-toggle"
          type="button"
          :aria-label="t(theme === 'light' ? 'a11y.themeToDark' : 'a11y.themeToLight')"
          :title="t(theme === 'light' ? 'a11y.themeToDark' : 'a11y.themeToLight')"
          @click="toggleTheme"
        >
          <svg class="theme-icon theme-icon-sun" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
            <circle cx="12" cy="12" r="4" />
            <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" />
          </svg>
          <svg class="theme-icon theme-icon-moon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
            <path d="M20.5 15.5A8.5 8.5 0 0 1 8.5 3.5 7 7 0 1 0 20.5 15.5Z" />
          </svg>
        </button>
        <LanguagePicker variant="header" />
        <DownloadLink class="btn btn-primary btn-sm header-download" :os="os" :label="os ? t(`download.${os}`) : undefined">
          <OsIcon v-if="os" class="btn-os-icon" :os="os" width="16" height="16" />
          <span>{{ t('nav.download') }}</span>
        </DownloadLink>
        <button
          ref="menuButton"
          class="nav-toggle"
          type="button"
          :aria-label="t(menuOpen ? 'a11y.closeMenu' : 'a11y.openMenu')"
          :aria-expanded="menuOpen"
          aria-controls="mobile-nav"
          @click="menuOpen = !menuOpen"
        >
          <span></span>
          <span></span>
        </button>
      </div>
    </div>

    <nav id="mobile-nav" class="mobile-nav" :aria-label="t('a11y.mobileNav')" :hidden="!menuOpen" @click="onMenuClick">
      <PageLink v-for="link in links" :key="link.to" :to="link.to">{{ t(link.key) }}</PageLink>
      <a href="https://github.com/Cleboost/Rustmius" target="_blank" rel="noopener noreferrer">GitHub</a>
      <LanguagePicker variant="mobile" />
    </nav>
  </header>
</template>
