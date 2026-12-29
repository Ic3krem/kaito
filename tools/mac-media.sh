#!/bin/bash
# Builds the music helper into out/mediaremote (BSD-3-Clause; its licence goes along). tools/mac-media.sh
set -euo pipefail
cd "$(dirname "$0")/.."
commit=ca788dc4375c50433e64c7891a8002eda2018a3d # v0.9.1
src=$(mktemp -d); out=out/mediaremote
git -C "$src" init -q
git -C "$src" fetch -q --depth 1 https://github.com/ungive/mediaremote-adapter "$commit"
git -C "$src" checkout -q FETCH_HEAD
cmake -S "$src" -B "$src/build" -DCMAKE_BUILD_TYPE=Release >/dev/null
cmake --build "$src/build" --target MediaRemoteAdapter >/dev/null
rm -rf "$out"; mkdir -p "$out"
cp -R "$src/build/MediaRemoteAdapter.framework" "$src/bin/mediaremote-adapter.pl" "$src/LICENSE" "$out/"
ls "$out"
