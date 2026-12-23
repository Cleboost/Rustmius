<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from 'vue'
import { useTheme } from '../../composables/useTheme'

/* Faint dust behind the headline. Dark theme only, and never under reduced motion. */
const canvas = useTemplateRef('canvas')
const { theme } = useTheme()
const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)')

let context: CanvasRenderingContext2D | null = null
let width = 0
let height = 0
let frame = 0
let lastDraw = 0
let visible = false
let stars: {
  x: number
  y: number
  depth: number
  size: number
  alpha: number
  phase: number
  speed: number
  accent: boolean
}[] = []

let seed = 9271
const random = () => {
  seed = (seed * 1664525 + 1013904223) >>> 0
  return seed / 4294967296
}

function makeStars() {
  const count = Math.min(88, Math.max(24, Math.round((width * height) / 26000)))
  stars = Array.from({ length: count }, () => ({
    x: random(),
    y: random(),
    depth: 0.25 + random() * 0.75,
    size: 0.55 + random() * 1.15,
    alpha: 0.08 + random() * 0.3,
    phase: random() * Math.PI * 2,
    speed: 0.25 + random() * 0.9,
    accent: random() < 0.2,
  }))
}

function draw(time: number) {
  frame = requestAnimationFrame(draw)
  if (!context || time - lastDraw < 33) return
  lastDraw = time
  const t = time * 0.001
  context.clearRect(0, 0, width, height)
  for (const star of stars) {
    const drift = Math.sin(t * 0.18 + star.phase) * 2.2 * star.depth
    const twinkle = 0.68 + Math.sin(t * star.speed + star.phase) * 0.32
    const x = (((star.x * width + drift) % width) + width) % width
    const y = (((star.y * height - window.scrollY * 0.06 * star.depth + drift) % height) + height) % height
    const colour = star.accent ? '94, 161, 214' : '226, 230, 233'
    context.fillStyle = `rgba(${colour}, ${star.alpha * twinkle})`
    context.fillRect(x, y, star.size, star.size)
  }
}

function update() {
  const wanted = visible && theme.value === 'dark' && !reduceMotion.matches
  if (wanted && !frame) frame = requestAnimationFrame(draw)
  if (!wanted && frame) {
    cancelAnimationFrame(frame)
    frame = 0
  }
}

function resize() {
  const el = canvas.value
  if (!el || !context) return
  const rect = el.getBoundingClientRect()
  width = Math.max(1, Math.round(rect.width))
  height = Math.max(1, Math.round(rect.height))
  const ratio = Math.min(window.devicePixelRatio || 1, 1.5)
  el.width = Math.round(width * ratio)
  el.height = Math.round(height * ratio)
  context.setTransform(ratio, 0, 0, ratio, 0, 0)
  makeStars()
}

const sizes = new ResizeObserver(resize)
const sight = new IntersectionObserver((entries) => {
  visible = entries.some((entry) => entry.isIntersecting)
  update()
})

watch(theme, update)

onMounted(() => {
  if (!canvas.value) return
  context = canvas.value.getContext('2d')
  sizes.observe(canvas.value)
  sight.observe(canvas.value)
  reduceMotion.addEventListener('change', update)
})

onBeforeUnmount(() => {
  cancelAnimationFrame(frame)
  sizes.disconnect()
  sight.disconnect()
  reduceMotion.removeEventListener('change', update)
})
</script>

<template>
  <canvas ref="canvas" class="hero-particles" aria-hidden="true"></canvas>
</template>
