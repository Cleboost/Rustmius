#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT_DIR="${SCRIPT_DIR}/workloads"
mkdir -p "${OUT_DIR}"

echo "[1/4] Generating big_text.txt (50 MB)..."
BIG_TEXT="${OUT_DIR}/big_text.txt"
if [[ ! -f "${BIG_TEXT}" ]]; then
    yes "Rustmius vs Termius terminal throughput benchmark line 0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZ" \
        | head -c $((50 * 1024 * 1024)) > "${BIG_TEXT}"
fi

echo "[2/4] Generating ansi_color.txt (50,000 Truecolor lines)..."
ANSI_FILE="${OUT_DIR}/ansi_color.txt"
if [[ ! -f "${ANSI_FILE}" ]]; then
    python3 - <<'PY' > "${ANSI_FILE}"
for i in range(50000):
    r = (i * 7) % 256
    g = (i * 13) % 256
    b = (i * 29) % 256
    print(f"\x1b[38;2;{r};{g};{b}m[{i:05d}]\x1b[0m \x1b[1;48;2;{255-r};{g//2};{b//2}m TRUECOLOR ANSI BENCHMARK \x1b[0m")
PY
fi

echo "[3/4] Generating sftp_big.bin (500 MB)..."
SFTP_BIG="${OUT_DIR}/sftp_big.bin"
if [[ ! -f "${SFTP_BIG}" ]]; then
    dd if=/dev/urandom of="${SFTP_BIG}" bs=1M count=500 status=none
fi

echo "[4/4] Generating sftp_small/ (2,000 x 4 KB files)..."
SFTP_SMALL="${OUT_DIR}/sftp_small"
if [[ ! -d "${SFTP_SMALL}" ]]; then
    mkdir -p "${SFTP_SMALL}"
    for i in $(seq -w 1 2000); do
        dd if=/dev/zero of="${SFTP_SMALL}/file_${i}.bin" bs=4096 count=1 status=none
    done
fi

RUNNER="${OUT_DIR}/run_terminal_bench.sh"
cat > "${RUNNER}" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "=== Terminal Throughput Benchmark ==="
echo "Window size: $(tput cols)x$(tput lines)"
echo

echo "--- [1/3] seq 1 1000000 ---"
/usr/bin/time -f "seq_1m_elapsed_s=%e" seq 1 1000000 > /dev/tty

echo "--- [2/3] cat big_text.txt (50 MB) ---"
/usr/bin/time -f "cat_50m_elapsed_s=%e" cat "${DIR}/big_text.txt" > /dev/tty

echo "--- [3/3] cat ansi_color.txt (50k Truecolor lines) ---"
/usr/bin/time -f "ansi_50k_elapsed_s=%e" cat "${DIR}/ansi_color.txt" > /dev/tty

echo "=== Done ==="
EOF
chmod +x "${RUNNER}"

echo "Workloads ready in: ${OUT_DIR}"
du -sh "${OUT_DIR}"/*
