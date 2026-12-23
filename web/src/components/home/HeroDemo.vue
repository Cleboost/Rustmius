<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from '../../composables/useI18n'
import type { DemoPlayer } from '../../types/rustmius-demo'

const { t } = useI18n()

const chapterKeys = ['hero.demoHosts', 'hero.demoConnect', 'hero.demoTerminal', 'hero.demoSftp']

const frame = useTemplateRef('frame')
const player = shallowRef<DemoPlayer>()
const chapter = ref(-1)
const playing = ref(false)
const inControl = ref(false)

/* The engine is a plain script in public/demo, loaded once and only on this page. */
const base = import.meta.env.BASE_URL
let loading: Promise<void> | undefined

const addScript = (name: string) =>
  new Promise<void>((resolve, reject) => {
    const script = document.createElement('script')
    script.src = `${base}demo/${name}`
    script.onload = () => resolve()
    script.onerror = () => reject(new Error(`Cannot load ${name}`))
    document.head.append(script)
  })

async function loadEngine() {
  if (window.RustmiusDemo) return
  const styles = new Promise<void>((resolve, reject) => {
    const link = document.createElement('link')
    link.rel = 'stylesheet'
    link.href = `${base}demo/rustmius-demo.css`
    link.onload = () => resolve()
    link.onerror = () => reject(new Error('Cannot load rustmius-demo.css'))
    /* First in the page, so the site's own styles win on the frame. */
    document.head.prepend(link)
  })
  await Promise.all([styles, addScript('btop-frames.js'), addScript('rustmius-demo.js')])
}

/*
 * On arrival the fold cuts the window, which leans back. Scrolling brings it in and stands it
 * up; it is flat once it is whole on screen, or as soon as someone uses it, so clicks and
 * drags are exact. The tour starts when it is nearly upright.
 */
const wide = window.matchMedia('(min-width: 1021px) and (prefers-reduced-motion: no-preference)')
let inUse = false

function lean() {
  const el = frame.value
  if (!el) return
  let bottom = el.offsetHeight + 24
  for (let node: HTMLElement | null = el; node; node = node.offsetParent as HTMLElement | null) {
    bottom += node.offsetTop
  }
  const distance = Math.max(180, bottom - window.innerHeight)
  const tilt = wide.matches && !inUse ? 1 - Math.min(1, Math.max(0, window.scrollY / distance)) : 0
  el.style.setProperty('--tilt', tilt.toFixed(3))
  if (tilt < 0.6) player.value?.start()
}

function use(value: boolean) {
  inUse = value
  lean()
}

onMounted(async () => {
  window.addEventListener('scroll', lean, { passive: true })
  window.addEventListener('resize', lean, { passive: true })
  wide.addEventListener('change', lean)
  lean()

  try {
    await (loading ??= loadEngine())
  } catch (error) {
    /* The still picture stays in place. */
    loading = undefined
    console.warn(error)
    return
  }
  /* The visitor may have left the page while it was loading. */
  if (!frame.value || !window.RustmiusDemo) return

  frame.value.replaceChildren()
  player.value = window.RustmiusDemo.mount(frame.value, {
    wait: true,
    onChapter: (index) => (chapter.value = index),
    onState: (state) => {
      playing.value = state.playing
      inControl.value = state.mode === 'user'
      if (inControl.value) chapter.value = -1
    },
  })
  lean()
})

onBeforeUnmount(() => {
  window.removeEventListener('scroll', lean)
  window.removeEventListener('resize', lean)
  wide.removeEventListener('change', lean)
  player.value?.destroy()
})
</script>

<template>
  <figure class="hero-demo">
    <!-- The engine owns what is inside this frame once it is mounted. -->
    <div
      ref="frame"
      class="shot hero-shot"
      role="group"
      data-demo
      :aria-label="t('hero.demoLabel')"
      @pointerdown="use(true)"
      @focusin="use(true)"
      @pointerleave="use(frame?.matches(':focus-within') ?? false)"
      @focusout="use(frame?.matches(':hover') ?? false)"
    >
      <img src="../../assets/images/demo-poster.webp" alt="" width="2000" height="1280" />
    </div>
    <figcaption class="demo-bar" :hidden="!player">
      <button
        class="demo-toggle"
        type="button"
        data-demo-toggle
        :data-state="playing ? 'playing' : 'paused'"
        :aria-label="t(playing ? 'a11y.pauseVideo' : 'a11y.playVideo')"
        :title="t(playing ? 'a11y.pauseVideo' : 'a11y.playVideo')"
        @click="player?.toggle()"
      >
        <svg class="demo-icon-pause" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M8 5v14M16 5v14" /></svg>
        <svg class="demo-icon-play" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M8 5.5v13l10.5-6.5Z" /></svg>
      </button>
      <div class="demo-chapters">
        <button
          v-for="(key, index) in chapterKeys"
          :key="key"
          type="button"
          :class="{ 'is-active': index === chapter }"
          :data-demo-chapter="index"
          @click="player?.play(index)"
        >{{ t(key) }}</button>
      </div>
      <span class="demo-hint"><span>{{ t(inControl ? 'hero.demoUser' : 'hero.demoHint') }}</span></span>
    </figcaption>
  </figure>
</template>
