# Rustmius vs Termius Benchmark Report

| Scenario | Metric | Rustmius | Termius | Comparison |
| :--- | :--- | ---: | ---: | :--- |
| `disk` | `file_count` | 1.00 files | 185.00 files | **185.0× lower** (Rustmius) |
| `disk` | `size` | 17.57 MB | 436.49 MB | **24.8× lower** (Rustmius) |
| `idle` | `cpu_avg` | 1.63 % | 67.47 % | **41.4× lower** (Rustmius) |
| `idle` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `idle` | `pss_avg` | 113.62 MB | 601.07 MB | **5.3× lower** (Rustmius) |
| `idle` | `rss_avg` | 189.32 MB | 1239.29 MB | **6.5× lower** (Rustmius) |
| `ssh_10tabs` | `cpu_avg` | 4.69 % | 36.05 % | **7.7× lower** (Rustmius) |
| `ssh_10tabs` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `ssh_10tabs` | `pss_avg` | 447.05 MB | 787.94 MB | **1.8× lower** (Rustmius) |
| `ssh_10tabs` | `rss_avg` | 522.75 MB | 1436.57 MB | **2.7× lower** (Rustmius) |
| `ssh_1tab` | `cpu_avg` | 2.15 % | 35.23 % | **16.4× lower** (Rustmius) |
| `ssh_1tab` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `ssh_1tab` | `pss_avg` | 147.88 MB | 630.75 MB | **4.3× lower** (Rustmius) |
| `ssh_1tab` | `rss_avg` | 223.58 MB | 1272.79 MB | **5.7× lower** (Rustmius) |
| `ssh_5tabs` | `cpu_avg` | 3.30 % | 34.42 % | **10.4× lower** (Rustmius) |
| `ssh_5tabs` | `proc_count` | 1.00 procs | 11.00 procs | **11.0× lower** (Rustmius) |
| `ssh_5tabs` | `pss_avg` | 281.78 MB | 709.04 MB | **2.5× lower** (Rustmius) |
| `ssh_5tabs` | `rss_avg` | 357.48 MB | 1357.33 MB | **3.8× lower** (Rustmius) |

> Lower is better for size, file count, RAM (PSS/RSS), CPU%, process count, and elapsed time.

## Charts

![RAM Scaling — PSS](charts/ram_pss.svg)

![CPU Usage](charts/cpu_usage.svg)

![Disk Footprint](charts/disk_footprint.svg)
