<script setup lang="ts">
import { RouterView } from 'vue-router'
import SiteFooter from './components/SiteFooter.vue'
import SiteHeader from './components/SiteHeader.vue'
import { useI18n } from './composables/useI18n'
import { usePageMeta } from './composables/usePageMeta'

const { t } = useI18n()
usePageMeta()

/* A plain #main link would replace the ticket held in the hash of a share link. */
function skipToContent() {
  const main = document.getElementById('main')
  main?.setAttribute('tabindex', '-1')
  main?.focus()
}
</script>

<template>
  <a class="skip-link" href="#main" @click.prevent="skipToContent">{{ t('a11y.skip') }}</a>
  <SiteHeader />
  <RouterView />
  <SiteFooter />
</template>
