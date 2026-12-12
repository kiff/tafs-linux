#!/usr/bin/env bash
# The wide calendar's week title, whole (pt-BR's "7 – 13 de dezembro de 2026" lost its year to an
# ellipsis beside the arrows at the default window): in every shipped language, on the two longest
# titles a week has, one across two months and one across two years, the title isn't cut and takes
# at most three lines. Run under a display (xvfb-run); it fails after naming every title that didn't
# hold.
set -euo pipefail
cd "$(dirname "$0")/.."
app=${TAFS:-target/release/tafs}
langs=$(python3 -c 'import json; print(" ".join(json.load(open("shared/app/strings/languages.json"))["shipped"]))')
failed=0
runs=0
for day in 2026-09-30 2026-12-31; do
  for lang in $langs; do
    log=$(mktemp)
    status=0
    timeout 120 "$app" --sample --signed-in --page calendar-week --lang "$lang" \
      --calendar-on "$day" --title-check > "$log" 2>&1 || status=$?
    runs=$((runs + 1))
    if [ "$status" -ne 0 ]; then
      echo "$lang, the week of $day: $(grep "title-check" "$log" || tail -3 "$log")" >&2
      failed=$((failed + 1))
    fi
    rm -f "$log"
  done
done
if [ "$failed" -ne 0 ]; then
  echo "$failed of $runs week titles didn't hold." >&2
  exit 1
fi
echo "All $runs week titles are whole, in every shipped language."
