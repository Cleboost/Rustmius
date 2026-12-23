<script setup lang="ts">
import { computed, ref } from 'vue'
import keychain from '../../assets/images/shot-keychain.webp'
import sftp from '../../assets/images/shot-sftp.webp'
import sync from '../../assets/images/shot-sync.webp'
import terminal from '../../assets/images/shot-terminal.webp'
import { useI18n } from '../../composables/useI18n'
import { useTabs } from '../../composables/useTabs'
import { vReveal } from '../../directives/reveal'

const { t } = useI18n()

const ids = ['terminal', 'keychain', 'sftp', 'sync'] as const
type Feature = (typeof ids)[number]

const features: { id: Feature; text: string; image: string; alt: string; width: number; height: number }[] = [
  { id: 'terminal', text: 'features.tab1', image: terminal, alt: 'features.altTerminal', width: 2000, height: 1280 },
  { id: 'keychain', text: 'features.tab2', image: keychain, alt: 'features.altKeychain', width: 2000, height: 1280 },
  { id: 'sftp', text: 'features.tab3', image: sftp, alt: 'features.altSftp', width: 2000, height: 1280 },
  { id: 'sync', text: 'features.tab4', image: sync, alt: 'features.altSync', width: 1920, height: 1032 },
]

const selected = ref<Feature>('terminal')
/* Pictures wait above or below their place, so the change follows the direction of the list. */
const selectedIndex = computed(() => ids.indexOf(selected.value))
const place = (index: number) =>
  index === selectedIndex.value ? 'is-shown' : index < selectedIndex.value ? 'is-above' : 'is-below'

const { onKeydown } = useTabs(ids, selected, 'feature-tab', 'vertical')
</script>

<template>
  <section class="section features-section" id="features" aria-labelledby="features-title">
    <div class="wrap split" v-reveal="'up'">
      <div>
        <h2 class="section-title" id="features-title">{{ t('features.title') }}</h2>
        <div class="tour-tabs" role="tablist" aria-orientation="vertical" :aria-label="t('a11y.featureTabs')" @keydown="onKeydown">
          <button
            v-for="feature in features"
            :id="`feature-tab-${feature.id}`"
            :key="feature.id"
            class="tour-tab"
            type="button"
            role="tab"
            :aria-selected="feature.id === selected"
            :aria-controls="`feature-panel-${feature.id}`"
            :tabindex="feature.id === selected ? 0 : -1"
            @click="selected = feature.id"
          >
            <span class="tour-tab-title">{{ t(`${feature.text}.title`) }}</span>
            <span class="tour-tab-desc"><span>{{ t(`${feature.text}.desc`) }}</span></span>
          </button>
        </div>
      </div>
      <div class="tour-panels relief">
        <div
          v-for="(feature, index) in features"
          :id="`feature-panel-${feature.id}`"
          :key="feature.id"
          class="tour-panel"
          :class="place(index)"
          role="tabpanel"
          :aria-labelledby="`feature-tab-${feature.id}`"
        >
          <figure class="cut"><img :src="feature.image" :width="feature.width" :height="feature.height" loading="lazy" :alt="t(feature.alt)" /></figure>
        </div>
      </div>
    </div>
  </section>
</template>
