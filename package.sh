#!/usr/bin/env bash
set -euo pipefail
target=x86_64-pc-windows-gnu
cargo build --locked --release --target "$target"
base="$PWD/target/$target/release"
export PROGRAM="$base/SimDesk.exe"
export LOADER="$(find "$base/build" -path '*/out/x64/WebView2Loader.dll' -print -quit)"
export BUILD_ID="beta2-$(sha256sum "$PROGRAM" | cut -c1-12)"
icon="$(find "$base/build" -path '*/out/icon.o' -print -quit)"
mkdir -p dist
rustc --edition=2021 --target "$target" -C opt-level=s -C strip=symbols -C link-arg="$icon" portable.rs -o dist/SimDesk.exe
