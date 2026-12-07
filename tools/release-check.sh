#!/usr/bin/env bash
# Fails when the version and the release's words disagree, before a release is started from main:
# the AppImage workflow refuses a version that Cargo.toml doesn't carry, and it takes the release's
# notes from packaging/release-notes/<version>.md, so both must be in the same pull request.
#   - the workspace's version is the one in Cargo.lock for tafs and tafs-core;
#   - CHANGELOG.md's newest entry is that version, and packaging/release-notes' newest file too;
#   - every notes file has the eight languages, in order, each with words, and names no other version;
#   - every notes file has its CHANGELOG.md entry.
# First it plants a fault of each kind in a copy and fails unless each is caught by its own rule.
#   tools/release-check.sh        plants, then checks this checkout
#   tools/release-check.sh DIR    checks the checkout at DIR, nothing planted
set -euo pipefail
self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
cd "${1:-$(dirname "$0")/..}"
LANGS=(English Deutsch Español Français Italiano Nederlands Polski Português)
failed=0
fail() { echo "release-check: $*" >&2; failed=1; }

version=$(awk '/^\[workspace.package\]/{p=1;next} /^\[/{p=0} p && /^version *=/{gsub(/[" ]/,"",$0); sub(/^version=/,""); print; exit}' Cargo.toml)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "release-check: Cargo.toml's [workspace.package] version is not X.Y.Z: '$version'" >&2; exit 1; }
v="v$version"

for crate in tafs tafs-core; do
  locked=$(awk -v n="$crate" '$0=="name = \""n"\""{getline; gsub(/version = |"/,""); print; exit}' Cargo.lock)
  [[ "$locked" == "$version" ]] || fail "Cargo.lock has $crate at '$locked', Cargo.toml at $version: run cargo update -w"
done

newest_log=$(grep -m1 -oE '^## v[0-9]+\.[0-9]+\.[0-9]+$' CHANGELOG.md | sed 's/^## //' || true)
[[ "$newest_log" == "$v" ]] || fail "CHANGELOG.md's newest entry is '$newest_log', Cargo.toml says $v"

newest_notes=$(ls packaging/release-notes/ | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+\.md$' | sort -V | tail -n1 | sed 's/\.md$//')
[[ "$newest_notes" == "$v" ]] || fail "packaging/release-notes' newest file is '$newest_notes.md', Cargo.toml says $v"

for file in packaging/release-notes/*.md; do
  name=$(basename "$file" .md)
  [[ "$name" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { fail "$file: not named vX.Y.Z.md"; continue; }
  mapfile -t heads < <(grep -E '^### ' "$file" | sed 's/^### //')
  [[ "${heads[*]}" == "${LANGS[*]}" ]] || fail "$file: its languages are '${heads[*]}', not '${LANGS[*]}'"
  # Each language's section has words of its own before the next heading.
  empty=$(awk '/^### /{if (h != "" && !w) print h; h=substr($0,5); w=0; next} NF{w=1} END{if (h != "" && !w) print h}' "$file")
  [[ -z "$empty" ]] || fail "$file: no words under $(echo "$empty" | tr '\n' ' ')"
  others=$(grep -oE 'v[0-9]+\.[0-9]+\.[0-9]+' "$file" | sort -u | grep -vxF "$name" || true)
  [[ -z "$others" ]] || fail "$file: names another version: $(echo "$others" | tr '\n' ' ')"
  grep -qxF "## $name" CHANGELOG.md || fail "$file has no '## $name' entry in CHANGELOG.md"
done

if (( failed )); then
  [[ -n "${1:-}" ]] && exit 1
  echo "Bump Cargo.toml, Cargo.lock, CHANGELOG.md and packaging/release-notes/ together, in one pull request." >&2
  exit 1
fi
[[ -n "${1:-}" ]] && exit 0

# The plants: each is one way a release's files drift apart, the message its rule gives, and how it's made in a copy
# of this checkout.
plants=(
  'notes and changelog for the next version, no bump|newest entry is|n=${v%.*}.$((${v##*.}+1)); sed "s/$v/$n/g" packaging/release-notes/$v.md > packaging/release-notes/$n.md; sed -i "0,/^## $v\$/s//## $n\n\n## $v/" CHANGELOG.md'
  'notes for the next version, its changelog entry not on top|newest file is|n=${v%.*}.$((${v##*.}+1)); sed "s/$v/$n/g" packaging/release-notes/$v.md > packaging/release-notes/$n.md; printf "\\n## %s\\n" "$n" >> CHANGELOG.md'
  'a bump with no notes or changelog|newest file is|sed -i "/^\[workspace.package\]/,/^\[/s/^version = .*/version = \"9.9.9\"/" Cargo.toml; sed -i "/^name = \"tafs\(-core\)\?\"\$/{n;s/.*/version = \"9.9.9\"/}" Cargo.lock'
  'Cargo.lock left behind|Cargo.lock has tafs-core|sed -i "/^name = \"tafs-core\"\$/{n;s/.*/version = \"0.0.1\"/}" Cargo.lock'
  'a language left out|its languages are|sed -i "s/^### Polski\$/### Polska/" packaging/release-notes/$v.md'
  'a language with no words|no words under Italiano|awk '"'"'/^### /{skip=($0=="### Italiano")} skip&&!/^### /{next} {print}'"'"' packaging/release-notes/$v.md > n && mv n packaging/release-notes/$v.md'
  'the last version left in the copy|names another version: v0.0.1|sed -i "0,/$v/s//v0.0.1/" packaging/release-notes/$v.md'
  'two languages swapped|its languages are|sed -i "s/^### Deutsch\$/### x/;s/^### Español\$/### Deutsch/;s/^### x\$/### Español/" packaging/release-notes/$v.md'
  'a notes file with no changelog entry|entry in CHANGELOG.md|sed -i "s/^## $v\$/## $v-rc/" CHANGELOG.md'
  'a notes file misnamed|not named vX.Y.Z.md|cp packaging/release-notes/$v.md packaging/release-notes/${v#v}.md'
)
for plant in "${plants[@]}"; do
  copy=$(mktemp -d)
  cp Cargo.toml Cargo.lock CHANGELOG.md "$copy/" && mkdir -p "$copy/packaging" && cp -r packaging/release-notes "$copy/packaging/"
  label=${plant%%|*} rest=${plant#*|}
  expect=${rest%%|*}
  (cd "$copy" && v="$v" bash -c "${rest#*|}")
  # Caught means failed, and by the rule the plant is for: its message, not only another rule's.
  if said=$("$self" "$copy" 2>&1) || [[ "$said" != *"$expect"* ]]; then
    rm -rf "$copy"
    echo "release-check: the plant '$label' was not caught by its rule ('$expect')" >&2
    exit 1
  fi
  rm -rf "$copy"
done

echo "release-check: $v in Cargo.toml, Cargo.lock, CHANGELOG.md and its notes in ${#LANGS[@]} languages (${#plants[@]} plants caught first)."
