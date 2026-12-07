#!/usr/bin/env bash
# The side each line sits on (kiff/tafs contracts/flows/rtl-lines.json, align): the file's lines
# drawn as the app draws a line, wrapped and on one line, each in the direction its screen
# language gives the app, and the side read from the drawn pixels. Run under a display
# (xvfb-run); it fails when a line sits on the other side, or a gap the app lists has closed.
set -euo pipefail
cd "$(dirname "$0")/.."
app=${TAFS:-target/release/tafs}
log=$(mktemp)
status=0
timeout 120 "$app" --align-check shared/contracts/flows/rtl-lines.json > "$log" 2>&1 || status=$?
# The app's exit status decides; its log is shown whole, and its last line is the summary.
echo "::group::Where each line sits"
cat "$log"
echo "::endgroup::"
tail -n 1 "$log"
rm -f "$log"
if [ "$status" -ne 0 ]; then
  echo "A shared line sits on the other side." >&2
  exit 1
fi
