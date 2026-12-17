#!/usr/bin/env bash
set -euo pipefail

HOST="${KRAKEL_SYNC_HOST:-ubuntu-minecraft}"
MODE="${1:-check}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Krakel Sync deploy helper. Never touches /var/lib/spotisync/* or /sync/*.
# Usage:
#   scripts/deploy-ubuntu.sh check
#   scripts/deploy-ubuntu.sh deploy <aarch64-binary>

case "$MODE" in
  check)
    ssh "$HOST" '
      set -e
      echo "host: $(hostname) $(uname -m)"
      docker ps --filter name=spotisync --format "container: {{.Names}} {{.Status}} {{.Ports}}"
      docker inspect spotisync --format "image={{.Config.Image}} restart={{.HostConfig.RestartPolicy.Name}} mounts={{range .Mounts}}{{.Source}}:{{.Destination}} {{end}}"
      sudo -n test -d /var/lib/spotisync/music && echo "preserve: /var/lib/spotisync/music present"
      sudo -n test -d /var/lib/spotisync/data && echo "preserve: /var/lib/spotisync/data present"
      sudo -n test -d /var/lib/spotisync/work && echo "preserve: /var/lib/spotisync/work present"
    '
    ;;
  deploy)
    BIN="${2:-$ROOT/target/aarch64-unknown-linux-gnu/release/spotisync}"
    if [ ! -f "$BIN" ]; then
      echo "missing binary: $BIN" >&2
      echo "build first: cargo build --release --locked --target aarch64-unknown-linux-gnu" >&2
      exit 1
    fi
    if [ "${KRAKEL_SYNC_APPLY:-0}" != "1" ]; then
      echo "dry run: would upload $BIN to $HOST:~/krakel-sync/ (set KRAKEL_SYNC_APPLY=1 to replace container binary + restart)"
      exit 0
    fi
    ssh "$HOST" 'mkdir -p ~/krakel-sync'
    scp "$BIN" "$HOST:~/krakel-sync/spotisync.new"
    ssh "$HOST" '
      set -e
      docker cp ~/krakel-sync/spotisync.new spotisync:/usr/local/bin/spotisync
      docker restart spotisync >/dev/null
      sleep 2
      docker ps --filter name=spotisync --format "restarted: {{.Names}} {{.Status}}"
      echo "volumes preserved: /var/lib/spotisync/{data,music,work}"
    '
    ;;
  *)
    echo "usage: $0 [check|deploy <binary>]" >&2
    exit 2
    ;;
esac
