# Rustmius vs Termius Benchmark Report (`2026-12-26_v3.4.2`)

| Scenario | Metric | Rustmius | Termius | Comparison |
| :--- | :--- | ---: | ---: | :--- |
| `disk` | `file_count` | 1.00 files | 185.00 files | **185.0× lower** (Rustmius) |
| `disk` | `size` | 22.92 MB | 436.49 MB | **19.0× lower** (Rustmius) |
| `idle` | `cpu_avg` | 0.00 % | 67.47 % | **∞ lower** (Rustmius) |
| `idle` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `idle` | `pss_avg` | 55.66 MB | 601.07 MB | **10.8× lower** (Rustmius) |
| `idle` | `rss_avg` | 133.17 MB | 1239.29 MB | **9.3× lower** (Rustmius) |
| `ssh_10tabs` | `cpu_avg` | 0.00 % | 36.05 % | **∞ lower** (Rustmius) |
| `ssh_10tabs` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `ssh_10tabs` | `pss_avg` | 389.20 MB | 787.94 MB | **2.0× lower** (Rustmius) |
| `ssh_10tabs` | `rss_avg` | 466.75 MB | 1436.57 MB | **3.1× lower** (Rustmius) |
| `ssh_1tab` | `cpu_avg` | 0.00 % | 35.23 % | **∞ lower** (Rustmius) |
| `ssh_1tab` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `ssh_1tab` | `pss_avg` | 89.43 MB | 630.75 MB | **7.1× lower** (Rustmius) |
| `ssh_1tab` | `rss_avg` | 166.98 MB | 1272.79 MB | **7.6× lower** (Rustmius) |
| `ssh_5tabs` | `cpu_avg` | 0.00 % | 34.42 % | **∞ lower** (Rustmius) |
| `ssh_5tabs` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `ssh_5tabs` | `pss_avg` | 223.73 MB | 709.04 MB | **3.2× lower** (Rustmius) |
| `ssh_5tabs` | `rss_avg` | 301.32 MB | 1357.33 MB | **4.5× lower** (Rustmius) |

> Lower is better for size, file count, RAM (PSS/RSS), CPU%, process count, and elapsed time.
> CPU measured via `/proc/<pid>/stat` delta over 10s after 10s settle (`delta_ticks=0` on all scenarios). Termius baseline rows are reused from `2026-12-22_initial`.
