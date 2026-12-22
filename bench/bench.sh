#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RESULTS_DIR="${SCRIPT_DIR}/results"
CSV_FILE="${RESULTS_DIR}/results.csv"

mkdir -p "${RESULTS_DIR}"

init_csv() {
    if [[ ! -f "${CSV_FILE}" ]]; then
        echo "timestamp,app,scenario,metric,value,unit" > "${CSV_FILE}"
    fi
}

record() {
    local app="$1" scenario="$2" metric="$3" value="$4" unit="$5"
    local ts
    ts="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    echo "${ts},${app},${scenario},${metric},${value},${unit}" >> "${CSV_FILE}"
    printf "  %-12s %-14s %-18s %s %s\n" "${app}" "${scenario}" "${metric}" "${value}" "${unit}"
}

print_env() {
    echo "=== Environment ==="
    echo "Date:     $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    echo "OS:       $(grep -m1 '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"' || uname -s)"
    echo "Kernel:   $(uname -r)"
    echo "CPU:      $(awk -F: '/^model name/ {gsub(/^ +/, "", $2); print $2; exit}' /proc/cpuinfo 2>/dev/null || uname -p)"
    echo "Cores:    $(nproc 2>/dev/null || echo unknown)"
    echo "RAM:      $(free -h 2>/dev/null | awk '/Mem:/ {print $2}' || echo unknown)"
    echo "Display:  ${XDG_SESSION_TYPE:-unknown}"
    echo
}

measure_disk() {
    local app="$1" path="$2"
    if [[ ! -e "${path}" ]]; then
        echo "Warning: path not found for ${app}: ${path}" >&2
        return
    fi
    local size_kb file_count
    size_kb="$(du -sk "${path}" | awk '{print $1}')"
    local size_mb
    size_mb="$(awk -v kb="${size_kb}" 'BEGIN { printf "%.2f", kb / 1024.0 }')"
    if [[ -d "${path}" ]]; then
        file_count="$(find "${path}" -type f | wc -l | tr -d ' ')"
    else
        file_count="1"
    fi
    record "${app}" "disk" "size" "${size_mb}" "MB"
    record "${app}" "disk" "file_count" "${file_count}" "files"
}

sample_process_tree() {
    local app="$1" match="$2" scenario="$3" duration="$4"
    echo "Sampling '${app}' (match: '${match}') for scenario '${scenario}' over ${duration}s..."

    local sum_rss_kb=0
    local sum_pss_kb=0
    local sum_cpu=0
    local samples=0
    local proc_count_last=0
    local have_pss=1

    for ((i = 1; i <= duration; i++)); do
        local pids
        pids="$(pgrep -fi "${match}" | grep -vx "$$" || true)"
        if [[ -n "${pids}" ]]; then
            local filtered=""
            for p in ${pids}; do
                local cmd
                cmd="$(tr '\0' ' ' < "/proc/${p}/cmdline" 2>/dev/null || true)"
                if [[ "${cmd}" == *"bench.sh"* || "${cmd}" == *"pgrep"* ]]; then
                    continue
                fi
                filtered="${filtered} ${p}"
            done
            pids="${filtered# }"
        fi
        if [[ -z "${pids}" ]]; then
            echo "Warning: no running process matching '${match}' at second ${i}." >&2
            sleep 1
            continue
        fi

        local tick_rss=0
        local tick_pss=0
        local tick_cpu=0
        local tick_count=0

        for pid in ${pids}; do
            if [[ ! -d "/proc/${pid}" ]]; then
                continue
            fi
            tick_count=$((tick_count + 1))

            local rss cpu
            rss="$(ps -o rss= -p "${pid}" 2>/dev/null | tr -d ' ' || echo 0)"
            cpu="$(ps -o pcpu= -p "${pid}" 2>/dev/null | tr -d ' ' || echo 0)"
            tick_rss=$((tick_rss + ${rss:-0}))
            tick_cpu="$(awk -v a="${tick_cpu}" -v b="${cpu:-0}" 'BEGIN { printf "%.2f", a + b }')"

            if [[ -r "/proc/${pid}/smaps_rollup" ]]; then
                local pss
                pss="$(awk '/^Pss:/ {print $2; exit}' "/proc/${pid}/smaps_rollup" 2>/dev/null || echo "")"
                if [[ -n "${pss}" ]]; then
                    tick_pss=$((tick_pss + pss))
                else
                    have_pss=0
                fi
            else
                have_pss=0
            fi
        done

        sum_rss_kb=$((sum_rss_kb + tick_rss))
        sum_pss_kb=$((sum_pss_kb + tick_pss))
        sum_cpu="$(awk -v a="${sum_cpu}" -v b="${tick_cpu}" 'BEGIN { printf "%.2f", a + b }')"
        proc_count_last="${tick_count}"
        samples=$((samples + 1))
        sleep 1
    done

    if [[ "${samples}" -eq 0 ]]; then
        echo "Error: no samples collected for '${app}'." >&2
        exit 1
    fi

    local avg_rss_mb avg_cpu
    avg_rss_mb="$(awk -v kb="${sum_rss_kb}" -v n="${samples}" 'BEGIN { printf "%.2f", (kb / n) / 1024.0 }')"
    avg_cpu="$(awk -v c="${sum_cpu}" -v n="${samples}" 'BEGIN { printf "%.2f", c / n }')"

    record "${app}" "${scenario}" "rss_avg" "${avg_rss_mb}" "MB"
    if [[ "${have_pss}" -eq 1 ]]; then
        local avg_pss_mb
        avg_pss_mb="$(awk -v kb="${sum_pss_kb}" -v n="${samples}" 'BEGIN { printf "%.2f", (kb / n) / 1024.0 }')"
        record "${app}" "${scenario}" "pss_avg" "${avg_pss_mb}" "MB"
    fi
    record "${app}" "${scenario}" "cpu_avg" "${avg_cpu}" "%"
    record "${app}" "${scenario}" "proc_count" "${proc_count_last}" "procs"
}

usage() {
    cat <<EOF
Usage:
  $0 --env
  $0 --disk [--rustmius-bin PATH] [--termius-bin PATH]
  $0 --sample --app <rustmius|termius> --scenario <name> [--match SUBSTR] [--duration SECS]

Results are appended to: ${CSV_FILE}
EOF
}

if [[ $# -eq 0 ]]; then
    usage
    exit 1
fi

MODE=""
APP=""
MATCH=""
SCENARIO=""
DURATION=10
RUSTMIUS_BIN="${SCRIPT_DIR}/../target/release/rustmius"
TERMIUS_BIN=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --env) MODE="env"; shift ;;
        --disk) MODE="disk"; shift ;;
        --sample) MODE="sample"; shift ;;
        --app) APP="$2"; shift 2 ;;
        --match) MATCH="$2"; shift 2 ;;
        --scenario) SCENARIO="$2"; shift 2 ;;
        --duration) DURATION="$2"; shift 2 ;;
        --rustmius-bin) RUSTMIUS_BIN="$2"; shift 2 ;;
        --termius-bin) TERMIUS_BIN="$2"; shift 2 ;;
        --help|-h) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage; exit 1 ;;
    esac
done

init_csv

case "${MODE}" in
    env)
        print_env
        ;;
    disk)
        echo "=== Disk Footprint ==="
        measure_disk "rustmius" "${RUSTMIUS_BIN}"
        if [[ -n "${TERMIUS_BIN}" ]]; then
            measure_disk "termius" "${TERMIUS_BIN}"
        fi
        ;;
    sample)
        if [[ -z "${APP}" || -z "${SCENARIO}" ]]; then
            echo "Error: --app and --scenario are required for --sample" >&2
            exit 1
        fi
        if [[ -z "${MATCH}" ]]; then
            MATCH="${APP}"
        fi
        sample_process_tree "${APP}" "${MATCH}" "${SCENARIO}" "${DURATION}"
        ;;
    *)
        usage
        exit 1
        ;;
esac
