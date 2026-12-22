#!/usr/bin/env python3
"""Generate bench/results/HISTORY.md tracking Rustmius benchmark evolution across runs."""

import csv
import json
import sys
from pathlib import Path


def load_csv_map(csv_path: Path):
    out = {}
    if not csv_path.is_file():
        return out
    with csv_path.open(newline="", encoding="utf-8") as f:
        for row in csv.DictReader(f):
            key = (row["app"].strip().lower(), row["scenario"].strip(), row["metric"].strip())
            try:
                out[key] = float(row["value"])
            except ValueError:
                pass
    return out


def fmt(val, unit=""):
    if val is None:
        return "—"
    return f"{val:.2f}{unit}"


def main() -> int:
    runs_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("bench/results/runs")
    if not runs_dir.is_dir():
        print(f"Error: directory not found: {runs_dir}", file=sys.stderr)
        return 1

    run_dirs = sorted(p for p in runs_dir.iterdir() if p.is_dir())
    if not run_dirs:
        print("No benchmark runs found.", file=sys.stderr)
        return 1

    print("# Rustmius Benchmark History\n")
    print("| Run | Date (UTC) | Commit | Rustmius | Disk (MB) | Idle PSS (MB) | Idle CPU (%) | 1 tab PSS | 5 tabs PSS | 10 tabs PSS | Termius 10 tabs PSS |")
    print("| :--- | :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")

    rows = []
    for rdir in run_dirs:
        json_path = rdir / "results.json"
        if json_path.is_file():
            payload = json.loads(json_path.read_text(encoding="utf-8"))
            meta = payload.get("meta", {})
            data = {}
            for app, scenarios in payload.get("metrics", {}).items():
                for scenario, metrics in scenarios.items():
                    for metric, entry in metrics.items():
                        val = entry["value"] if isinstance(entry, dict) else entry
                        data[(app, scenario, metric)] = float(val)
        else:
            meta_path = rdir / "meta.json"
            meta = json.loads(meta_path.read_text(encoding="utf-8")) if meta_path.is_file() else {}
            data = load_csv_map(rdir / "results.csv")

        date = meta.get("date", "—")[:10]
        commit = meta.get("git_commit", "—")[:7]
        version = meta.get("rustmius_version", "—")

        disk = fmt(data.get(("rustmius", "disk", "size")))
        idle_pss = fmt(data.get(("rustmius", "idle", "pss_avg")))
        idle_cpu = fmt(data.get(("rustmius", "idle", "cpu_avg")))
        t1_pss = fmt(data.get(("rustmius", "ssh_1tab", "pss_avg")))
        t5_pss = fmt(data.get(("rustmius", "ssh_5tabs", "pss_avg")))
        t10_pss = fmt(data.get(("rustmius", "ssh_10tabs", "pss_avg")))
        term10_pss = fmt(data.get(("termius", "ssh_10tabs", "pss_avg")))

        rows.append((rdir.name, data, meta))
        print(
            f"| [`{rdir.name}`](runs/{rdir.name}/REPORT.md) | {date} | `{commit}` | {version} "
            f"| {disk} | {idle_pss} | {idle_cpu} | {t1_pss} | {t5_pss} | {t10_pss} | {term10_pss} |"
        )

    latest_name, latest_data, _ = rows[-1]
    scenarios = ["idle", "ssh_1tab", "ssh_5tabs", "ssh_10tabs"]
    r_pss = [latest_data.get(("rustmius", s, "pss_avg"), 0) for s in scenarios]
    t_pss = [latest_data.get(("termius", s, "pss_avg"), 0) for s in scenarios]
    r_cpu = [latest_data.get(("rustmius", s, "cpu_avg"), 0) for s in scenarios]
    t_cpu = [latest_data.get(("termius", s, "cpu_avg"), 0) for s in scenarios]

    print(f"\n## Latest Run Charts (`{latest_name}`)\n")
    paired_labels = []
    paired_pss = []
    paired_cpu = []
    for label, s in [("Idle", "idle"), ("1 tab", "ssh_1tab"), ("5 tabs", "ssh_5tabs"), ("10 tabs", "ssh_10tabs")]:
        paired_labels.extend([f'"{label} (R)"', f'"{label} (T)"'])
        paired_pss.extend([
            f"{latest_data.get(('rustmius', s, 'pss_avg'), 0):.1f}",
            f"{latest_data.get(('termius', s, 'pss_avg'), 0):.1f}",
        ])
        paired_cpu.extend([
            f"{latest_data.get(('rustmius', s, 'cpu_avg'), 0):.2f}",
            f"{latest_data.get(('termius', s, 'cpu_avg'), 0):.2f}",
        ])

    print("```mermaid")
    print("xychart-beta")
    print('  title "RAM Scaling — PSS (MB, lower is better)"')
    print(f"  x-axis [{', '.join(paired_labels)}]")
    print('  y-axis "PSS (MB)"')
    print(f"  bar [{', '.join(paired_pss)}]")
    print("```\n")
    print("> `(R)` = Rustmius, `(T)` = Termius.\n")

    print("```mermaid")
    print("xychart-beta")
    print('  title "CPU Usage (%, lower is better)"')
    print(f"  x-axis [{', '.join(paired_labels)}]")
    print('  y-axis "CPU (%)"')
    print(f"  bar [{', '.join(paired_cpu)}]")
    print("```\n")
    print("> `(R)` = Rustmius, `(T)` = Termius.\n")

    if len(rows) >= 1:
        labels = [f'"{name}"' for name, _, _ in rows]
        evo_idle = [d.get(("rustmius", "idle", "pss_avg"), 0) for _, d, _ in rows]
        evo_10 = [d.get(("rustmius", "ssh_10tabs", "pss_avg"), 0) for _, d, _ in rows]
        print("## Rustmius Evolution Across Runs\n")
        print("```mermaid")
        print("xychart-beta")
        print('  title "Rustmius PSS Evolution (MB, lower is better)"')
        print(f"  x-axis [{', '.join(labels)}]")
        print('  y-axis "PSS (MB)"')
        print(f"  line [{', '.join(f'{v:.1f}' for v in evo_idle)}]")
        print(f"  line [{', '.join(f'{v:.1f}' for v in evo_10)}]")
        print("```\n")
        print("> Line 1 = Idle PSS, Line 2 = 10 tabs PSS.\n")

    print("> Each run directory contains `results.json` (metadata + metrics), `meta.json`, `results.csv`, and `REPORT.md`.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
