#!/usr/bin/env bash
# Every page says what the account says now. The window opens on one read of Home; then a later one
# comes, with a taf made on the phone and a call waiting. Each page, open when it comes or opened
# after it, has to be the picture that page makes when the window opens on the later read itself, and
# not the first read's. Run under a display (xvfb-run); it fails after naming every page that kept
# something old.
set -euo pipefail
cd "$(dirname "$0")/.."
app=${TAFS:-target/release/tafs}
export GSK_RENDERER=${GSK_RENDERER:-cairo} NO_AT_BRIDGE=1 GTK_A11Y=none
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
new=taf-bbbb0000000000000000
python3 -I - "$dir" "$new" <<'PY'
import copy, datetime, json, sys
out, new = sys.argv[1:]
home = json.load(open("shared/contracts/home.json", encoding="utf-8"))
json.dump(home, open(f"{out}/before.json", "w", encoding="utf-8"))
taf = copy.deepcopy(home["answer"]["tafs"][0])
rae = taf["kiff_agent"]
taf.update(id=new, name="Made on the phone", kiff_agent=rae[:-4] + "0b0b")
home["answer"]["tafs"].append(taf)
json.dump(home, open(f"{out}/after.json", "w", encoding="utf-8"))
now = datetime.datetime.now(datetime.timezone.utc)
at = lambda **k: (now + datetime.timedelta(**k)).strftime("%Y-%m-%dT%H:%M:%SZ")
held = open("crates/tafs-app/fixtures/held-kiff.json", encoding="utf-8").read()
# Its time is up, so its card says so and no clock counts down between two pictures.
open(f"{out}/held.json", "w", encoding="utf-8").write(held.replace("__HELD_AT__", at(minutes=-15)).replace("__EXPIRES__", at(minutes=-5)))
PY
me=(--me crates/tafs-app/fixtures/me-manager.json)
later=(--later-home "$dir/after.json" --later-held "$dir/held.json")
shot() { # the picture's name, then the app's arguments
  local name=$1
  shift
  timeout 120 "$app" "${me[@]}" "$@" --screenshot "$dir/$name.png" > "$dir/log" 2>&1 || { cat "$dir/log" >&2; echo "$name: no picture" >&2; exit 1; }
}
failed=0
same() { # a picture, the one it has to be, and what it shows
  cmp -s "$dir/$1.png" "$dir/$2.png" && return
  echo "FAIL: $3 kept something from the first read." >&2
  if [ -n "${KEEP:-}" ]; then cp "$dir/$1.png" "$dir/$2.png" "$KEEP/"; fi
  failed=$((failed + 1))
}
for page in overview needs-you "taf:$new" "taf:taf-aaaa0000000000000000"; do
  p=${page//:/-}
  shot "$p-now" --home "$dir/after.json" --held "$dir/held.json" --page "$page"
  shot "$p-first" --home "$dir/before.json" --page "$page"
  # The check itself: the two reads don't make the same picture.
  if cmp -s "$dir/$p-now.png" "$dir/$p-first.png"; then
    echo "$page is the same on both reads: this check would see nothing." >&2
    exit 1
  fi
  shot "$p-opened" --home "$dir/before.json" "${later[@]}" --page account --later-page "$page"
  same "$p-opened" "$p-now" "$page, opened after the read,"
  # A taf already open keeps what the person is doing in it; its own chat reads its calls.
  [ "$page" = "taf:taf-aaaa0000000000000000" ] && continue
  shot "$p-open" --home "$dir/before.json" "${later[@]}" --page "$page"
  same "$p-open" "$p-now" "$page, open when the read came,"
done
[ "$failed" -eq 0 ] || exit 1
echo "Every page says what the account says now, open or opened after."
