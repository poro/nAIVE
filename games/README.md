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
| 1 | [Peg Orchard](peg-orchard/) | Drop 8 seeds through springy and dead pegs into scoring cups; reach 300. | Static/dynamic bodies, collider restitution/friction, triggers, `on_collision`, `spawn_ex`, impulses, camera shake, `world_to_screen`, HUD | 17 | [#83](https://github.com/poro/nAIVE/pull/83) | [post](https://naive.dev/game-peg-orchard.html) | [#82](https://github.com/poro/nAIVE/issues/82): `set_position` can't move physics bodies (fixed in [#84](https://github.com/poro/nAIVE/pull/84)); headless runner drops spawns; `event_occurred` matches only strings; tracebacks name `test_runner.rs`; stale `naive init` CLAUDE.md; stale HUD / benchmark timeouts with the window in the background; particles are simulated but never drawn |
| 2 | [Lamplighter's Round](lamplighter/) | Walk a walled courtyard at dusk and light six lamps (triggers) before dark; one is on the rooftop. | Character controller, third-person camera, trigger colliders, `find_by_tag`, tags as config, point-light control, Lua-moved entities, HUD, `world_to_screen` | ~20 | [#87](https://github.com/poro/nAIVE/pull/87) | [post](https://naive.dev/game-lamplighter.html) | [#86](https://github.com/poro/nAIVE/issues/86): jumps cancelled at high frame rates (fixed in [#85](https://github.com/poro/nAIVE/pull/85)); injected mouse motion lost before cursor capture; hidden window blocks in `nextDrawable`; commands time out after `scene.load`; no runtime sun/ambient/sky control; no capsule mesh; player yaw not readable from Lua |
| 3 | [Pill Bug Siege](pill-bug-siege/) | A sunflower turret spits seeds at three waves of pill bugs rolling toward its seedling bed. | `spawn_projectile`, `health`/`on_damage`/`on_death`, `collision_damage`, dynamic bodies driven by `set_velocity`, `on_collision` + `entity.damage`, `screen_to_ray` mouse aim, wave tags | ~12 | [#89](https://github.com/poro/nAIVE/pull/89) | [post](https://naive.dev/game-pill-bug-siege.html) | [#88](https://github.com/poro/nAIVE/issues/88): `collision_damage` can't go on mobs that touch each other; projectiles untestable headless (no spawns, no `entity` in the test VM); `get_game_value` returns `true` for tables; `capture_frame` pairs a current scene with a stale HUD while the window isn't presented |
| 4 | [Lamp Against the Moths](moth-light/) | Sweep a lighthouse beam through waves of 1,500, 4,000 and 10,000 moths before they smother the lamp. | `gpu_swarm` (flow field, separation, `attack_damage`), `swarm.spawn`/`damage_line`/`damage_sphere`/`alive`, `swarm.kills`/`swarm.cleared` events, `health`/`on_death`, `screen_to_ray` | ~10 | [#91](https://github.com/poro/nAIVE/pull/91) | [post](https://naive.dev/game-moth-light.html) | [#90](https://github.com/poro/nAIVE/issues/90): `get_game_value` returns `true` for strings; swarm damage is per call (frame-rate dependent if called per frame); swarm kill counts are floats |
| 5 | [Deep Lens](deep-lens/) | Swim a dark dive site and photograph glowing jellyfish made of procedurally generated Gaussian splats; 8 frames to score 300. | Procedural splat PLYs, `gaussian_splat` entities moved/scaled from Lua, Lua-driven camera with a light, `world_to_screen` photo scoring, HUD viewfinder | ~25 | [#95](https://github.com/poro/nAIVE/pull/95) | [post](https://naive.dev/game-deep-lens.html) | [#92](https://github.com/poro/nAIVE/issues/92): `naive init`'s pipeline has no splat pass (splats load but never draw); test `input.inject` ignores bindings for custom actions; 12 splat clouds (~34k splats) cost ~16 ms/frame; long benchmarks hit the 5 s socket limit |
| 6 | [Chime Pond](chime-pond/) | Strike chime stones so their ripples ring every gold stone within a strike budget; three ponds, each a scene. | `events.emit`/`events.on` ripple, `audio.play_sfx`/`play_music` with synthesized WAVs, `scene.load` levels, `screen_to_ray` + `hitscan` picking, generated solvable boards | ~16 | [#98](https://github.com/poro/nAIVE/pull/98) | [post](https://naive.dev/game-chime-pond.html) | [#94](https://github.com/poro/nAIVE/issues/94): `naive run` writes two WAVs into every project (removed from games 1–5 here); no pitch/pan in `play_sfx`; 35 point lights cost ~3 ms/frame |
| 7 | [Lantern Lanes](lantern-lanes/) | Light paper lanterns as they rise past the line with D F J K; sixty of them, faster as the song goes on. | `ui.rect`/`ui.text`/`ui.text_width` for the whole play field, `input.just_pressed` timing windows, synthesized lane notes with `play_sfx`/`play_music`, pooled 3D lanterns | ~7 | [#101](https://github.com/poro/nAIVE/pull/101) | [post](https://naive.dev/game-lantern-lanes.html) | [#96](https://github.com/poro/nAIVE/issues/96): no audio playback position or scheduled sounds; ui has only rects and text |
