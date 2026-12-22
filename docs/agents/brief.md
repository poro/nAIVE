# Agent brief

Read this page, then `docs/roadmap.md`, then your GitHub issue. One agent, one
task, one branch, one pull request.

## Rules

1. Work on one task from `docs/roadmap/tasks.yaml`. Name the branch
   `<family>/<slug>` (example: `a3/entity-spawn`). Claim the issue by assigning
   it to yourself and pushing that branch. A claim with no push for 24 hours
   lapses.
2. Touch only the paths listed on the issue (`owned`). If you need a change
   anywhere else, stop and file an issue labelled `needs-integrator`.
3. Never edit a hot file: workspace `Cargo.toml`, `Cargo.lock`,
   `crates/naive-core/src/command.rs`, `crates/naive-core/src/scene.rs`,
   `crates/naive-sim/src/scripting.rs` (registration),
   `crates/naive-client/src/demos.rs`,
   `crates/naive-sim/tests/replay_games.rs`, `games/README.md`, `README.md`,
   `CLAUDE.md`, `site/index.html`, `.github/workflows/*`.
4. Done means the family's check on the issue passes, and the pull request
   says how it was verified and what was not. Use
   `.github/pull_request_template.md`. A change of more than about 500 lines
   of code gets `/code-review`, with its findings answered in the pull request.
5. When the engine stops you, file an issue labelled `engine-gap` with a
   minimal repro: a scene and script, ideally with a `.nrec` recording. Do not
   work around it in engine code from a content task.
6. Keep the simulation deterministic: no wall clock, no `HashMap` order
   reaching the simulation, randomness only from the run seed
   (`docs/determinism.md`).
7. Original work only. Games, art and briefs are new designs, not recreations
   of existing games.

## Build and test

macOS is the primary development platform. From the repo root:

```sh
cargo build
cargo test --workspace --exclude naive-web --locked
```

CI also runs, and a pull request should be ready for:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --exclude naive-web --all-targets --locked -- -D warnings
cd project && cargo run --locked -p naive-runtime --bin naive -- test
```

`naive test` runs every file in a project's `tests/` directory. Content tasks
that only add Lua, YAML or docs still run the check named on the issue.

## Family checks

The issue's **Check** line is the done condition. Common ones:

| Family | Owns | Check |
|--------|------|-------|
| A1 | `types/naive/<module>.d.lua` | Lua language server finds no undefined names or wrong-type calls in `games/` and `project/`. |
| A2 | `docs/api/<module>/<function>.md` | Signature, arguments, every error, determinism notes, and an example that the matching A3 test runs. |
| A3 | `project/tests/api/<module>_<function>.lua` | `naive test` passes; covers the normal case, each error and edge values; a replay of the test is identical. |
| A5 | `docs/mcp/<tool>.md`, `crates/naive-client/tests/mcp_<tool>.rs` | The tool is tested through the command socket, including error responses. |
| C1 | `games/<slug>/` | `naive test` passes; `recordings/example.nrec` replays identically; the game plays in the browser check. |
| C2 | that demo's files under `project/` | The test passes and the recording replays identically. |

### A3, start to finish

1. Read the issue, for example `[A3.entity.get_position]`.
2. Add only `project/tests/api/entity_get_position.lua`.
3. Cover the normal call, each error the function can raise, and edge values.
4. Run `cd project && naive test tests/api/entity_get_position.lua` (or
   `cargo run --locked -p naive-runtime --bin naive -- test` from `project/`).
5. Record the test and replay it; the replay must match.
6. Open a pull request against `master` using the template. Do not merge it.

If the function's errors are too vague to assert, file `needs-integrator` or
wait for the A4 task on that module. Do not edit `scripting.rs`.

## Pull request

Target `master`. Fill in what changed, how it was verified, and what was not
checked. Do not push to `master`. Do not merge your own pull request.
