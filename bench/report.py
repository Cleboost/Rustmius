#!/usr/bin/env python3
"""Generate a Markdown comparison report from bench/results/results.csv."""

import csv
import sys
from collections import defaultdict
from pathlib import Path


def load_results(csv_path: Path):
    data = defaultdict(dict)  # (scenario, metric) -> {app: (value, unit)}
    with csv_path.open(newline="", encoding="utf-8") as f:
        reader = csv.DictReader(f)
        for row in reader:
            key = (row["scenario"], row["metric"])
            app = row["app"].strip().lower()
            try:
                val = float(row["value"])
            except ValueError:
                continue
            data[key][app] = (val, row["unit"].strip())
    return data


def fmt_ratio(r_val: float, t_val: float) -> str:
    if r_val <= 0 or t_val <= 0:
        return "—"
    if t_val >= r_val:
        return f"**{t_val / r_val:.1f}× lower** (Rustmius)"
    return f"{r_val / t_val:.1f}× lower (Termius)"


def main() -> int:
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <path/to/results.csv>", file=sys.stderr)
        return 1

    csv_path = Path(sys.argv[1])
    if not csv_path.is_file():
        print(f"Error: file not found: {csv_path}", file=sys.stderr)
        return 1

    data = load_results(csv_path)
    if not data:
        print("No numeric benchmark rows found.", file=sys.stderr)
        return 1

    print("# Rustmius vs Termius Benchmark Report\n")
    print("| Scenario | Metric | Rustmius | Termius | Comparison |")
    print("| :--- | :--- | ---: | ---: | :--- |")

    for (scenario, metric) in sorted(data.keys()):
        entries = data[(scenario, metric)]
        r = entries.get("rustmius")
        t = entries.get("termius")
        unit = (r or t)[1] if (r or t) else ""
        r_str = f"{r[0]:.2f} {unit}" if r else "—"
        t_str = f"{t[0]:.2f} {unit}" if t else "—"
        ratio = fmt_ratio(r[0], t[0]) if (r and t) else "—"
        print(f"| `{scenario}` | `{metric}` | {r_str} | {t_str} | {ratio} |")

    print()
    print("> Lower is better for size, file count, RAM (PSS/RSS), CPU%, process count, and elapsed time.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
