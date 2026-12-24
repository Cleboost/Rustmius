<script setup lang="ts">
import { useI18n } from '../../composables/useI18n'
import { LINUX_BINARY_SIZE_MB } from '../../release'
import BetaBadge from '../BetaBadge.vue'

const { t, n } = useI18n()
</script>

<template>
  <section class="promise" :aria-label="t('promise.label')">
    <div class="wrap">
      <ul class="promise-list sheet">
        <li><h2>{{ t('promise.native.title') }}</h2><p>{{ t('promise.native.desc', { size: n(LINUX_BINARY_SIZE_MB, 1) }) }}</p></li>
        <li><h2>{{ t('promise.local.title') }}</h2><p>{{ t('promise.local.desc') }}</p></li>
        <li><h2>{{ t('promise.multi.title') }} <BetaBadge /></h2><p>{{ t('promise.multi.desc') }}</p></li>
      </ul>
    </div>
  </section>
</template>
