<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import { LOCALES, useI18n, type Locale } from '../composables/useI18n'

const props = defineProps<{ variant: 'header' | 'mobile' }>()

const { t, locale, code, setLocale } = useI18n()

const root = useTemplateRef('root')
const trigger = useTemplateRef('trigger')
const menu = useTemplateRef('menu')
const open = ref(false)
const active = ref(0)

const optionId = (id: Locale) => `lang-option-${props.variant}-${id}`

async function show() {
  if (open.value) return
  active.value = LOCALES.findIndex((item) => item.id === locale.value)
  open.value = true
  await nextTick()
  menu.value?.focus({ preventScroll: true })
}

function close(restoreFocus = false) {
  open.value = false
  if (restoreFocus) trigger.value?.focus()
}

function choose(id: Locale) {
  close(true)
  setLocale(id)
}

function onMenuKeydown(event: KeyboardEvent) {
  const last = LOCALES.length - 1
  if (event.key === 'Tab') return close(true)
  if (event.key === 'ArrowDown') active.value = active.value === last ? 0 : active.value + 1
  else if (event.key === 'ArrowUp') active.value = active.value === 0 ? last : active.value - 1
  else if (event.key === 'Home') active.value = 0
  else if (event.key === 'End') active.value = last
  else if (event.key === 'Enter' || event.key === ' ') choose(LOCALES[active.value]!.id)
  else if (event.key === 'Escape') {
    event.stopPropagation()
    close(true)
  } else return
  event.preventDefault()
}

const onOutside = (event: PointerEvent) => {
  if (!root.value?.contains(event.target as Node)) close()
}

onMounted(() => document.addEventListener('pointerdown', onOutside))
onBeforeUnmount(() => document.removeEventListener('pointerdown', onOutside))
</script>

<template>
  <div ref="root" class="lang-picker" :class="[`${variant}-lang`, { 'is-open': open }]">
    <button
      ref="trigger"
      class="lang-trigger"
      type="button"
      aria-haspopup="listbox"
      :aria-expanded="open"
      :aria-controls="`lang-menu-${variant}`"
      @click="open ? close() : show()"
      @keydown.down.prevent="show"
      @keydown.up.prevent="show"
    >
      <span class="lang-trigger-label" :class="{ 'sr-only': variant === 'header' }">{{ t('a11y.language') }}</span>
      <span class="lang-current">{{ code }}</span>
      <svg class="lang-chevron" viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 6 8 10.5 12.5 6" /></svg>
    </button>
    <div
      :id="`lang-menu-${variant}`"
      ref="menu"
      class="lang-menu"
      role="listbox"
      tabindex="-1"
      :aria-label="t('a11y.language')"
      :aria-activedescendant="open ? optionId(LOCALES[active]!.id) : undefined"
      :hidden="!open"
      @keydown="onMenuKeydown"
    >
      <div
        v-for="(item, index) in LOCALES"
        :id="optionId(item.id)"
        :key="item.id"
        class="lang-option"
        :class="{ 'is-selected': item.id === locale, 'is-active': open && index === active }"
        role="option"
        :aria-selected="item.id === locale"
        @click="choose(item.id)"
      >
        <span class="lang-code">{{ item.code }}</span><span class="lang-name" :lang="item.id">{{ item.name }}</span>
        <svg class="lang-check" viewBox="0 0 16 16" aria-hidden="true"><path d="m3 8.5 3.1 3L13 4.5" /></svg>
      </div>
    </div>
  </div>
</template>
