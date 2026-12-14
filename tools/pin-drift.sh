#!/usr/bin/env bash
# Fails when the pin (shared-pin.json) is too far behind the shared repository's main: more than
# 20 commits, or a change on main that this app has gone without for more than 7 days (the days
# since the first commit after the pin). The same rule as the other desktop apps' drift checks.
#   tools/pin-drift.sh            asks GitHub how far main is past the pin
#   tools/pin-drift.sh verdict C D [N]  the rule alone: C commits behind, the first of them D days old,
#                                       and N commits in the pin that main doesn't have (a pin on no main)
#   tools/pin-drift.sh compare FILE     the rule on a saved compare answer, read as GitHub's is
set -euo pipefail
cd "$(dirname "$0")/.."
MAX_COMMITS=20
MAX_DAYS=7
repo=$(python3 -c 'import json;print(json.load(open("shared-pin.json"))["repo"])')
commit=$(python3 -c 'import json;print(json.load(open("shared-pin.json"))["commit"])')
# The pin is a full commit id and nothing else, before it reaches the API.
[[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "shared-pin.json's commit is not a full commit id" >&2; exit 2; }

verdict() {
  # A pin main doesn't hold (a branch's or a pull request's head) isn't words anyone merged: it fails
  # however close main is.
  if (( ${3:-0} > 0 )); then
    local commits=commits
    (( $3 == 1 )) && commits=commit
    echo "The pin is on no $repo main: it has $3 $commits main doesn't."
    echo "Set shared-pin.json's commit to one on main in a pull request of its own."
    return 1
  fi
  if (( $1 > MAX_COMMITS || $2 > MAX_DAYS )); then
    echo "The pin is $1 commits and $2 days behind $repo main (at most $MAX_COMMITS commits, $MAX_DAYS days)."
    echo "Set shared-pin.json's commit to main's in a pull request of its own, or in the one that makes the app change the new pin needs."
    return 1
  fi
  echo "The pin is $1 commits and $2 days behind $repo main."
}

# The compare answer read: main's commits past the pin (ahead_by), the first one's age in days, and the
# pin's commits main doesn't have (behind_by).
judge() {
  local ahead days off
  read -r ahead days off < <(python3 -c '
import json, sys, datetime
c = json.loads(sys.stdin.read())
ahead, off = c["ahead_by"], c["behind_by"]
if ahead == 0 or not c["commits"]:
    print(ahead, 0, off)
else:
    first = datetime.datetime.fromisoformat(c["commits"][0]["commit"]["committer"]["date"].replace("Z", "+00:00"))
    print(ahead, (datetime.datetime.now(datetime.timezone.utc) - first).days, off)
')
  verdict "$ahead" "$days" "$off"
}

if [[ "${1:-}" == verdict ]]; then
  verdict "$2" "$3" "${4:-0}"
  exit
fi
if [[ "${1:-}" == compare ]]; then
  judge < "$2"
  exit
fi

auth=()
[[ -n "${GITHUB_TOKEN:-}" ]] && auth=(-H "Authorization: Bearer $GITHUB_TOKEN")
# The compare lists main's commits past the pin, oldest first.
compare=$(curl -fsSL "${auth[@]}" -H "Accept: application/vnd.github+json" \
  "https://api.github.com/repos/$repo/compare/$commit...main")
judge <<<"$compare"
