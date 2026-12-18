#!/usr/bin/env bash
set -euo pipefail

CONTAINER_NAME="${RUSTMIUS_DEV_SSH_CONTAINER:-rustmius-dev-ssh}"
IMAGE_NAME="${RUSTMIUS_DEV_SSH_IMAGE:-rustmius-dev-ssh:latest}"
SSH_PORT="${RUSTMIUS_DEV_SSH_PORT:-2222}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! command -v docker >/dev/null 2>&1; then
  echo "Tips : installez et démarrez Docker pour lancer automatiquement le conteneur Debian SSH de test (127.0.0.1:${SSH_PORT})."
  exit 0
fi

if ! docker info >/dev/null 2>&1; then
  echo "Tips : le daemon Docker n'est pas actif. Démarrez-le pour lancer automatiquement le conteneur Debian SSH de test (127.0.0.1:${SSH_PORT})."
  exit 0
fi

if ! docker image inspect "$IMAGE_NAME" >/dev/null 2>&1; then
  echo "[rustmius-dev] Building $IMAGE_NAME..."
  docker build -t "$IMAGE_NAME" "$SCRIPT_DIR"
fi

if docker ps --format '{{.Names}}' | grep -qx "$CONTAINER_NAME"; then
  echo "[rustmius-dev] Debian SSH container '$CONTAINER_NAME' already running on 127.0.0.1:${SSH_PORT} (user: dev, pass: dev)."
elif docker ps -a --format '{{.Names}}' | grep -qx "$CONTAINER_NAME"; then
  echo "[rustmius-dev] Starting existing Debian SSH container '$CONTAINER_NAME'..."
  docker start "$CONTAINER_NAME" >/dev/null
  echo "[rustmius-dev] Ready: ssh dev@127.0.0.1 -p ${SSH_PORT} (password: dev)"
else
  echo "[rustmius-dev] Creating and starting Debian SSH container '$CONTAINER_NAME'..."
  docker run -d \
    --name "$CONTAINER_NAME" \
    -p "127.0.0.1:${SSH_PORT}:22" \
    "$IMAGE_NAME" >/dev/null
  echo "[rustmius-dev] Ready: ssh dev@127.0.0.1 -p ${SSH_PORT} (password: dev)"
fi
