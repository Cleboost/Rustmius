#!/usr/bin/env bash
set -euo pipefail

CONTAINER_NAME="${RUSTMIUS_DEV_SSH_CONTAINER:-rustmius-dev-ssh}"

if command -v docker >/dev/null 2>&1 && docker ps -a --format '{{.Names}}' | grep -qx "$CONTAINER_NAME"; then
  echo "[rustmius-dev] Removing Debian SSH container '$CONTAINER_NAME'..."
  docker rm -f "$CONTAINER_NAME" >/dev/null
  echo "[rustmius-dev] Removed."
else
  echo "[rustmius-dev] Container '$CONTAINER_NAME' is not present."
fi
