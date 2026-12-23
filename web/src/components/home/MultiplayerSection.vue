<script setup lang="ts">
import { useI18n } from '../../composables/useI18n'
import { vReveal } from '../../directives/reveal'
import BetaBadge from '../BetaBadge.vue'

const { t } = useI18n()
</script>

<template>
  <section class="section" id="multiplayer" aria-labelledby="multiplayer-title">
    <div class="wrap split split-flip">
      <div class="relief" v-reveal="'left'">
        <figure class="cut"><img src="../../assets/images/shot-multiplayer.webp" width="2000" height="1280" loading="lazy" :alt="t('multiplayer.alt')" /></figure>
      </div>
      <div v-reveal="'right'">
        <h2 class="section-title" id="multiplayer-title"><span>{{ t('multiplayer.title') }}</span> <BetaBadge /></h2>
        <p class="section-lede">{{ t('multiplayer.lede') }}</p>
        <ul class="join-list">
          <li><h3>{{ t('multiplayer.item1.title') }}</h3><p>{{ t('multiplayer.item1.desc') }}</p></li>
          <li><h3>{{ t('multiplayer.item2.title') }}</h3><p>{{ t('multiplayer.item2.desc') }}</p></li>
          <li><h3>{{ t('multiplayer.item3.title') }}</h3><p>{{ t('multiplayer.item3.desc') }}</p></li>
        </ul>
        <p class="fine-print">{{ t('multiplayer.note') }}</p>
      </div>
    </div>
  </section>
</template>
