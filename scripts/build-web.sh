#!/usr/bin/env bash
# Build nAIVE for the browser into web/pkg and, given a game folder, stage
# that game in web/game for the page to load.
#
# Needs clang with the WebAssembly backend and llvm-ar (Homebrew llvm), a
# wasi-libc sysroot (Homebrew wasi-libc) to build Lua, the
# wasm32-unknown-unknown Rust target, and wasm-bindgen-cli matching
# Cargo.lock (0.2.130). Release builds also run wasm-opt (Homebrew binaryen)
# when it's installed, which makes the engine about 10% smaller to download:
#
#   brew install llvm wasi-libc binaryen
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version 0.2.130 --locked
#
# Usage:
#   scripts/build-web.sh [--dev] [game-dir]
#   python3 -m http.server -d web 8000    # then open http://localhost:8000/
#
# Set CARGO to use a different cargo (one whose rustc has the wasm target).
set -euo pipefail
cd "$(dirname "$0")/.."

# The web profile (Cargo.toml) trades a little speed for a smaller download.
profile=web
cargo_profile=(--profile web)
if [[ "${1:-}" == "--dev" ]]; then
  profile=debug
  cargo_profile=()
  shift
fi

brew_prefix="$(brew --prefix 2>/dev/null || true)"
export CC_wasm32_unknown_unknown="${CC_wasm32_unknown_unknown:-$brew_prefix/opt/llvm/bin/clang}"
export AR_wasm32_unknown_unknown="${AR_wasm32_unknown_unknown:-$brew_prefix/opt/llvm/bin/llvm-ar}"
export WASI_SYSROOT="${WASI_SYSROOT:-$brew_prefix/share/wasi-sysroot}"

"${CARGO:-cargo}" build --locked ${cargo_profile[@]+"${cargo_profile[@]}"} -p naive-web --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/pkg --out-name naive_web \
  "target/wasm32-unknown-unknown/$profile/naive_web.wasm"
wasm=web/pkg/naive_web_bg.wasm
if [[ "$profile" == web ]]; then
  if command -v wasm-opt > /dev/null; then
    wasm-opt -O3 "$wasm" -o "$wasm.opt"
    mv "$wasm.opt" "$wasm"
  else
    echo "warning: no wasm-opt (brew install binaryen); the engine is not optimized for size" >&2
  fi
fi
version="$(grep -m1 '^version = ' Cargo.toml | cut -d'"' -f2)"
printf '{"version": "%s"}\n' "$version" > web/naive-web-player.json
echo "built web/pkg for nAIVE $version ($(wc -c < "$wasm" | tr -d ' ') bytes of wasm, $(gzip -9 -c "$wasm" | wc -c | tr -d ' ') gzipped)"

if [[ -n "${1:-}" ]]; then
  scripts/stage-web-game.sh "$1"
fi
