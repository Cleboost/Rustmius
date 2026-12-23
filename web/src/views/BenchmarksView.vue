<script setup lang="ts">
import { useI18n } from '../composables/useI18n'
import { vReveal } from '../directives/reveal'

const { t, n } = useI18n()
</script>

<template>
  <main id="main">
    <section class="bench-page bench-section" aria-labelledby="bench-title">
      <div class="wrap">
        <header class="bench-page-head" v-reveal="'up'">
          <p class="bench-page-kicker">{{ t('bench.kicker') }}</p>
          <h1 class="bench-page-title" id="bench-title">{{ t('bench.pageTitle') }}</h1>
          <p class="bench-page-lede">{{ t('bench.lede') }}</p>
        </header>

        <div class="bench-sheet bench-sheet--compact">
          <div class="bench-sheet-bar">
            <a class="bench-run" href="https://github.com/Cleboost/Rustmius/blob/master/bench/results/runs/2026-12-22_initial/REPORT.md" target="_blank" rel="noopener noreferrer">{{ t('bench.runLink') }}</a>
            <span class="bench-versions">Rustmius 3.3.0 <span aria-hidden="true">/</span> Termius 9.43.1</span>
          </div>

          <div class="bench-compact">
            <div class="bench-summary">
              <p class="bench-kicker">{{ t('bench.installSize') }}</p>
              <p class="bench-figure"><span>{{ t('bench.diskValue') }}</span><span class="bench-times">×</span></p>
              <p class="bench-figure-caption">{{ t('bench.smallerOnDisk') }}</p>
              <p class="bench-pair">{{ t('bench.diskPair') }}</p>

              <dl class="bench-stats bench-stats--compact">
                <div class="bench-stat">
                  <dt>{{ t('bench.statMemoryLabel') }}</dt>
                  <dd>
                    <span class="bench-ratio">{{ t('bench.statMemoryRatio') }}</span>
                    <span class="bench-stat-desc">{{ t('bench.statMemoryNote') }}</span>
                    <span class="bench-stat-figures">{{ t('bench.statMemoryPair') }}</span>
                  </dd>
                </div>
                <div class="bench-stat">
                  <dt>{{ t('bench.statProcLabel') }}</dt>
                  <dd>
                    <span class="bench-ratio">{{ t('bench.statProcRatio') }}</span>
                    <span class="bench-stat-desc">{{ t('bench.statProcNote') }}</span>
                    <span class="bench-stat-figures">{{ t('bench.statProcPair') }}</span>
                  </dd>
                </div>
              </dl>
            </div>

            <div class="bench-results">
              <div class="bench-results-head">
                <h2 class="bench-results-title">{{ t('bench.keyMetrics') }}</h2>
                <span class="bench-results-note">{{ t('bench.lowerIsBetter') }}</span>
              </div>
              <div class="bench-table-wrap">
                <table class="bench-table">
                  <caption class="sr-only">{{ t('bench.tableCaption') }}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{{ t('bench.tableMetric') }}</th>
                      <th scope="col"><span class="bench-key-line rust"></span>Rustmius <span class="bench-col-ver">3.3.0</span></th>
                      <th scope="col"><span class="bench-key-line termius"></span>Termius <span class="bench-col-ver">9.43.1</span></th>
                      <th scope="col">{{ t('bench.tableResult') }}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr class="bench-group-row"><th scope="rowgroup" colspan="4">{{ t('bench.groupFootprint') }}</th></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricInstallSize') }}</span> <span class="bench-unit">MB</span></th><td>{{ n(17.57, 2) }}</td><td>{{ n(436.49, 2) }}</td><td class="bench-result">{{ t('bench.resultDiskSize') }}</td></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricFiles') }}</span></th><td>{{ n(1, 0) }}</td><td>{{ n(185, 0) }}</td><td class="bench-result">{{ t('bench.resultFiles') }}</td></tr>

                    <tr class="bench-group-row"><th scope="rowgroup" colspan="4">{{ t('bench.groupIdle') }}</th></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricPss') }}</span> <span class="bench-unit">MB</span></th><td>{{ n(113.62, 2) }}</td><td>{{ n(601.07, 2) }}</td><td class="bench-result">{{ t('bench.resultIdlePss') }}</td></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricRss') }}</span> <span class="bench-unit">MB</span></th><td>{{ n(189.32, 2) }}</td><td>{{ n(1239.29, 2) }}</td><td class="bench-result">{{ t('bench.resultIdleRss') }}</td></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricProcesses') }}</span></th><td>{{ n(1, 0) }}</td><td>{{ n(11, 0) }}</td><td class="bench-result">{{ t('bench.resultIdleProcesses') }}</td></tr>

                    <tr class="bench-group-row"><th scope="rowgroup" colspan="4">{{ t('bench.group10Tabs') }}</th></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricPss') }}</span> <span class="bench-unit">MB</span></th><td>{{ n(447.05, 2) }}</td><td>{{ n(787.94, 2) }}</td><td class="bench-result">{{ t('bench.result10Pss') }}</td></tr>
                    <tr><th scope="row"><span>{{ t('bench.metricRss') }}</span> <span class="bench-unit">MB</span></th><td>{{ n(522.75, 2) }}</td><td>{{ n(1436.57, 2) }}</td><td class="bench-result">{{ t('bench.result10Rss') }}</td></tr>
                  </tbody>
                </table>
              </div>
            </div>
          </div>

          <div class="bench-sheet-foot">
            <p class="bench-conditions-line">{{ t('bench.conditions') }}</p>
            <p><strong>PSS</strong> <span>{{ t('bench.pssExplanation') }}</span> <strong>RSS</strong> <span>{{ t('bench.rssExplanation') }}</span> <span>{{ t('bench.lowerSentence') }}</span></p>
            <p>{{ t('bench.cpuNote') }}</p>
            <p class="bench-sources"><a href="https://github.com/Cleboost/Rustmius/blob/master/bench/README.md" target="_blank" rel="noopener noreferrer">{{ t('bench.method') }}</a><span>·</span><a href="https://github.com/Cleboost/Rustmius/blob/master/bench/results/REPORT.md" target="_blank" rel="noopener noreferrer">{{ t('bench.rawReport') }}</a><span>·</span><a href="https://github.com/Cleboost/Rustmius/blob/master/bench/results/HISTORY.md" target="_blank" rel="noopener noreferrer">{{ t('bench.history') }}</a></p>
          </div>
        </div>
      </div>
    </section>
  </main>
</template>
