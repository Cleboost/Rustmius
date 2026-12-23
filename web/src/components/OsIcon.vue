<script setup lang="ts">
import apple from '../assets/icons/apple.svg'
import linux from '../assets/icons/linux.svg'
import windows from '../assets/icons/windows.svg'
import type { Os } from '../composables/usePlatform'

defineProps<{ os: Os }>()

const icons: Record<Os, string> = { linux, macos: apple, windows }
</script>

<template>
  <img :src="icons[os]" alt="" />
</template>
