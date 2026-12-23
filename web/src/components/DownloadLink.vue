<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import { useI18n } from '../composables/useI18n'
import { usePlatform, type Os } from '../composables/usePlatform'
import { DOWNLOADS, MAC_BUILDS } from '../release'
import PageLink from './PageLink.vue'

/*
 * Starts the download for one system. A Mac has two builds, so it asks which one.
 * Where nothing can be installed (a phone, an unknown system), it leads to the install section.
 */
const props = defineProps<{ os: Os | null; label?: string }>()
defineOptions({ inheritAttrs: false })

const { t } = useI18n()
const { os: visitorOs, macArch, installOs } = usePlatform()

const open = ref(false)
const root = useTemplateRef('root')
const trigger = useTemplateRef('trigger')

/* The install section then shows the commands for the same system. */
const remember = () => {
  if (props.os) installOs.value = props.os
}

async function toggle() {
  remember()
  open.value = !open.value
  if (!open.value) return
  await nextTick()
  root.value?.querySelector<HTMLElement>('.dl-menu a')?.focus({ preventScroll: true })
}

function close(event?: KeyboardEvent) {
  if (!open.value) return
  open.value = false
  if (event) trigger.value?.focus()
}

const onOutside = (event: Event) => {
  if (!root.value?.contains(event.target as Node)) close()
}

onMounted(() => {
  document.addEventListener('pointerdown', onOutside)
  document.addEventListener('focusin', onOutside)
})
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onOutside)
  document.removeEventListener('focusin', onOutside)
})
</script>

<template>
  <PageLink v-if="!os || !visitorOs" v-bind="$attrs" to="/install" @click="remember"><slot /></PageLink>

  <span v-else-if="os === 'macos'" ref="root" class="dl-choice" @keydown.esc="close">
    <button ref="trigger" v-bind="$attrs" type="button" :aria-expanded="open" :aria-label="label" @click="toggle"><slot /></button>
    <span v-if="open" class="dl-menu">
      <span class="dl-menu-title">{{ t('download.whichMac') }}</span>
      <a v-for="build in MAC_BUILDS" :key="build.arch" :href="build.url" download @click="close()">
        <span>{{ t(`download.mac_${build.arch}`) }}<small>{{ t(`download.mac_${build.arch}_hint`) }}</small></span>
        <span v-if="build.arch === macArch" class="dl-badge">{{ t('install.recommended') }}</span>
      </a>
    </span>
  </span>

  <a v-else v-bind="$attrs" :href="DOWNLOADS[os].url" download :aria-label="label" @click="remember"><slot /></a>
</template>
