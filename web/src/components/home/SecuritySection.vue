<script setup lang="ts">
import { useI18n } from '../../composables/useI18n'
import { vReveal } from '../../directives/reveal'

const { t } = useI18n()
</script>

<template>
  <section class="section" id="security" aria-labelledby="security-title">
    <div class="wrap split">
      <div class="security-copy" v-reveal="'left'">
        <h2 class="section-title" id="security-title">{{ t('security.title') }}</h2>
        <p class="section-lede">{{ t('security.lede') }}</p>

        <ul class="checklist">
          <li>
            <span class="check-mark" aria-hidden="true"></span>
            <div><h3>{{ t('security.item1.title') }}</h3><p>{{ t('security.item1.desc') }}</p></div>
          </li>
          <li>
            <span class="check-mark" aria-hidden="true"></span>
            <div><h3>{{ t('security.item2.title') }}</h3><p>{{ t('security.item2.desc') }}</p></div>
          </li>
          <li>
            <span class="check-mark" aria-hidden="true"></span>
            <div><h3>{{ t('security.item3.title') }}</h3><p>{{ t('security.item3.desc') }}</p></div>
          </li>
          <li>
            <span class="check-mark" aria-hidden="true"></span>
            <div><h3>{{ t('security.item4.title') }}</h3><p>{{ t('security.item4.desc') }}</p></div>
          </li>
        </ul>
      </div>

      <div class="relief" v-reveal="'right'">
        <figure class="cut"><img src="../../assets/images/shot-known-hosts.webp" width="2000" height="1280" loading="lazy" :alt="t('security.altKnownHosts')" /></figure>
      </div>
    </div>
  </section>
</template>
