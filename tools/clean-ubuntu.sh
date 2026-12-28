#!/usr/bin/env bash
# The clean Ubuntu 24.04 that a built AppImage is tried on (tools/check-appimage.sh), by its digest: prints its name for
# `docker run`, once it's here. Run as the job's first step it's fetched before the build, so a store that refuses costs a
# minute and not the quarter of an hour of building before it; run again it finds it here and asks nobody.
#
# A store takes no account and counts what the many builds of one machine ask. So where one refuses the other is asked, and both
# again after a wait. They hold the same Ubuntu: the digest says what it is, whichever store gave it.
# A new Ubuntu: `docker buildx imagetools inspect public.ecr.aws/docker/library/ubuntu:24.04` prints its digest.
#
# tools/clean-ubuntu.sh --test  tries the retries with a `docker` of its own.
set -euo pipefail
digest=sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09
images=("public.ecr.aws/docker/library/ubuntu@$digest" "docker.io/library/ubuntu@$digest")

# Only by its digest: a tag can be moved, and what it names then would run beside the build.
by_digest() { [[ "$1" =~ ^(public\.ecr\.aws/docker|docker\.io)/library/ubuntu@sha256:[0-9a-f]{64}$ ]]; }
for image in "${images[@]}"; do
  by_digest "$image" || { echo "clean-ubuntu.sh: $image isn't an Ubuntu by its digest" >&2; exit 1; }
done

fetch() {
  local wait image
  for image in "${images[@]}"; do
    if docker image inspect "$image" >/dev/null 2>&1; then echo "$image"; return 0; fi
  done
  for wait in 15 30 60 120 0; do
    for image in "${images[@]}"; do
      if docker pull --quiet "$image" >&2; then echo "$image"; return 0; fi
    done
    [ "$wait" = 0 ] || { echo "clean-ubuntu.sh: neither store gave it, tried again in $wait s" >&2; sleep "$wait"; }
  done
  echo "clean-ubuntu.sh: both stores refused it five times over some four minutes" >&2
  return 1
}

if [ "${1:-}" = --test ]; then
  # A docker that has nothing until pull number $need, counted over both stores or in $only alone, and a sleep that takes no time.
  first=${images[0]} second=${images[1]}
  pulls=0 here='' need=0 only='' out=$(mktemp)
  trap 'rm -f "$out"' EXIT
  docker() {
    case "$1" in
      image) [ -n "$here" ] && [ "$3" = "$here" ] ;;
      pull)
        pulls=$((pulls + 1))
        [ "$pulls" -ge "$need" ] && [ "${only:-$3}" = "$3" ] && here=$3
        ;;
    esac
  }
  sleep() { :; }
  try() { # what it's called, the pull that works, the one store that gives it or none, the pulls it takes, its exit, the name it prints
    pulls=0 here='' need=$2 only=$3
    local status=0
    fetch >"$out" 2>/dev/null || status=$?
    [ "$pulls" = "$4" ] && [ "$status" = "$5" ] || { echo "clean-ubuntu.sh: $1: $pulls pulls, exit $status"; exit 1; }
    [ "$(cat "$out")" = "$6" ] || { echo "clean-ubuntu.sh: $1: printed another name"; exit 1; }
  }
  for moved in public.ecr.aws/docker/library/ubuntu:24.04 docker.io/library/ubuntu:24.04 "${first%?}" "${second%?}" \
    "${second/ubuntu/debian}" "${second/library/somebody}" "evil.example/$second" "$second x"; do
    ! by_digest "$moved" || { echo "clean-ubuntu.sh: takes $moved"; exit 1; }
  done
  [ "${first#*@}" = "${second#*@}" ] || { echo "clean-ubuntu.sh: the stores are asked for two different Ubuntus"; exit 1; }
  try "at once" 1 '' 1 0 "$first"
  try "the first store refuses, the second gives" 1 "$second" 2 0 "$second"
  try "both refused twice" 5 '' 5 0 "$first"
  try "refused for good" 99 '' 10 1 ''
  for here in "$first" "$second"; do
    pulls=0; fetch >"$out"
    [ "$(cat "$out")" = "$here" ] && [ "$pulls" = 0 ] || { echo "clean-ubuntu.sh: asked again for what's here"; exit 1; }
  done
  echo "clean-ubuntu.sh: its retries hold"
else
  fetch
fi
