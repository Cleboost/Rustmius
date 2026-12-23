<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import PageLink from '../components/PageLink.vue'

interface DecodedTicket {
  title: string
  mode: 'ro' | 'rw'
}

type ParsedShare =
  | { status: 'missing' }
  | { status: 'invalid' }
  | { status: 'valid'; rawTicket: string; title: string; mode: 'ro' | 'rw' }

function decodeTicket(encoded: string): DecodedTicket | null {
  const trimmed = encoded.trim()
  if (!trimmed || !/^[A-Za-z0-9\-_]+={0,2}$/.test(trimmed)) return null

  const normalized = trimmed.replace(/-/g, '+').replace(/_/g, '/')
  const remainder = normalized.length % 4
  if (remainder === 1) return null

  const padded =
    remainder === 0
      ? normalized
      : normalized.padEnd(normalized.length + (4 - remainder), '=')

  try {
    const binary = atob(padded)
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0))
    const json = new TextDecoder('utf-8', { fatal: true }).decode(bytes)
    const value: unknown = JSON.parse(json)

    if (typeof value !== 'object' || value === null || Array.isArray(value)) {
      return null
    }

    const record = value as Record<string, unknown>
    if (
      typeof record.addr !== 'object' ||
      record.addr === null ||
      Array.isArray(record.addr)
    ) {
      return null
    }
    if (typeof record.secret !== 'string' || record.secret.trim().length === 0) {
      return null
    }
    if (record.mode !== 'rw' && record.mode !== 'ro') {
      return null
    }

    const title = typeof record.title === 'string' ? record.title : ''
    return { title, mode: record.mode }
  } catch {
    return null
  }
}

const rawHash = ref('')
const launchAttempted = ref(false)
const copyLabel = ref('Copy rustmius:// link')

const parsed = computed<ParsedShare>(() => {
  const params = new URLSearchParams(rawHash.value)
  const rawTicket = (params.get('ticket') || params.get('t') || '').trim()
  if (!rawTicket) return { status: 'missing' }

  const decoded = decodeTicket(rawTicket)
  if (!decoded) return { status: 'invalid' }

  return {
    status: 'valid',
    rawTicket,
    title: decoded.title,
    mode: decoded.mode,
  }
})

const heading = computed(() =>
  launchAttempted.value
    ? 'Attempted to open Rustmius'
    : 'Opening shared terminal…',
)

const deepLink = computed(() =>
  parsed.value.status === 'valid'
    ? `rustmius://join#ticket=${parsed.value.rawTicket}`
    : '#',
)

async function copyDeepLink() {
  if (parsed.value.status !== 'valid') return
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

  if (parsed.value.status === 'valid') {
    launchAttempted.value = true
    window.location.href = deepLink.value
  }
})
</script>

<template>
  <main id="main" class="share-wrap">
    <section v-if="parsed.status === 'valid'" class="share-card">
      <div class="share-mark">
        <img class="on-dark" src="../assets/images/logo-mark-dark.svg" alt="" width="64" height="64" />
        <img class="on-light" src="../assets/images/logo-mark.svg" alt="" width="64" height="64" />
      </div>
      <h1>{{ heading }}</h1>
      <p class="share-text">
        We attempted to open Rustmius using the encrypted link fragment. Nothing
        in this link after <code>#</code> is sent to any server. If Rustmius did
        not open automatically, click <strong>Open in Rustmius</strong> below
        or copy the link.
      </p>

      <div class="share-meta">
        <span v-if="parsed.title" class="share-tag">{{ parsed.title }}</span>
        <span
          class="share-tag"
          :class="parsed.mode === 'rw' ? 'share-tag-rw' : 'share-tag-ro'"
        >
          {{ parsed.mode === 'rw' ? 'read-write' : 'read-only' }}
        </span>
      </div>

      <div class="share-actions">
        <a class="btn btn-primary btn-lg" :href="deepLink">Open in Rustmius</a>
        <button class="btn btn-outline btn-lg" type="button" @click="copyDeepLink">
          {{ copyLabel }}
        </button>
      </div>

      <p class="share-note">
        Don't have Rustmius yet?
        <a
          href="https://github.com/Cleboost/Rustmius/releases"
          target="_blank"
          rel="noopener noreferrer"
        >
          Download the latest release
        </a>
      </p>
    </section>

    <section v-else-if="parsed.status === 'invalid'" class="share-card">
      <div class="share-mark">
        <img class="on-dark" src="../assets/images/logo-mark-dark.svg" alt="" width="64" height="64" />
        <img class="on-light" src="../assets/images/logo-mark.svg" alt="" width="64" height="64" />
      </div>
      <h1>Invalid Sharing Ticket</h1>
      <p class="share-text">
        This sharing ticket is malformed or corrupted and cannot be opened. Ask
        the host to copy a fresh share link from their Rustmius tab.
      </p>
      <div class="share-actions">
        <PageLink class="btn btn-outline btn-lg" to="/">
          Back to rustmius.cleboost.com
        </PageLink>
      </div>
    </section>

    <section v-else class="share-card">
      <div class="share-mark">
        <img class="on-dark" src="../assets/images/logo-mark-dark.svg" alt="" width="64" height="64" />
        <img class="on-light" src="../assets/images/logo-mark.svg" alt="" width="64" height="64" />
      </div>
      <h1>Rustmius Terminal Sharing</h1>
      <p class="share-text">
        This link is missing a sharing ticket. Ask the host to copy a fresh
        share link from their Rustmius tab.
      </p>
      <div class="share-actions">
        <PageLink class="btn btn-outline btn-lg" to="/">
          Back to rustmius.cleboost.com
        </PageLink>
      </div>
    </section>
  </main>
</template>
