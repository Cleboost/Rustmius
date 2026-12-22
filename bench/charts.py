#!/usr/bin/env python3
"""Generate clean, zero-dependency SVG benchmark charts per run and global evolution."""

import json
import sys
from pathlib import Path

BG = "#0d1117"
GRID = "#262c36"
TEXT = "#e6edf3"
MUTED = "#8b949e"
RUSTMIUS_COLOR = "#10b981"  # emerald
TERMIUS_COLOR = "#64748b"   # slate
ACCENT_BLUE = "#38bdf8"     # sky blue (10 tabs line)


def grouped_bar_svg(title: str, subtitle: str, categories, rust_vals, term_vals, unit: str) -> str:
    width, height = 760, 400
    ml, mr, mt, mb = 70, 30, 82, 58
    cw = width - ml - mr
    ch = height - mt - mb

    max_val = max(max(rust_vals, default=1), max(term_vals, default=1), 1)
    y_max = max_val * 1.18

    def y_px(v: float) -> float:
        return mt + ch - (v / y_max) * ch

    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" font-family="-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica, Arial, sans-serif">',
        f'  <rect width="{width}" height="{height}" rx="12" fill="{BG}"/>',
        f'  <rect x="1" y="1" width="{width-2}" height="{height-2}" rx="11" fill="none" stroke="{GRID}" stroke-width="1"/>',
        f'  <text x="{ml}" y="34" fill="{TEXT}" font-size="18" font-weight="600">{title}</text>',
        f'  <text x="{ml}" y="54" fill="{MUTED}" font-size="12">{subtitle}</text>',
        f'  <rect x="{width - 210}" y="22" width="12" height="12" rx="3" fill="{RUSTMIUS_COLOR}"/>',
        f'  <text x="{width - 192}" y="32" fill="{TEXT}" font-size="12">Rustmius</text>',
        f'  <rect x="{width - 115}" y="22" width="12" height="12" rx="3" fill="{TERMIUS_COLOR}"/>',
        f'  <text x="{width - 97}" y="32" fill="{TEXT}" font-size="12">Termius</text>',
    ]

    ticks = 5
    for i in range(ticks + 1):
        val = (y_max / ticks) * i
        yy = y_px(val)
        lines.append(f'  <line x1="{ml}" y1="{yy:.1f}" x2="{width-mr}" y2="{yy:.1f}" stroke="{GRID}" stroke-width="1"/>')
        lbl = f"{val:.0f}" if y_max >= 10 else f"{val:.1f}"
        lines.append(f'  <text x="{ml-10}" y="{yy+4:.1f}" fill="{MUTED}" font-size="11" text-anchor="end">{lbl}</text>')

    n = len(categories)
    group_w = cw / n
    bar_w = min(46, group_w * 0.30)
    gap = 8

    for i, cat in enumerate(categories):
        cx = ml + i * group_w + group_w / 2
        rv, tv = rust_vals[i], term_vals[i]
        rx, tx = cx - bar_w - gap / 2, cx + gap / 2
        ry, ty = y_px(rv), y_px(tv)
        rh, th = max(2.0, (mt + ch) - ry), max(2.0, (mt + ch) - ty)

        lines.append(f'  <rect x="{rx:.1f}" y="{ry:.1f}" width="{bar_w:.1f}" height="{rh:.1f}" rx="4" fill="{RUSTMIUS_COLOR}"/>')
        lines.append(f'  <rect x="{tx:.1f}" y="{ty:.1f}" width="{bar_w:.1f}" height="{th:.1f}" rx="4" fill="{TERMIUS_COLOR}"/>')

        r_lbl = f"{rv:.1f}" if rv >= 10 else f"{rv:.2f}"
        t_lbl = f"{tv:.1f}" if tv >= 10 else f"{tv:.2f}"
        lines.append(f'  <text x="{rx + bar_w/2:.1f}" y="{ry - 6:.1f}" fill="{RUSTMIUS_COLOR}" font-size="11" font-weight="600" text-anchor="middle">{r_lbl}{unit}</text>')
        lines.append(f'  <text x="{tx + bar_w/2:.1f}" y="{ty - 6:.1f}" fill="{MUTED}" font-size="11" font-weight="600" text-anchor="middle">{t_lbl}{unit}</text>')
        lines.append(f'  <text x="{cx:.1f}" y="{mt + ch + 24}" fill="{TEXT}" font-size="12" text-anchor="middle">{cat}</text>')

    lines.append(f'  <line x1="{ml}" y1="{mt+ch}" x2="{width-mr}" y2="{mt+ch}" stroke="{MUTED}" stroke-width="1"/>')
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def disk_svg(subtitle: str, rust_mb: float, term_mb: float, rust_files: int, term_files: int) -> str:
    width, height = 760, 210
    ml, mr = 110, 120
    cw = width - ml - mr
    max_mb = max(rust_mb, term_mb, 1) * 1.10
    rw, tw = max(4.0, (rust_mb / max_mb) * cw), max(4.0, (term_mb / max_mb) * cw)

    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" font-family="-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica, Arial, sans-serif">
  <rect width="{width}" height="{height}" rx="12" fill="{BG}"/>
  <rect x="1" y="1" width="{width-2}" height="{height-2}" rx="11" fill="none" stroke="{GRID}" stroke-width="1"/>
  <text x="32" y="34" fill="{TEXT}" font-size="18" font-weight="600">Disk Footprint (MB, lower is better)</text>
  <text x="32" y="54" fill="{MUTED}" font-size="12">{subtitle}</text>

  <text x="{ml-14}" y="106" fill="{TEXT}" font-size="13" font-weight="600" text-anchor="end">Rustmius</text>
  <rect x="{ml}" y="86" width="{rw:.1f}" height="28" rx="5" fill="{RUSTMIUS_COLOR}"/>
  <text x="{ml + rw + 10:.1f}" y="105" fill="{RUSTMIUS_COLOR}" font-size="12" font-weight="600">{rust_mb:.2f} MB ({rust_files} file)</text>

  <text x="{ml-14}" y="158" fill="{TEXT}" font-size="13" font-weight="600" text-anchor="end">Termius</text>
  <rect x="{ml}" y="138" width="{tw:.1f}" height="28" rx="5" fill="{TERMIUS_COLOR}"/>
  <text x="{ml + tw + 10:.1f}" y="157" fill="{MUTED}" font-size="12" font-weight="600">{term_mb:.2f} MB ({term_files} files)</text>
</svg>
"""


def evolution_svg(labels, idle_vals, tabs10_vals) -> str:
    width, height = 760, 380
    ml, mr, mt, mb = 70, 40, 82, 62
    cw = width - ml - mr
    ch = height - mt - mb

    max_val = max(max(idle_vals, default=1), max(tabs10_vals, default=1), 1)
    y_max = max_val * 1.20

    def y_px(v: float) -> float:
        return mt + ch - (v / y_max) * ch

    def x_px(i: int) -> float:
        if len(labels) == 1:
            return ml + cw / 2
        return ml + (cw / (len(labels) - 1)) * i

    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" font-family="-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica, Arial, sans-serif">',
        f'  <rect width="{width}" height="{height}" rx="12" fill="{BG}"/>',
        f'  <rect x="1" y="1" width="{width-2}" height="{height-2}" rx="11" fill="none" stroke="{GRID}" stroke-width="1"/>',
        f'  <text x="{ml}" y="34" fill="{TEXT}" font-size="18" font-weight="600">Rustmius PSS Evolution Across Runs</text>',
        f'  <text x="{ml}" y="54" fill="{MUTED}" font-size="12">Lower is better — compares Idle and 10 SSH tabs across benchmark runs</text>',
        f'  <rect x="{width - 235}" y="22" width="12" height="12" rx="3" fill="{RUSTMIUS_COLOR}"/>',
        f'  <text x="{width - 217}" y="32" fill="{TEXT}" font-size="12">Idle PSS</text>',
        f'  <rect x="{width - 135}" y="22" width="12" height="12" rx="3" fill="{ACCENT_BLUE}"/>',
        f'  <text x="{width - 117}" y="32" fill="{TEXT}" font-size="12">10 tabs PSS</text>',
    ]

    ticks = 5
    for i in range(ticks + 1):
        val = (y_max / ticks) * i
        yy = y_px(val)
        lines.append(f'  <line x1="{ml}" y1="{yy:.1f}" x2="{width-mr}" y2="{yy:.1f}" stroke="{GRID}" stroke-width="1"/>')
        lines.append(f'  <text x="{ml-10}" y="{yy+4:.1f}" fill="{MUTED}" font-size="11" text-anchor="end">{val:.0f}</text>')

    if len(labels) > 1:
        p_idle = " ".join(f"{x_px(i):.1f},{y_px(v):.1f}" for i, v in enumerate(idle_vals))
        p_10 = " ".join(f"{x_px(i):.1f},{y_px(v):.1f}" for i, v in enumerate(tabs10_vals))
        lines.append(f'  <polyline fill="none" stroke="{RUSTMIUS_COLOR}" stroke-width="2.5" points="{p_idle}"/>')
        lines.append(f'  <polyline fill="none" stroke="{ACCENT_BLUE}" stroke-width="2.5" points="{p_10}"/>')

    for i, lbl in enumerate(labels):
        xx = x_px(i)
        yi, y10 = y_px(idle_vals[i]), y_px(tabs10_vals[i])
        lines.append(f'  <circle cx="{xx:.1f}" cy="{yi:.1f}" r="5" fill="{RUSTMIUS_COLOR}"/>')
        lines.append(f'  <text x="{xx:.1f}" y="{yi-10:.1f}" fill="{RUSTMIUS_COLOR}" font-size="11" font-weight="600" text-anchor="middle">{idle_vals[i]:.1f} MB</text>')
        lines.append(f'  <circle cx="{xx:.1f}" cy="{y10:.1f}" r="5" fill="{ACCENT_BLUE}"/>')
        lines.append(f'  <text x="{xx:.1f}" y="{y10-10:.1f}" fill="{ACCENT_BLUE}" font-size="11" font-weight="600" text-anchor="middle">{tabs10_vals[i]:.1f} MB</text>')
        lines.append(f'  <text x="{xx:.1f}" y="{mt+ch+24}" fill="{TEXT}" font-size="12" text-anchor="middle">{lbl}</text>')

    lines.append(f'  <line x1="{ml}" y1="{mt+ch}" x2="{width-mr}" y2="{mt+ch}" stroke="{MUTED}" stroke-width="1"/>')
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def generate_run_charts(rdir: Path, payload: dict):
    out = rdir / "charts"
    out.mkdir(parents=True, exist_ok=True)
    meta = payload.get("meta", {})
    m = payload.get("metrics", {})
    subtitle = f"Run {rdir.name} • Rustmius {meta.get('rustmius_version', '?')} vs Termius {meta.get('termius_version', '?')} • {meta.get('cpu', '')}"

    cats = ["Idle", "1 SSH tab", "5 SSH tabs", "10 SSH tabs"]
    keys = ["idle", "ssh_1tab", "ssh_5tabs", "ssh_10tabs"]

    r_pss = [m["rustmius"][k]["pss_avg"]["value"] for k in keys]
    t_pss = [m["termius"][k]["pss_avg"]["value"] for k in keys]
    (out / "ram_pss.svg").write_text(
        grouped_bar_svg("RAM Scaling — PSS (lower is better)", subtitle, cats, r_pss, t_pss, " MB"),
        encoding="utf-8",
    )

    r_cpu = [m["rustmius"][k]["cpu_avg"]["value"] for k in keys]
    t_cpu = [m["termius"][k]["cpu_avg"]["value"] for k in keys]
    (out / "cpu_usage.svg").write_text(
        grouped_bar_svg("CPU Usage (lower is better)", subtitle, cats, r_cpu, t_cpu, "%"),
        encoding="utf-8",
    )

    r_disk = m["rustmius"]["disk"]["size"]["value"]
    t_disk = m["termius"]["disk"]["size"]["value"]
    r_files = int(m["rustmius"]["disk"]["file_count"]["value"])
    t_files = int(m["termius"]["disk"]["file_count"]["value"])
    (out / "disk_footprint.svg").write_text(
        disk_svg(subtitle, r_disk, t_disk, r_files, t_files),
        encoding="utf-8",
    )


def main() -> int:
    runs_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("bench/results/runs")
    global_charts = runs_dir.parent / "charts"
    global_charts.mkdir(parents=True, exist_ok=True)

    run_dirs = sorted(p for p in runs_dir.iterdir() if p.is_dir() and (p / "results.json").is_file())
    if not run_dirs:
        raise SystemExit(f"No runs with results.json found in {runs_dir}")

    labels, idle_vals, tabs10_vals = [], [], []
    for rdir in run_dirs:
        payload = json.loads((rdir / "results.json").read_text(encoding="utf-8"))
        generate_run_charts(rdir, payload)
        m = payload.get("metrics", {})
        labels.append(rdir.name)
        idle_vals.append(m["rustmius"]["idle"]["pss_avg"]["value"])
        tabs10_vals.append(m["rustmius"]["ssh_10tabs"]["pss_avg"]["value"])

    (global_charts / "evolution_pss.svg").write_text(
        evolution_svg(labels, idle_vals, tabs10_vals),
        encoding="utf-8",
    )
    print(f"Generated charts for {len(run_dirs)} run(s) and global evolution chart.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
