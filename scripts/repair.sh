#!/usr/bin/env bash
# Repair the active Synapse deployment without stopping it during the build.
set -euo pipefail

UNIT="${SYNAPSE_MCP_SYSTEMD_UNIT:-synapse.service}"
SERVICE="${SYNAPSE_MCP_DOCKER_SERVICE:-synapse}"
BINARY="${SYNAPSE_MCP_BINARY:-synapse}"
BIN_DIR="${SYNAPSE_MCP_INSTALL_DIR:-$HOME/.local/bin}"
DEST="$BIN_DIR/$BINARY"
stage=""
cleanup() { if [[ -n "$stage" ]]; then rm -f -- "$stage"; fi; }
trap cleanup EXIT

fail() { echo "ERROR: $*" >&2; exit 1; }

systemd_active=false
if systemctl --user is-active --quiet "$UNIT" 2>/dev/null; then
  systemd_active=true
fi
container=""
if command -v docker >/dev/null && [[ -f docker-compose.yml ]]; then
  container="$(docker compose ps --status running -q "$SERVICE" 2>/dev/null || true)"
fi
if [[ "$systemd_active" == true && -n "$container" ]]; then
  fail "Both systemd and Compose are active; select one deployment before repairing."
fi
if [[ "$container" == *$'\n'* ]]; then
  fail "Multiple running Compose containers; repair requires one service instance."
fi

# Both service managers can load configuration independent of this shell.
# An explicitly supplied endpoint must stay unchanged throughout repair.
ready_url="${SYNAPSE_REPAIR_READY_URL:-}"
probe_ready() {
  curl --fail --silent --show-error --connect-timeout 1 --max-time 2 -- "$ready_url" >/dev/null 2>&1
}
wait_ready() {
  for _attempt in {1..15}; do
    if probe_ready; then return 0; fi
    sleep 2
  done
  echo "Readiness did not pass at the explicit service endpoint" >&2
  return 1
}
require_ready_endpoint() {
  local manager="$1"
  command -v curl >/dev/null || fail "curl is required to verify readiness"
  [[ "$ready_url" == http://* || "$ready_url" == https://* ]] ||
    fail "Set SYNAPSE_REPAIR_READY_URL to the active $manager's exact /ready URL before repairing."
  probe_ready ||
    fail "The explicit readiness endpoint is not healthy for the running $manager; no repair attempted."
}

if [[ "$systemd_active" == true ]]; then
  # Ensure the install path is the service's actual executable before touching it.
  exec_start="$(systemctl --user show --property=ExecStart --value "$UNIT")"
  [[ "$exec_start" == *"path=$DEST ;"* ]] ||
    fail "Unit does not directly launch $DEST; repair its configured executable explicitly."
  [[ -f "$DEST" && ! -L "$DEST" ]] || fail "No regular previous binary at $DEST; refusing an unrollbackable replacement."
  require_ready_endpoint unit

  echo "==> Building candidate without stopping $UNIT"
  cargo build --release --locked
  mkdir -p "$BIN_DIR"
  stage="$(mktemp "$BIN_DIR/.$BINARY.new.XXXXXX")"
  install -m 755 "target/release/$BINARY" "$stage"
  "$stage" --version
  probe_ready ||
    fail "The running unit is no longer ready; refusing to replace its binary."
  previous="$(mktemp "$BIN_DIR/.$BINARY.rollback.XXXXXX")"
  cp -p -- "$DEST" "$previous"

  rollback() {
    echo "==> Candidate failed; restoring $previous" >&2
    # Preserve the backup even if installing it fails.
    local restore
    restore="$(mktemp "$BIN_DIR/.$BINARY.restore.XXXXXX")" || return 1
    if ! cp -p -- "$previous" "$restore" || ! mv -f -- "$restore" "$DEST"; then
      echo "Rollback write failed; backup remains at $previous" >&2
      return 1
    fi
    systemctl --user restart "$UNIT" && wait_ready
  }

  echo "==> Replacing and restarting $UNIT"
  # The running process keeps its old inode until restart. If stop/start or
  # readiness fails, explicitly reinstall the saved artifact and restart it.
  if ! mv -f -- "$stage" "$DEST" || ! systemctl --user restart "$UNIT" ||
     ! wait_ready; then
    rollback || fail "Repair and rollback failed; previous binary retained at $previous"
    fail "Repair failed; previous binary restored and readiness verified."
  fi
  echo "==> Ready. Previous binary: $previous"

elif [[ -n "$container" ]]; then
  require_ready_endpoint "Compose service"
  previous_id="$(docker inspect --format '{{.Image}}' "$container")"
  previous_ref="$(docker inspect --format '{{.Config.Image}}' "$container")"
  compose_ref="$(docker compose config --images "$SERVICE")"
  [[ -n "$previous_ref" && "$previous_ref" == "$compose_ref" && "$previous_ref" != *@* && "$previous_ref" != sha256:* ]] ||
    fail "Current service image does not match a mutable Compose image reference; refusing automatic rollback."

  # Keep the original image reachable independently of the build's mutable tag.
  backup_tag="synapse-repair-rollback:$(date +%Y%m%d%H%M%S)-$$"
  docker image tag "$previous_id" "$backup_tag"
  echo "==> Building Compose candidate without stopping $SERVICE"
  if ! docker compose build "$SERVICE"; then
    docker image tag "$previous_id" "$previous_ref" ||
      fail "Build failed and could not restore the original tag; running container and $backup_tag retained."
    fail "Build failed; running container unchanged."
  fi

  # A successful build may have changed the mutable image tag. If readiness
  # was lost during the build, restore the previous tag without recreating.
  if ! probe_ready; then
    docker image tag "$previous_id" "$previous_ref" ||
      fail "Readiness lost and original tag could not be restored; running container and $backup_tag retained."
    fail "The running Compose service is no longer ready; refusing to activate candidate."
  fi

  # Compose keeps the original project/config, dependencies and volume mappings.
  echo "==> Activating Compose candidate"
  if ! docker compose up -d --no-build --pull never --force-recreate --wait --wait-timeout 60 "$SERVICE" ||
     ! wait_ready; then
    echo "==> Candidate failed; restoring $backup_tag" >&2
    if ! docker image tag "$previous_id" "$previous_ref" ||
       ! docker compose up -d --no-build --pull never --force-recreate --wait --wait-timeout 60 "$SERVICE" ||
       ! wait_ready; then
      fail "Repair and rollback failed; original image retained as $backup_tag"
    fi
    fail "Repair failed; previous image restored and readiness verified."
  fi
  echo "==> Ready. Previous image: $backup_tag"

else
  echo "==> No active deployment detected; building only."
  cargo build --release --locked
  echo "==> Binary at target/release/$BINARY; no service started."
fi
