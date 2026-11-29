# Games

Small original games built with nAIVE by an AI agent (Claude, Opus 5.5 in
Claude Code), one at a time, starting the night of 2026-11-28. Each game was
built in one session: concept, build, headless tests, a scripted playthrough
in the engine, a post on [naive.dev/games.html](https://naive.dev/games.html),
and its `dev.log` filed as a `dev-log` issue.

Run any of them from its folder:

```sh
cd games/<slug>
naive run
naive test
```

## Ledger

| # | Game | Pitch | Engine features | Minutes | PR | Post | Engine issues found |
|---|------|-------|-----------------|---------|----|------|---------------------|
| 1 | [Peg Orchard](peg-orchard/) | Drop 8 seeds through springy and dead pegs into scoring cups; reach 300. | Static/dynamic bodies, collider restitution/friction, triggers, `on_collision`, `spawn_ex`, impulses, camera shake, `world_to_screen`, HUD | 17 | [#83](https://github.com/poro/nAIVE/pull/83) | [post](https://naive.dev/game-peg-orchard.html) | [#82](https://github.com/poro/nAIVE/issues/82): `set_position` can't move physics bodies (kinematic bodies can't be driven from Lua); headless runner drops spawns; `event_occurred` matches only strings; tracebacks name `test_runner.rs`; stale `naive init` CLAUDE.md; stale HUD / benchmark timeouts with the window in the background; particles are simulated but never drawn |
