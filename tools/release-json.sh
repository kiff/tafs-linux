#!/usr/bin/env bash
# Writes a release's release.json, the file kiff.dev's download page reads to say whether this
# release is signed, and by which key. Its words come from the release's own files, never from a
# switch set by hand:
#   {"signed": true, "signer": "<the release key's fingerprint>"}
#     when SHA256SUMS.asc is a good signature by the release key (tools/verify-signature.sh);
#   {"signed": false, "signer": null}
#     when there's no SHA256SUMS.asc.
# A SHA256SUMS.asc that isn't a good signature by the release key fails, and no file is written:
# a release never says it's signed when it isn't. A release with no release.json reads as unsigned
# on the page, so a missing file only ever errs toward "not signed".
#
# Usage: tools/release-json.sh DIR
#   DIR holds the release's SHA256SUMS (and SHA256SUMS.asc); release.json is written beside them.
set -euo pipefail
dir=${1:?usage: tools/release-json.sh DIR}
root=$(cd "$(dirname "$0")/.." && pwd)

rm -f "$dir/release.json"
# Fails on a bad signature, or a key file that isn't the release key alone.
"$root/tools/verify-signature.sh" "$dir" >/dev/null

if [ -f "$dir/SHA256SUMS.asc" ]; then
  fingerprint=$(sed -n 's/^FINGERPRINT=//p' "$root/tools/verify-signature.sh")
  [[ "$fingerprint" =~ ^[0-9A-F]{40}$ ]] || { echo "No release key fingerprint in verify-signature.sh." >&2; exit 1; }
  # As the README and the download page write it: groups of four, two spaces at the middle.
  signer=$(fold -w4 <<<"$fingerprint" | paste -sd' ' | sed 's/^\(\(.... \)\{5\}\)/\1 /')
  printf '{"signed": true, "signer": "%s"}\n' "$signer" >"$dir/release.json"
else
  printf '{"signed": false, "signer": null}\n' >"$dir/release.json"
fi
cat "$dir/release.json"
