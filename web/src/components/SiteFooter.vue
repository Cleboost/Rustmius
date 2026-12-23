<script setup lang="ts">
import { useI18n } from '../composables/useI18n'
import PageLink from './PageLink.vue'

const { t } = useI18n()
</script>

<template>
  <footer class="site-footer">
    <div class="wrap footer-grid">
      <div class="footer-brand">
        <PageLink class="brand" to="/" :aria-label="t('a11y.brandHome')">
          <span class="brand-mark"><img class="on-dark" src="../assets/images/logo-mark-dark.svg" alt="" width="36" height="36" /><img class="on-light" src="../assets/images/logo-mark.svg" alt="" width="36" height="36" /></span>
          <span class="brand-word">Rustmius</span>
        </PageLink>
        <p>{{ t('footer.tagline') }}</p>
      </div>

      <div class="footer-col">
        <h3>{{ t('footer.product') }}</h3>
        <PageLink to="/features">{{ t('nav.features') }}</PageLink>
        <PageLink to="/benchmarks">{{ t('nav.benchmarks') }}</PageLink>
        <PageLink to="/security">{{ t('nav.security') }}</PageLink>
        <PageLink to="/install">{{ t('nav.install') }}</PageLink>
      </div>

      <div class="footer-col">
        <h3>{{ t('footer.project') }}</h3>
        <a href="https://github.com/Cleboost/Rustmius" target="_blank" rel="noopener noreferrer">{{ t('footer.source') }}</a>
        <a href="https://github.com/Cleboost/Rustmius/releases" target="_blank" rel="noopener noreferrer">{{ t('footer.releases') }}</a>
        <a href="https://github.com/Cleboost/Rustmius/issues" target="_blank" rel="noopener noreferrer">{{ t('footer.issues') }}</a>
        <a href="https://github.com/Cleboost/Rustmius/blob/master/ROADMAP.md" target="_blank" rel="noopener noreferrer">{{ t('footer.roadmap') }}</a>
      </div>

      <div class="footer-col">
        <h3>{{ t('footer.details') }}</h3>
        <a href="https://github.com/Cleboost/Rustmius/blob/master/bench/results/REPORT.md" target="_blank" rel="noopener noreferrer">{{ t('footer.benchmarkReport') }}</a>
        <a href="https://github.com/Cleboost/Rustmius/blob/master/bench/README.md" target="_blank" rel="noopener noreferrer">{{ t('footer.benchmarkMethod') }}</a>
        <a href="https://github.com/Cleboost/Rustmius/blob/master/LICENSE" target="_blank" rel="noopener noreferrer">{{ t('footer.license') }}</a>
      </div>
    </div>

    <div class="wrap footer-bottom">
      <p>{{ t('footer.copyright') }}</p>
    </div>
  </footer>
</template>
