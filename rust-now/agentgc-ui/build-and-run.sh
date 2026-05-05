#!/usr/bin/env bash
# Bundle pipeline for the AgentGC web UI.
# Usage:
#   ./build-and-run.sh                       # build SPA, seed demo DB, boot
#   ./build-and-run.sh --storage <url>       # build + boot against custom URL
#   ./build-and-run.sh --skip-seed           # skip the demo DB seed step
#   ./build-and-run.sh --skip-build          # skip the React rebuild
#
# Run from the repo root or the agentgc-ui crate root — both work.

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
UI_DIR="$REPO_ROOT/rust-now/agentgc-ui"
DEMO_DB_DEFAULT="/tmp/agentgc-demo.db"

STORAGE=""
SKIP_SEED=0
SKIP_BUILD=0
PORT=7676

while [ $# -gt 0 ]; do
  case "$1" in
    --storage) STORAGE="$2"; shift 2 ;;
    --skip-seed) SKIP_SEED=1; shift ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --port) PORT="$2"; shift 2 ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
done

if [ -z "$STORAGE" ]; then
  STORAGE="sqlite://${DEMO_DB_DEFAULT}?mode=rwc"
fi

if [ "$SKIP_BUILD" -eq 0 ]; then
  echo "==> Building React SPA"
  cd "$UI_DIR/ui"
  if [ ! -d node_modules ]; then
    bun install
  fi
  bun run build
  cd "$REPO_ROOT/rust-now"
fi

if [ "$SKIP_SEED" -eq 0 ] && [[ "$STORAGE" == *"$DEMO_DB_DEFAULT"* ]]; then
  echo "==> Seeding demo database"
  rm -f "$DEMO_DB_DEFAULT"
  cargo run --release --example seed_demo_db -p agentgc-ui -- --db "$DEMO_DB_DEFAULT"
fi

echo "==> Booting agentgc-ui"
echo "    storage: $STORAGE"
echo "    URL:     http://127.0.0.1:$PORT"
exec cargo run --release -p agentgc-ui -- --storage "$STORAGE" --port "$PORT"
