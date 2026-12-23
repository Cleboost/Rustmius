<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useTemplateRef } from 'vue'
import { useI18n } from '../composables/useI18n'

const props = defineProps<{ id: string; label: string; command: string }>()

const { t } = useI18n()

const code = useTemplateRef('code')
const state = ref<'copy' | 'copied' | 'selected'>('copy')
const text = computed(() => t(`common.${state.value}`))
let timer = 0

async function copy() {
  try {
    await navigator.clipboard.writeText(props.command)
    state.value = 'copied'
  } catch {
    /* No clipboard access: select the command so that Ctrl+C works. */
    if (code.value) window.getSelection()?.selectAllChildren(code.value)
    state.value = 'selected'
  }
  clearTimeout(timer)
  timer = window.setTimeout(() => (state.value = 'copy'), 1600)
}

onBeforeUnmount(() => clearTimeout(timer))
</script>

<template>
  <p class="cmd-label" :id="id">{{ label }}</p>
  <div class="code-wrap">
    <pre><code ref="code">{{ command }}</code></pre>
    <button class="copy-btn" type="button" :aria-describedby="id" @click="copy">{{ text }}</button>
  </div>
</template>
