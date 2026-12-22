[rustmius-dev] Debian SSH container 'rustmius-dev-ssh' already running on 127.0.0.1:2222 (user: dev, pass: dev).
# Rustmius Benchmark History

| Run | Date (UTC) | Commit | Rustmius | Disk (MB) | Idle PSS (MB) | Idle CPU (%) | 1 tab PSS | 5 tabs PSS | 10 tabs PSS | Termius 10 tabs PSS |
| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [`2026-12-22_initial`](runs/2026-12-22_initial/REPORT.md) | 2026-12-22 | `0cec860` | 3.3.0 | 17.57 | 113.62 | 1.63 | 147.88 | 281.78 | 447.05 | 787.94 |

## Latest Run Charts (`2026-12-22_initial`)

```mermaid
xychart-beta
  title "RAM Scaling — PSS (MB, lower is better)"
  x-axis ["Idle", "1 tab", "5 tabs", "10 tabs"]
  y-axis "PSS (MB)"
  bar [113.6, 147.9, 281.8, 447.1]
  bar [601.1, 630.8, 709.0, 787.9]
```

> Bar 1 = Rustmius, Bar 2 = Termius.

```mermaid
xychart-beta
  title "CPU Usage (%, lower is better)"
  x-axis ["Idle", "1 tab", "5 tabs", "10 tabs"]
  y-axis "CPU (%)"
  bar [1.63, 2.15, 3.30, 4.69]
  bar [67.47, 35.23, 34.42, 36.05]
```

> Bar 1 = Rustmius, Bar 2 = Termius.

## Rustmius Evolution Across Runs

```mermaid
xychart-beta
  title "Rustmius PSS Evolution (MB, lower is better)"
  x-axis ["2026-12-22_initial"]
  y-axis "PSS (MB)"
  line [113.6]
  line [447.1]
```

> Line 1 = Idle PSS, Line 2 = 10 tabs PSS.

> Each run directory contains `results.json` (metadata + metrics), `meta.json`, `results.csv`, and `REPORT.md`.
