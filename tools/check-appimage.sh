#!/usr/bin/env bash
# The AppImage on a clean Ubuntu 24.04 desktop base, run inside an `ubuntu:24.04` container as
# root: tools/check-appimage.sh <the .AppImage> <a directory for the screenshots>.
#
# The container gets what every Ubuntu 24.04 desktop has and the AppImage counts on (linuxdeploy
# leaves those base libraries out on purpose: fribidi, HarfBuzz, fontconfig, FreeType, GL/EGL/GL ES,
# X11, xkbcommon, the Wayland client), plus a virtual display and a font; never GTK 4 or
# libadwaita, which the AppImage must bring itself. Then it fails on:
# - a library the app finds in neither the AppImage nor that base;
# - an image loader that can't find its own libraries. GTK opens those at run time with no
#   LD_LIBRARY_PATH, so each must find them by its own RUNPATH; the SVG one draws every icon;
# - a GTK theme forced as it starts, with which libadwaita's own styles are left out;
# - an icon GTK can't load, in any of the three screens it saves: the first screen, the sign-in,
#   and the sample signed in, whose sidebar draws the app's own icons, then the first screen again
#   with GTK's own renderer (GL), failing on a GL library it can't open, and once more with no GL
#   ES installed, where the app must draw with cairo rather than stop. The container has no MIME
#   database (shared-mime-info), so the AppImage's own is what lets gdk-pixbuf tell an SVG.
set -euo pipefail
app=$(realpath "$1")
out=$(realpath "$2")
work=$(mktemp -d)
cd "$work"

apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
  xvfb xauth fonts-dejavu-core \
  libfribidi0 libharfbuzz0b libfontconfig1 libfreetype6 libexpat1 zlib1g \
  libgl1 libegl1 libgles2 libglx0 libgbm1 libdrm2 \
  libx11-6 libx11-xcb1 libxcb1 libxext6 libxrender1 libxi6 libxrandr2 libxfixes3 \
  libxcursor1 libxinerama1 libxdamage1 libxcomposite1 libxkbcommon0 \
  libwayland-client0 libwayland-cursor0 libwayland-egl1 > /dev/null
if dpkg -l | grep -qE "libgtk-4|libgtk-3|libadwaita|shared-mime-info"; then
  echo "Not clean: GTK, libadwaita or a MIME database is installed." >&2
  exit 1
fi
chmod +x "$app"

"$app" --appimage-extract > /dev/null
libs=$(find squashfs-root/usr/lib -type d | tr "\n" ":")
missing=$(LD_LIBRARY_PATH="$libs" ldd squashfs-root/usr/bin/tafs | grep "not found" || true)
if [ -n "$missing" ]; then
  echo "Not found on a clean Ubuntu 24.04 desktop base:" >&2
  echo "$missing" >&2
  exit 1
fi

echo "::group::Image loaders in the AppImage, and what each finds by itself"
loaders=$(find squashfs-root/usr/lib/gdk-pixbuf-2.0 -name "libpixbufloader-*.so" -type f | sort)
if ! grep -q "libpixbufloader-svg.so" <<< "$loaders"; then
  echo "No SVG image loader in the AppImage." >&2
  exit 1
fi
broken=""
for loader in $loaders; do
  gone=$(ldd "$loader" | grep "not found" || true)
  echo "$loader: ${gone:-every library found}"
  if [ -n "$gone" ]; then broken="$broken$loader"$'\n'"$gone"$'\n'; fi
done
# GTK reads the loaders from this cache (the AppImage's hook points GDK_PIXBUF_MODULE_FILE at it):
# each one it names must be a loader in the AppImage, not a path on the machine it was built on.
cache=squashfs-root/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache
named=$(grep -v "^#" "$cache" | grep '\.so"$' | tr -d '"')
echo "$named"
echo "::endgroup::"
grep -qx "libpixbufloader-svg.so" <<< "$named" || { echo "loaders.cache names no SVG loader." >&2; exit 1; }
for module in $named; do
  case "$module" in
    /*) echo "loaders.cache names a path on the build machine: $module" >&2; exit 1 ;;
  esac
  test -f "$(dirname "$cache")/loaders/$module" || { echo "loaders.cache names $module, not in the AppImage." >&2; exit 1; }
done
if [ -n "$broken" ]; then
  echo "An image loader can't find its libraries by itself, so GTK can't open it:" >&2
  echo "$broken" >&2
  exit 1
fi
# What the AppImage sets as it starts: with a GTK theme forced, libadwaita leaves its styles out, and a sheet is drawn with no ground.
forced=$(GTK_THEME=Adwaita:light APPDIR="$PWD/squashfs-root" bash -c 'source "$1" >&2; echo "${GTK_THEME-}"' _ \
  squashfs-root/apprun-hooks/linuxdeploy-plugin-gtk.sh)
if [ -n "$forced" ]; then
  echo "The AppImage starts with a GTK theme forced: $forced" >&2
  exit 1
fi
rm -rf squashfs-root

export APPIMAGE_EXTRACT_AND_RUN=1 GSK_RENDERER=cairo NO_AT_BRIDGE=1
shot() { # name, then the app's arguments: its screenshot, and what GTK said while drawing it.
  local name=$1
  shift
  timeout 120 xvfb-run -a "$app" "$@" --screenshot "$out/$name.png" 2>&1 | tee "$work/$name.log"
  test -s "$out/$name.png"
}
shot first-screen
shot welcome-ticked --page welcome-ticked
shot sample --sample --signed-in
if grep -h "Failed to load icon" "$work"/*.log | sort -u | grep . >&2; then
  echo "GTK couldn't load those icons." >&2
  exit 1
fi
# The first screen again with GTK's own renderer, as a desktop opens it: GL, through libepoxy,
# which opens the system's GL ES and falls back to drawing in software where there's no GPU. A GL
# library it can't open is a desktop it wouldn't open on.
(unset GSK_RENDERER; shot first-screen-gl)
if grep -h "Couldn't open lib" "$work/first-screen-gl.log" | grep . >&2; then
  echo "GTK's renderer couldn't open its GL library." >&2
  exit 1
fi
# And once more on a system with no GL ES at all (a bare WSL): libepoxy would stop the app there,
# so the app draws with cairo instead, and says so.
dpkg -r --force-depends libgles2 > /dev/null 2>&1
if ldconfig -p | grep -q "libGLESv2.so.2 "; then
  echo "GL ES is still installed." >&2
  exit 1
fi
(unset GSK_RENDERER; shot first-screen-no-gles)
grep -q "no GL ES here: drawing with cairo" "$work/first-screen-no-gles.log" || {
  echo "With no GL ES, the app didn't fall back to cairo." >&2
  exit 1
}
echo "Three screens drawn, every icon loaded, the first again with GTK's own renderer, and with no GL ES."
