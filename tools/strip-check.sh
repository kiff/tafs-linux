#!/usr/bin/env bash
# The calendar's compact Day strip in the window (tafs-linux#199, found on a screen): opened on a
# day in a later week of its month, and on the month's first, the selected day is in view and its
# week starts at the strip's start edge, the left or, right to left, the right. In English and in
# the three right-to-left languages. Run under a display (xvfb-run, a screen of at least
# 1100x1400); it fails on the first strip that didn't hold.
set -euo pipefail
cd "$(dirname "$0")/.."
app=${TAFS:-target/release/tafs}
for lang in en ar he ur; do
  for day in 2026-12-24 2026-12-01; do
    log=$(mktemp)
    status=0
    timeout 120 "$app" --sample --signed-in --page calendar --size 1032x1376 --lang "$lang" \
      --calendar-on "$day" --strip-check > "$log" 2>&1 || status=$?
    grep "strip-check" "$log" || cat "$log"
    rm -f "$log"
    if [ "$status" -ne 0 ]; then
      echo "The strip didn't hold in $lang on $day." >&2
      exit 1
    fi
  done
done
echo "The strip held in en, ar, he and ur."
