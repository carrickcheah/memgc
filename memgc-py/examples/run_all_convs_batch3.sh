#!/bin/bash
# Runs all 10 LoCoMo convs (0..9) sequentially with --concurrency 3.
# Each conv's full log is saved to docs/logs/convN-full-2026-05-15-batch3.log.
# Stdout (for the Monitor) emits sparse markers — start/end of each conv,
# any tracebacks, and FINAL score blocks.

set -u
PROJECT=/Users/carrickcheah/Project/root_ai/memgc
LOGDIR="$PROJECT/docs/logs"
TS=2026-05-15

cd "$PROJECT/memgc-py" || exit 2

for i in 3 4 5 6 7 8 9; do
  LOG="$LOGDIR/conv${i}-full-${TS}-batch3.log"
  echo "=== STARTING conv${i} AT $(date '+%Y-%m-%d %H:%M:%S') ==="
  PYTHONUNBUFFERED=1 uv run --no-sync python examples/locomo_conv1.py \
      --conv-index "$i" --concurrency 3 > "$LOG" 2>&1
  RC=$?
  echo "=== FINISHED conv${i} (rc=$RC) AT $(date '+%Y-%m-%d %H:%M:%S') ==="
  # Mirror the FINAL block to stdout so the Monitor surfaces it.
  if grep -q "=== FINAL ===" "$LOG"; then
    awk '/=== FINAL ===/{p=1} p' "$LOG"
  else
    echo "!!! WARNING: conv${i} produced no FINAL block (rc=$RC) !!!"
    tail -5 "$LOG"
  fi
done

echo "=== ALL CONVS DONE AT $(date '+%Y-%m-%d %H:%M:%S') ==="
