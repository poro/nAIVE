# lua-src
[![Build Status]][github-actions]

[Build Status]: https://github.com/mlua-rs/lua-src-rs/workflows/CI/badge.svg
[github-actions]: https://github.com/mlua-rs/lua-src-rs/actions

This crate contains the sources of Lua 5.1/5.2/5.3/5.4/5.5 and logic to build them.
Intended to be consumed by the [mlua-sys] crate.

[mlua-sys]: https://crates.io/crates/mlua-sys

# License

This project is licensed under [MIT license](http://opensource.org/licenses/MIT)

# nAIVE patches

nAIVE builds its own copy of Lua 5.4.9 from here (`[patch.crates-io]` in
the workspace `Cargo.toml`). Every change is marked `nAIVE patch` in the
source.

- `src/lib.rs`: builds Lua for `wasm32-unknown-unknown` (the browser)
  against wasi-libc, and asks cargo to rebuild when the C sources change.
- Determinism, so the same script does the same thing on every run
  (`docs/determinism.md`):
  - `lstate.c`: a fixed string-hash seed instead of one from the time and
    addresses, so `pairs()` visits string keys in the same order.
  - `lobject.h`, `lstate.h`, `lstate.c`, `lgc.c`, `ltable.c`: every
    collectable object gets a creation number (`hid`), and tables hash
    table, function and userdata keys by it instead of by address.
    `lua_naive_setnexthid` (declared in `lua.h`) restarts the numbering;
    the engine calls it before a scene's scripts load.
  - `lmathlib.c`: a new state's `math.random` starts from a fixed seed
    instead of the time and an address (the engine reseeds it per run).
  - `ltablib.c`: a fixed pivot for `table.sort` instead of one from the
    clock.
  - `lstring.c`: `luaS_new` skips the string cache keyed by C string
    addresses, whose hits and misses (and so how many objects a run makes)
    depended on where the host allocated its strings.

