<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'

const rawHash = ref('')
const heading = ref('Opening shared terminal…')
const copyLabel = ref('Copy rustmius:// link')

const parsed = computed(() => {
  const params = new URLSearchParams(rawHash.value)
  const ticket = params.get('ticket') || params.get('t') || ''
  const title = params.get('title') || ''
  const mode = params.get('mode') === 'rw' ? 'rw' : 'ro'
  return { ticket, title, mode }
})

const deepLink = computed(() =>
  parsed.value.ticket ? `rustmius://join#${rawHash.value}` : '#',
)

async function copyDeepLink() {
  if (!parsed.value.ticket) return
  try {
    await navigator.clipboard.writeText(deepLink.value)
    copyLabel.value = 'Copied!'
    setTimeout(() => {
      copyLabel.value = 'Copy rustmius:// link'
    }, 1800)
  } catch {
    copyLabel.value = 'Copy failed'
  }
}

onMounted(() => {
  const hash = window.location.hash.startsWith('#')
    ? window.location.hash.slice(1)
    : ''
  rawHash.value = hash

  if (parsed.value.ticket) {
    setTimeout(() => {
      window.location.href = deepLink.value
      heading.value = 'Ready to join'
    }, 120)
  }
})
</script>

<template>
  <main class="container share-wrap">
    <section v-if="parsed.ticket" class="share-card">
      <div class="share-icon">🔗</div>
      <h1>{{ heading }}</h1>
      <p class="status-text">
        Launching Rustmius using the encrypted link fragment. Nothing in this
        link after <code>#</code> is sent to any server.
      </p>

      <div class="share-meta">
        <span v-if="parsed.title" class="badge">{{ parsed.title }}</span>
        <span
          class="badge"
          :class="parsed.mode === 'rw' ? 'badge-rw' : 'badge-ro'"
        >
          {{ parsed.mode === 'rw' ? 'read-write' : 'read-only' }}
        </span>
      </div>

      <div class="share-actions">
        <a class="btn btn-primary" :href="deepLink">Open in Rustmius</a>
        <button class="btn btn-secondary" type="button" @click="copyDeepLink">
          {{ copyLabel }}
        </button>
      </div>

      <p class="share-note">
        Don't have Rustmius yet?
        <a
          href="https://github.com/Cleboost/Rustmius/releases"
          target="_blank"
          rel="noreferrer"
        >
          Download the latest release
        </a>
      </p>
    </section>

    <section v-else class="share-card">
      <div class="share-icon">🦀</div>
      <h1>Rustmius Terminal Sharing</h1>
      <p class="status-text" style="margin: 0.75rem 0 1.5rem">
        This link is missing a sharing ticket. Ask the host to copy a fresh
        share link from their Rustmius tab.
      </p>
      <div class="share-actions">
        <RouterLink class="btn btn-secondary" to="/">
          Back to rustmius.cleboost.com
        </RouterLink>
      </div>
    </section>
  </main>
</template>
