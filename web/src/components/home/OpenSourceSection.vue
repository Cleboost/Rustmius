<script setup lang="ts">
import { useI18n } from '../../composables/useI18n'
import { vReveal } from '../../directives/reveal'

const { t } = useI18n()
</script>

<template>
  <section class="opensource" id="open-source" aria-labelledby="opensource-title">
    <div class="wrap">
      <div class="closing sheet" v-reveal="'up'">
        <img class="on-dark" src="../../assets/images/logo-mark-dark.svg" width="104" height="104" :alt="t('opensource.altLogo')" />
        <img class="on-light" src="../../assets/images/logo-mark.svg" width="104" height="104" :alt="t('opensource.altLogo')" />
        <h2 class="section-title" id="opensource-title"><span>{{ t('opensource.titleLead') }}</span> <span class="nowrap">{{ t('opensource.license') }}</span></h2>
        <p class="section-lede">{{ t('opensource.lede') }}</p>
        <div class="os-actions">
          <a class="btn btn-primary btn-lg" href="https://github.com/Cleboost/Rustmius" target="_blank" rel="noopener noreferrer">{{ t('opensource.readSource') }}</a>
          <a class="btn btn-outline btn-lg" href="https://github.com/Cleboost/Rustmius/releases" target="_blank" rel="noopener noreferrer">{{ t('opensource.releases') }}</a>
        </div>
        <p class="os-stack">Rust · egui · russh · alacritty_terminal</p>
      </div>
    </div>
  </section>
</template>
