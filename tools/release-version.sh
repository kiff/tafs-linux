#!/usr/bin/env bash
# The version a release is started with, checked before anything else runs: v and three numbers,
# and the one Cargo.toml's [workspace.package] carries, so the app says which version it is. The
# AppImage workflow runs it in a job of its own ahead of the signing environment's gate, so a wrong
# version stops before anyone is asked to approve that gate.
#   tools/release-version.sh VERSION              checks VERSION against this checkout's Cargo.toml
#   tools/release-version.sh VERSION CARGO_TOML   against that file (the tests' planted copies)
set -euo pipefail
version=${1:?usage: tools/release-version.sh VERSION [CARGO_TOML]}
toml=${2:-$(dirname "$0")/../Cargo.toml}
if ! [[ "$version" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "The version is v and three numbers, as v0.1.0: not '$version'." >&2
  exit 1
fi
app=$(awk '/^\[workspace.package\]/{p=1;next} /^\[/{p=0} p && /^version *=/{gsub(/[" ]/,"",$0); sub(/^version=/,""); print; exit}' "$toml")
if [ "v$app" != "$version" ]; then
  echo "Cargo.toml says v$app, not $version: bump it in a PR first." >&2
  exit 1
fi
echo "$version is Cargo.toml's version."
