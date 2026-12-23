<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { scrollToPath } from '../router/scroll'

/* An internal link. Unlike RouterLink, it also scrolls when the address does not change. */
const props = defineProps<{ to: string }>()

const route = useRoute()
const router = useRouter()

const target = computed(() => router.resolve(props.to))
const isCurrent = computed(() => target.value.name !== 'home' && target.value.path === route.path)

function follow(event: MouseEvent) {
  if (event.defaultPrevented || event.button !== 0) return
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
  event.preventDefault()
  if (target.value.path === route.path) scrollToPath(route.path)
  else void router.push(props.to)
}
</script>

<template>
  <a :href="target.href" :aria-current="isCurrent ? 'page' : undefined" @click="follow"><slot /></a>
</template>
