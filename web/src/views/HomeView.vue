<script setup lang="ts">
import BenchmarkTeaser from '../components/home/BenchmarkTeaser.vue'
import FeatureTour from '../components/home/FeatureTour.vue'
import HeroSection from '../components/home/HeroSection.vue'
import InstallSection from '../components/home/InstallSection.vue'
import MultiplayerSection from '../components/home/MultiplayerSection.vue'
import OpenSourceSection from '../components/home/OpenSourceSection.vue'
import PromiseStrip from '../components/home/PromiseStrip.vue'
import SecuritySection from '../components/home/SecuritySection.vue'
</script>

<template>
  <main id="main">
    <HeroSection />
    <PromiseStrip />
    <FeatureTour />
    <MultiplayerSection />
    <BenchmarkTeaser />
    <SecuritySection />
    <InstallSection />
    <OpenSourceSection />
  </main>
</template>
