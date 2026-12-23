<script setup lang="ts">
</script>

<template>
  <main class="container">
    <section class="hero">
      <div class="pill">Open Source · Pure Rust · AGPL-3.0</div>
      <h1>Fast, native SSH.<br />Zero Electron bloat.</h1>
      <p>
        Rustmius is a modern SSH client and host manager inspired by Termius,
        built in pure Rust with <code>egui</code>, <code>russh</code>, and
        <code>alacritty_terminal</code>.
      </p>
      <div class="hero-actions">
        <a
          class="btn btn-primary"
          href="https://github.com/Cleboost/Rustmius/releases"
          target="_blank"
          rel="noreferrer"
        >
          Download Latest Release
        </a>
        <a
          class="btn btn-secondary"
          href="https://github.com/Cleboost/Rustmius"
          target="_blank"
          rel="noreferrer"
        >
          View on GitHub
        </a>
      </div>
    </section>

    <section id="features" class="section">
      <h2 class="section-title">Features</h2>
      <div class="grid">
        <article class="card">
          <h3>Native Pure-Rust SSH</h3>
          <p>
            Powered by <code>russh</code> with SSH Agent support, private keys,
            password auth, and automatic remote OS detection.
          </p>
        </article>
        <article class="card">
          <h3>High-Performance Terminal</h3>
          <p>
            Built on <code>alacritty_terminal</code> with truecolor ANSI, smart
            copy/paste, customizable fonts, and crisp Unicode Braille rendering.
          </p>
        </article>
        <article class="card">
          <h3>E2E Encrypted Sync Vault</h3>
          <p>
            Optional sync across machines via a private GitHub Gist encrypted
            locally with AES-256-GCM + Argon2id.
          </p>
        </article>
        <article class="card">
          <h3>P2P Terminal Sharing</h3>
          <p>
            Share an active tab with a link. Opening it in a browser launches
            Rustmius directly via <code>rustmius://</code> with no relay server
            to host.
          </p>
        </article>
      </div>
    </section>

    <section id="install" class="section">
      <h2 class="section-title">Install</h2>
      <div class="grid">
        <article class="card">
          <h3>Arch Linux (AUR)</h3>
          <pre class="code">yay -S rustmius-bin</pre>
        </article>
        <article class="card">
          <h3>Nix / NixOS</h3>
          <pre class="code">nix run github:Cleboost/Rustmius/cachix</pre>
        </article>
        <article class="card">
          <h3>Standalone Binary</h3>
          <pre class="code">chmod +x rustmius && ./rustmius</pre>
        </article>
      </div>
    </section>
  </main>
</template>
