<script setup lang="ts">
import { useI18n } from '../../composables/useI18n'
import { vReveal } from '../../directives/reveal'
import PageLink from '../PageLink.vue'

const { t } = useI18n()
</script>

<template>
  <section class="section bench-teaser" id="benchmark-teaser" aria-labelledby="benchmark-teaser-title">
    <div class="wrap"><div class="bench-teaser-inner sheet" v-reveal="'up'">
      <div class="bench-teaser-copy">
        <h2 class="section-title" id="benchmark-teaser-title">{{ t('teaser.title') }}</h2>
        <p class="section-lede">{{ t('teaser.lede') }}</p>
      </div>
      <PageLink class="btn btn-primary btn-lg" to="/benchmarks">{{ t('teaser.cta') }}</PageLink>
    </div></div>
  </section>
</template>
