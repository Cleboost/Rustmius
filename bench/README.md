# Rustmius vs Termius Benchmark Suite

Complete, reproducible benchmark suite comparing **Rustmius** (native Rust: `eframe`/`egui` + `alacritty_terminal` + `russh`/`russh-sftp` + `tokio`) against **Termius** (Electron: Chromium + Node.js + xterm.js).

## Directory Structure

```text
bench/
├── README.md               # This guide (methodology & step-by-step)
├── bench.sh                # Main measurement script (specs, disk, RAM/PSS, CPU)
├── generate_workloads.sh   # Generates reproducible text, ANSI, and SFTP payloads
└── report.py               # Generates a Markdown comparison report from CSV results
```

Generated artifacts (`bench/workloads/` and `bench/results/`) are local outputs and should not be committed.

---

## 1. Prerequisites

* `rustmius` built in release mode:
  ```bash
  cargo build --release
  ```
* `termius` installed on the same machine.
* A local SSH server on `localhost` (eliminates network jitter). You can reuse the repo's container:
  ```bash
  ./dev/start-ssh-container.sh
  ```
  (Remember to stop it afterwards with `./dev/stop-ssh-container.sh`.)
* Standard Linux tools: `bash`, `python3`, `bc` (optional), `ps`, `awk`, `du`, `find`.

---

## 2. Generate Benchmark Workloads

```bash
./bench/generate_workloads.sh
```

This creates reproducible payloads inside `bench/workloads/`:
* `big_text.txt` — 50 MB plain text file for `cat` throughput.
* `ansi_color.txt` — 50,000 lines of 24-bit Truecolor ANSI escape sequences.
* `sftp_big.bin` — 500 MB binary file for SFTP bulk transfer.
* `sftp_small/` — 2,000 × 4 KB files for SFTP metadata/latency stress testing.
* `run_terminal_bench.sh` — helper script you can run **inside** both terminals to time rendering throughput identically.

---

## 3. Run Automated Measurements

### A. System specs + binary/disk footprint
```bash
./bench/bench.sh --env
./bench/bench.sh --disk --rustmius-bin ./target/release/rustmius --termius-bin /path/to/termius
```

### B. Memory (PSS & RSS) and CPU sampling
Because Termius is Electron-based, it spawns multiple processes (main, renderer, GPU, utility). Always measure **PSS (Proportional Set Size)** across the **entire process tree**, not just the main PID's RSS.

Run the following scenario identically in **Rustmius**, then in **Termius**:

1. **Idle (no tabs open)**
   ```bash
   ./bench/bench.sh --sample --app rustmius --scenario idle --duration 10
   ```
2. **1 active SSH session (idle)**
   ```bash
   ./bench/bench.sh --sample --app rustmius --scenario ssh_1tab --duration 10
   ```
3. **5 SSH sessions open**
   ```bash
   ./bench/bench.sh --sample --app rustmius --scenario ssh_5tabs --duration 10
   ```
4. **10 SSH sessions open**
   ```bash
   ./bench/bench.sh --sample --app rustmius --scenario ssh_10tabs --duration 10
   ```
5. **Post-burst (after running `run_terminal_bench.sh`)**
   ```bash
   ./bench/bench.sh --sample --app rustmius --scenario post_burst --duration 10
   ```

Repeat the exact same commands with `--app termius`.

> **Tip**: Pass `--match <substring>` if your Termius binary/process name differs (defaults to `rustmius` and `termius`).

---

## 4. In-Terminal Throughput Benchmarks

Open a single SSH session to `localhost` in each client, maximize the window to the **exact same size** (e.g., 120×36), and run:

```bash
bash /path/to/Rustmius/bench/workloads/run_terminal_bench.sh
```

Record the printed wall-clock durations (`seq_1m`, `cat_50m`, `ansi_50k`) for both apps.

---

## 5. Optional High-Impact Manual Tests

### Cold & Warm Startup
* **Cold start**: clear page cache first (`echo 3 | sudo tee /proc/sys/vm/drop_caches`), then time launch to first usable frame.
* **Warm start**: launch 5 times, keep median and p95.

### Input-to-Photon Latency
* Record your screen with a 120/240 fps camera while pressing a key in an idle SSH session.
* Count frames between key event and glyph rendered on screen.

### SFTP Transfer (`russh-sftp` vs Termius SFTP)
* Upload/download `bench/workloads/sftp_big.bin` (500 MB) and `bench/workloads/sftp_small/` (2,000 files) over `localhost`.
* Measure wall-clock time (MB/s for bulk, files/s for small files).

### Idle Power & Wake-ups
* Leave 1 idle SSH session open for 5 minutes.
* Measure average CPU% and wake-ups/sec via `pidstat` or `powertop`.

---

## 6. Generate the Markdown Report

```bash
python3 ./bench/report.py bench/results/results.csv > bench/results/REPORT.md
```

This outputs a clean Markdown report with:
* System & environment summary
* Side-by-side comparison tables
* Automatic speedup / memory reduction ratios (`×`)
