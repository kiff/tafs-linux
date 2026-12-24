#!/usr/bin/env bash
# The clean Ubuntu 24.04 that a built AppImage is tried on (tools/check-appimage.sh), by its digest: prints its name for
# `docker run`, once it's here. Run as the job's first step it's fetched before the build, so a store that refuses costs a
# minute and not the quarter of an hour of building before it; run again it finds it here and asks nobody.
#
# The store takes no account and counts what the many builds of one machine ask, so a refusal is tried again after a wait.
# A new Ubuntu: `docker buildx imagetools inspect public.ecr.aws/docker/library/ubuntu:24.04` prints its digest.
#
# tools/clean-ubuntu.sh --test  tries the retries with a `docker` of its own.
set -euo pipefail
image=public.ecr.aws/docker/library/ubuntu@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09

# Only by its digest: a tag can be moved, and what it names then would run beside the build.
by_digest() { [[ "$1" =~ ^public\.ecr\.aws/docker/library/ubuntu@sha256:[0-9a-f]{64}$ ]]; }
by_digest "$image" || { echo "clean-ubuntu.sh: $image isn't an Ubuntu by its digest" >&2; exit 1; }

fetch() {
  local wait
  if docker image inspect "$image" >/dev/null 2>&1; then echo "$image"; return 0; fi
  for wait in 15 30 60 120 0; do
    if docker pull --quiet "$image" >&2; then echo "$image"; return 0; fi
    [ "$wait" = 0 ] || { echo "clean-ubuntu.sh: not fetched, tried again in $wait s" >&2; sleep "$wait"; }
  done
  echo "clean-ubuntu.sh: the store refused it five times over some four minutes" >&2
  return 1
}

if [ "${1:-}" = --test ]; then
  # A docker that has nothing until pull number $need, and a sleep that takes no time.
  pulls=0 here='' need=0 out=$(mktemp)
  trap 'rm -f "$out"' EXIT
  docker() {
    case "$1" in
      image) [ -n "$here" ] ;;
      pull) pulls=$((pulls + 1)); [ "$pulls" -ge "$need" ] && here=1 ;;
    esac
  }
  sleep() { :; }
  try() { # what it's called, the pull that works, the pulls it takes, its exit
    pulls=0 here='' need=$2
    local status=0
    fetch >"$out" 2>/dev/null || status=$?
    [ "$pulls" = "$3" ] && [ "$status" = "$4" ] || { echo "clean-ubuntu.sh: $1: $pulls pulls, exit $status"; exit 1; }
    [ "$status" != 0 ] || [ "$(cat "$out")" = "$image" ] || { echo "clean-ubuntu.sh: $1: printed another name"; exit 1; }
  }
  for moved in public.ecr.aws/docker/library/ubuntu:24.04 "${image%?}" "${image/ubuntu/debian}" "$image x"; do
    ! by_digest "$moved" || { echo "clean-ubuntu.sh: takes $moved"; exit 1; }
  done
  try "at once" 1 1 0
  try "refused twice" 3 3 0
  try "refused for good" 9 5 1
  here=1 pulls=0; fetch >/dev/null; [ "$pulls" = 0 ] || { echo "clean-ubuntu.sh: asked again for what's here"; exit 1; }
  echo "clean-ubuntu.sh: its retries hold"
else
  fetch
fi
