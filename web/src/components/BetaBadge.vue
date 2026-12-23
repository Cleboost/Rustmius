<script setup lang="ts">
import { useI18n } from '../composables/useI18n'

/* The app's own badge (paint_beta_badge in src/ui/icons.rs): 18 × 16, scaled with the text. */
const { t } = useI18n()
</script>

<template>
  <img class="beta-badge" src="../assets/images/beta.svg" width="18" height="16" :alt="t('multiplayer.beta')" :title="t('multiplayer.betaHint')" />
</template>
