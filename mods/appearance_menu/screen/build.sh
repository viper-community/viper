#!/usr/bin/env sh
# Rebuilds ../src/screen.gfx from Screen.hx. HAXE is the Haxe 4 compiler (default: haxe).
set -eu
cd "$(dirname "$0")"
"${HAXE:-haxe}" -cp . -main Screen -swf screen.swf -swf-version 10 -D swf-header=1920:1080:30:000000 -D no-swf-compress \
  -D swf-script-timeout=5 --macro 'addGlobalMetadata("flash.Boot", "@:build(ScreenBuild.rootFields())", false)' "$@"
python -I swf2gfx.py screen.swf ../src/screen.gfx
rm screen.swf
