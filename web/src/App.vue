<script setup lang="ts">
import { RouterLink, RouterView } from 'vue-router'
</script>

<template>
  <header class="container nav">
    <RouterLink class="brand" to="/">
      <span class="brand-badge">🦀</span>
      <span>Rustmius</span>
    </RouterLink>
    <nav class="nav-links">
      <RouterLink to="/#features">Features</RouterLink>
      <RouterLink to="/#install">Install</RouterLink>
      <RouterLink to="/share">Share</RouterLink>
      <a
        href="https://github.com/Cleboost/Rustmius"
        target="_blank"
        rel="noreferrer"
      >
        GitHub
      </a>
    </nav>
  </header>

  <RouterView />

  <footer class="container footer">
    <span>© Rustmius · Licensed under AGPL-3.0-or-later</span>
    <a
      href="https://github.com/Cleboost/Rustmius"
      target="_blank"
      rel="noreferrer"
    >
      github.com/Cleboost/Rustmius
    </a>
  </footer>
</template>
