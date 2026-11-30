#!/usr/bin/env bash
# Build the Lua checks natively and for the browser, run them natively and in
# Node, and diff the two. Then serve this folder and open index.html in any
# browser to run them there (the page compares with results/native.json).
#
# Needs: clang with the WebAssembly backend and llvm-ar (Homebrew llvm), a
# wasi-libc sysroot (Homebrew wasi-libc), wasm-bindgen-cli 0.2.130, the
# wasm32-unknown-unknown Rust target and Node 22 or later.
set -euo pipefail
cd "$(dirname "$0")"

LLVM_BIN="${LLVM_BIN:-$(brew --prefix llvm 2>/dev/null)/bin}"
export CC_wasm32_unknown_unknown="${CC_wasm32_unknown_unknown:-$LLVM_BIN/clang}"
export AR_wasm32_unknown_unknown="${AR_wasm32_unknown_unknown:-$LLVM_BIN/llvm-ar}"
export WASI_SYSROOT="${WASI_SYSROOT:-$(brew --prefix 2>/dev/null)/share/wasi-sysroot}"

mkdir -p results
cargo run --locked --release --bin native-checks > results/native.json
cargo build --locked --release --target wasm32-unknown-unknown --lib
wasm=target/wasm32-unknown-unknown/release/naive_lua_wasm_spike.wasm
wasm-bindgen --target nodejs --out-dir pkg-node "$wasm"
wasm-bindgen --target web --out-dir pkg-web "$wasm"
node -e 'console.log(require("./pkg-node/naive_lua_wasm_spike.js").run_checks())' > results/node.json

node -e '
const native = require("./results/native.json"), wasm = require("./results/node.json");
let same = 0;
native.forEach((c, i) => {
  const ok = c.output === wasm[i].output;
  same += ok;
  console.log(`${ok ? "same" : "DIFF"}  ${c.name.padEnd(36)} native ${String(c.ms).padStart(6)} ms  wasm ${String(wasm[i].ms).padStart(6)} ms`);
  if (!ok) console.log(`      native: ${c.output}\n      wasm:   ${wasm[i].output}`);
});
console.log(`${same}/${native.length} match native`);
process.exit(same === native.length ? 0 : 1);
'
gz=$(gzip -9c pkg-web/naive_lua_wasm_spike_bg.wasm | wc -c)
echo "browser module: $(wc -c < pkg-web/naive_lua_wasm_spike_bg.wasm) bytes, $gz gzipped"
