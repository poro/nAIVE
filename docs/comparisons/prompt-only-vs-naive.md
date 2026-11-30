# Prompt-only vs nAIVE: two games, measured

*2026-11-29. Two games, one run each, one machine (Apple M4 Max), one model
(Claude Opus 5.5). A small sample, not a benchmark. Clock times are Arizona
time on the night of 28 November.*

*Updated 2026-11-30: [#106](https://github.com/poro/nAIVE/pull/106), merged after these runs, draws
particles on master. The results below are still those of nAIVE 0.1.26.*

The question: what does building a game on nAIVE buy an AI agent, compared
with prompting the same model to build the game in the browser on a stack it
picks itself? To find out, the first two games from the overnight
[games run](../../games/README.md) were rebuilt as prompt-only browser games
from their written rules alone, and both versions of each were measured the
same way.

## Verdict

The prompt-only versions got every rule on the checklist right: 34 of 34
shipped rules, plus the two design items the nAIVE posts say were cut. The
nAIVE versions got 29 of 34 and neither cut item. Every nAIVE miss traces to
a gap in nAIVE 0.1.26 (no particle drawing, no Lua control of the sky or sun,
jumps cancelled at high frame rates, kinematic bodies that Lua can't move),
and three of those four gaps (all but the sky and sun) are now fixed on
master, though not yet in a release. nAIVE reached first
playable sooner (about 6 minutes against 8 and 10), took about half as many
hand-written lines, and rendered 1.4–1.8× faster at the same resolution. But
the browser versions already ran at 300–430 fps, well over twice a 120 Hz
display, so that extra speed changes nothing a player would see in games this
size. On
this evidence nAIVE makes the agent faster and its code smaller, but it does
not yet make the game better, and it loses wherever the engine lacks a
feature the browser stack already has.

## Results

### Peg Orchard (game 1, [#83](https://github.com/poro/nAIVE/pull/83))

Drop eight seeds through 46 springy and dead pegs into scoring cups and
reach 300.

| | nAIVE 0.1.26 | Prompt-only (three.js) |
|---|---|---|
| Stack | YAML scenes + Lua, Rapier physics from the engine | three.js 0.170 (vendored), hand-written 2D circle physics, DOM HUD |
| Minutes to first playable | **6.0** (22:34 → 22:40) | 7.7 (23:14 → 23:22) |
| Total work time | ~12 min to a finished game, 16 min to the PR with post and dev.log | ~28 min, of which ~13 were spent on headless Chromium hanging under GPU contention (see below) |
| Hand-written lines (non-blank) | **696**: 211 Lua, 287 Python board generator, 139 YAML, 59 tests. Generated scene YAML (4,600) not counted. | 1,079: 813 game (JS/HTML), 266 tests |
| Playthrough scripts outside the game | 45 | 165 |
| Fix iterations | 7, three of them engine workarounds (`set_position` can't move bodies, `event_occurred` matches only strings, HUD sized in physical pixels); plus 1 balance change | 5 in the game and tests; plus 5 in its playtest harness, mostly the headless browser hang |
| Rule tests | 5, `naive test`, **5/5 pass** (under a second) | 21, `node --test`, **21/21 pass** |
| Checklist, shipped rules | **15 / 16** | **16 / 16** |
| Checklist, cut for engine reasons | 0 / 1 (the sweeping branch is a static bar) | 1 / 1 |
| Frame rate, 2560×1440 | **559, 559, 598 fps** (1.67–1.79 ms) | 433, 414, 361 fps |

### Lamplighter's Round (game 2, [#87](https://github.com/poro/nAIVE/pull/87))

Walk a walled courtyard at dusk and light six lamps in 75 seconds. Wind
lanes cost 5 seconds, and one lamp is on a rooftop.

| | nAIVE 0.1.26 | Prompt-only (three.js) |
|---|---|---|
| Stack | YAML + Lua, the engine's character controller, third-person camera and triggers | three.js 0.187 (vendored), hand-written kinematic character controller and camera, DOM HUD |
| Minutes to first playable | **5.9** (22:55 → 23:01; about 5 without a side task on game 1's post) | 9.7 (23:23 → 23:33) |
| Total work time | ~10 min to a finished game, 16 min to the PR, including a 2-minute engine fix and the post | ~17 min |
| Hand-written lines (non-blank) | **589**: 166 Lua, 215 Python courtyard generator, 137 YAML, 71 tests. Generated scene YAML (2,529) not counted. | 1,257: 892 game, 365 tests |
| Playthrough scripts outside the game | 76 | 108 |
| Fix iterations | 2, both engine workarounds (jumps cancelled, so a ramp was added; particles not drawn, so the wind became Lua-moved leaves); plus 2 look and balance changes | 3 in the game and tests (three r187 API changes, a test checking before landing, a Node 24 test glob); plus 1 in the harness |
| Rule tests | 7, `naive test`, headless through the real character controller, **7/7 pass** (under a second) | 14: 9 in Node, 5 driving the page in headless Chromium; **14/14 pass** (48 s) |
| Checklist, shipped rules | **14 / 18** | **18 / 18** |
| Checklist, cut for engine reasons | 0 / 1 (no fountain spray) | 1 / 1 |
| Frame rate, 2560×1440 | **660, 577, 579 fps** (1.51–1.73 ms) | 299, 320, 348 fps |

### The checklists

Each item was played through a scripted run by me. "Forced" means the state
was set up directly before the rule was played through. On nAIVE that was
`run_lua`; on the web it was a URL parameter the game already had. It was
needed for rules a short scripted run can't reach on its own.

**Peg Orchard**

| # | Rule (from the post) | nAIVE | Web |
|---|---|---|---|
| 1 | A/D and arrows slide the dropper; it stops at the edges | ✓ (±4.7) | ✓ (±4.5) |
| 2 | Space drops a seed; seeds left goes down by one | ✓ | ✓ |
| 3 | Eight seeds a game; no ninth | ✓ | ✓ |
| 4 | Apples springy, walnuts dead (rebound ÷ impact speed, seed dropped onto each) | ✓ 0.60 vs 0.20 | ✓ 0.85 vs 0.04 |
| 5 | Golden pear: +5 every touch | ✓ (6–8 rings a game) | ✓ (rare on this board: 4 touches in about 45 seeds) |
| 6 | Cups 10, 25, 50, 150, 50, 25, 10 left to right; scored seed removed | ✓ | ✓ |
| 7 | Q/E gust the falling seed, three per seed | ✓ (4th press: no gust event) | ✓ (4th press: no change) |
| 8 | A seed resting 10 s is written off, no points | ✓ forced (ledge spawned under the dropper): 10.0 s | ✓ played (seed balanced on a walnut): 10.3 s |
| 9 | 300 within eight seeds wins, with an end screen | ✓ played: 340 in 7 seeds | ✓ played: 355 in 6 seeds |
| 10 | Eight seeds without 300 loses, with an end screen | ✓ played: 270 | ✓ played: 80, 45 |
| 11 | R starts over | ✓ | ✓ |
| 12 | HUD: score and seeds left | ✓ | ✓ |
| 13 | Cup values drawn over the cups | ✓ | ✓ |
| 14 | The 150 cup shakes the camera | ✓ (whole frame shifts in `screenshot_diff`) | ✓ |
| 15 | Particle burst when a seed scores | ✗ simulated, never drawn ([#106](https://github.com/poro/nAIVE/pull/106) draws them on master) | ✓ visible in the cup |
| 16 | 46 pegs between walls, front glass keeps seeds in the plane | ✓ (45 + pear; \|z\| ≤ 0.1) | ✓ (2D physics behind a glass mesh) |
| — | *Cut:* a branch sweeps across the board | ✗ static: Lua couldn't move a kinematic body ([#84](https://github.com/poro/nAIVE/pull/84) fixes it on master) | ✓ |

**Lamplighter's Round**

| # | Rule (from the post) | nAIVE | Web |
|---|---|---|---|
| 1 | WASD walk | ✓ | ✓ |
| 2 | The mouse turns the camera | ✓ after a click captures the cursor | ✓ drag or pointer lock |
| 3 | Shift runs | ✓ 5.6 → 9.5 m/s | ✓ 4.2 → 7.5 m/s |
| 4 | Space jumps | ✗ unreliable: one press rose 2.5 m, most rose ≤ 0.5 m (cancelled; [#85](https://github.com/poro/nAIVE/pull/85) fixes it on master) | ✓ 5 of 5 rose 1.3 m |
| 5 | Walking into a lamp's base lights it (glow and light) | ✓ | ✓ |
| 6 | A lit lamp isn't counted twice | ✓ | ✓ |
| 7 | Lamps flare, then flicker | ✓ | ✓ (light 48 → ~13, flickering) |
| 8 | All six before the clock ends wins, showing time to spare | ✓ played: 25.2 s left | ✓ played: 24.8 s left |
| 9 | The clock reaching zero loses, showing lamps lit | ✓ forced (clock set to 6 s) | ✓ forced (`?roundTime=8`) |
| 10 | Crossing a wind lane costs 5 s, with a blue flash and shake | ✓ | ✓ |
| 11 | Leaves drift over the wind lanes | ✓ | ✓ |
| 12 | Rooftop lamp reachable up the ramp | ✓ | ✓ |
| 13 | Rooftop reachable by jumping up the crates | ✗ reached the second crate, never the roof (jump bug; [#85](https://github.com/poro/nAIVE/pull/85) fixes it on master) | ✓ |
| 14 | R starts a new round | ✓ | ✓ |
| 15 | Walled in; the player collides with walls and crates | ✓ | ✓ |
| 16 | HUD (lamps, seconds) and a marker over every unlit lamp | ✓ | ✓ (with distances) |
| 17 | The scene darkens as the clock runs down | ✗ partly: frame brightness 109 → 102, sky unchanged (Lua can't reach the sun, ambient or sky) | ✓ 51 → 6.5 |
| 18 | The lamplighter carries a lantern at their side | ✗ a fixed world offset; it doesn't follow the camera (Lua can't read the look direction) | ✓ |
| — | *Cut:* a fountain with a particle spray | ✗ fountain only (particles weren't drawn; [#106](https://github.com/poro/nAIVE/pull/106) fixes that on master) | ✓ |

Defects found in play beyond the checklist: in the web Lamplighter the camera
can pass through the fountain spray, which then fills the screen with large
white squares. The web agent listed related camera clipping (ramp, fountain,
lamp poles) as unfinished. I saw no defects like it in the nAIVE versions'
captures.

## What one side couldn't do

- **Distribution: nAIVE loses.** A web version is 1.3 MB (Peg Orchard) or
  2.1 MB (Lamplighter) of static files that run from a URL in any WebGL2
  browser. A nAIVE game needs the 31.6 MB `naive` binary on macOS, or an app
  from `naive build` that must be signed with an Apple Developer ID and
  notarized before anyone else's Mac will open it. Linux is checked in CI with
  software Vulkan but otherwise untested, and Windows is unsupported. nAIVE's browser target
  ([web-playground-plan.md](../web-playground-plan.md)) is at v0 (it draws a
  clear colour).
- **Engine features the browser stack simply has: nAIVE loses.** The two web
  agents wrote particles, sky and sun dimming and a jumping character
  controller themselves (the controller, the largest of these, is 145 lines).
  On nAIVE 0.1.26 the agent couldn't have them at all, because the engine
  doesn't draw particles and doesn't let Lua reach the sun, sky or a working
  jump. That accounts for every checklist miss. Master now draws particles
  and has the jump fix; Lua still can't reach the sun or sky.
- **Driving the game from outside: different, not better.** The nAIVE agent
  drove the live engine over its command socket (`inject_input`, `run_lua`,
  `capture_frame`, `benchmark`). It paid for that with a window that stalls
  whenever it's covered (scripts must bring it to the front first), commands
  that time out for a few seconds after a scene reload, and injected mouse
  motion that is dropped until a click captures the cursor. The web agents
  drove headless Chromium through Playwright and read `window.game`. They
  paid for that with a headless WebGL context that hung while other GPU work
  ran: about 13 minutes of the Peg Orchard build.
- **Tests.** nAIVE's runner steps the same frame schedule as the game, so the
  Lamplighter tests walk the real character controller headless in under a
  second. But it can't spawn entities, so both games generate their test
  scenes from Python scripts. The web agents wrote more tests, including
  five end-to-end tests that drive the actual page (48 s).

## Where nAIVE won

- **Speed to first playable**: 6.0 vs 7.7 minutes and 5.9 vs 9.7 minutes.
  The web agents had to pick and vendor a stack and write physics and a
  character controller before anything moved.
- **Code**: about half the hand-written lines in both games. Physics,
  triggers, the character controller, the camera, lighting and shadows come
  from the engine.
- **Frame rate**: 1.4× (Peg Orchard) and 1.8× (Lamplighter), medians of
  three runs measured back to back. Both sides are far above a 120 Hz display, so for these games
  that is headroom, not something a player sees.
- **Total time**: about 12 and 10 minutes to a finished game, against about
  28 and 17. That gap is less certain than the others, because of the
  differences listed under "What isn't level".

## How the comparison was run

**Games.** The first two games the overnight games session merged into
`games/README.md`: [Peg Orchard](../../games/peg-orchard/) and
[Lamplighter's Round](../../games/lamplighter/).

**nAIVE side.** What that session shipped: Claude Opus 5.5 in Claude Code
(effort `xhigh`), nAIVE 0.1.26 from Homebrew, driving the engine over its
command socket with the same commands the MCP tools send. It designed each
game itself, built it, wrote `naive test` tests, ran a scripted playthrough,
wrote the naive.dev post and filed the dev.log. Its times, fixes and
first-playable moments come from its session transcript.

**Prompt-only side.** A fresh Claude Opus 5.5 subagent per game (default
subagent effort). It got only the game's concept and rules as written in its
naive.dev post, including the parts the post says were cut for engine
reasons. It was told not to read the nAIVE repo or naive.dev, to pick its own
browser stack, to match the original's lit, shadowed 3D look, and to stop at
about 60 minutes. It had the same deliverables minus the post: the game,
automated rule tests, a scripted check in a browser, the game state on
`window.game`, and a `BUILD-LOG.md` with its start, first-playable and end
times and every fix. Both agents independently chose three.js with no
physics library. The builds live outside this repository.

**Measurements.**

- *Minutes to first playable*: from the start of the game's work to the
  first time the running game let the player do the core action end to end.
  In Peg Orchard that means moving, dropping a seed, and watching it fall
  and score. In Lamplighter it means walking into a lamp and seeing it light
  and count. nAIVE: from the transcript. Web: from `BUILD-LOG.md`, checked
  against the agent's transcript.
- *Lines*: non-blank lines in files the agent wrote: code, tests, config and
  tools. Not counted: READMEs and logs, files `naive init` wrote that the
  agent left alone, scene YAML written by the agent's own generator scripts
  (the scripts are counted), lockfiles, `node_modules`, and vendored
  three.js.
- *Fix iterations*: changes made because something the agent ran or tested
  didn't work. Balance and look changes, and changes to playthrough harnesses
  outside the game, are counted separately.
- *Rule tests*: the agents' own tests, rerun by me on the finished builds.
- *Checklist*: one list per game, derived from the post, played through a
  scripted run.
  - nAIVE: `inject_input` for keys and mouse, `run_lua` to read state, and
    `capture_frame` and `screenshot_diff` for what's on screen, over the
    command socket.
  - Web: Google Chrome driven by Playwright, using real key and mouse events
    and `window.game` reads, with screenshots. The plan was the built-in
    browser pane. While hidden, the pane throttled the page to about 8 fps,
    so with Mark's OK the runs moved to a visible Chrome window with
    background throttling off.
- *Frame rate*: three runs per game, all back to back on the same machine
  within a few minutes. Each side built its own art, so the scenes are
  comparable in kind, not identical. Both scenes were in the same state: Peg
  Orchard's board with no seed in flight, and Lamplighter at the start of a
  round.
  - nAIVE: `benchmark`, 600 frames back to back offscreen at 2560×1440,
    simulation included, no vsync.
  - Web: Chrome at 2560×1440, device pixel ratio 1, with
    `--disable-gpu-vsync --disable-frame-rate-limit`, counting
    `requestAnimationFrame` over 5 s with the game running as shipped.
  - The posts quote higher nAIVE figures (1,092–1,317 and 1,487–1,546 fps)
    measured the night before on a quieter machine. Only the back-to-back
    pairs here are comparable.

### What isn't level

- The web agents got a finished design. The nAIVE agent designed each game,
  wrote the post and the dev.log issue, and during Lamplighter also fixed an
  engine bug in a separate PR. The "finished game" times above cut those out
  where the transcript shows them.
- The nAIVE agent ran at `xhigh` effort, the web agents at the default
  subagent effort. The web agents knew they had 60 minutes; the nAIVE agent
  paced itself.
- The two web builds ran at the same time as each other and as my nAIVE
  measurements, so they competed for the GPU. That is the likely cause of
  the headless-browser hang that cost the Peg Orchard build about 13
  minutes. Both web builds were also interrupted overnight when the Claude
  Code process exited and were resumed the next morning. The gap is not
  counted.
- Two games, one run each. A different pair of games, ones that need what
  the browser lacks (thousands of physics bodies, splats, swarms), could
  come out the other way.

## Follow-ups this suggests

- ~~Draw particles.~~ Done on master in [#106](https://github.com/poro/nAIVE/pull/106), merged after these
  runs. A particle burst or spray was part of both designs.
- Let Lua set the sun, ambient light and sky, and read the camera's look
  direction.
- Release #84, #85 and #106. Rerun on a release that has them, and three of
  the five nAIVE checklist misses (the particle burst, the jump, the crate
  route) should flip, and both cut items (the sweeping branch, the fountain
  spray) become buildable. The dusk and the lantern need the Lua access
  above.
- Fix the covered-window stall. It cost both nAIVE sessions time and every
  scripted run here had to work around it.
- Distribution is the largest gap for anyone who wants to share a game: the
  web playground beyond v0, or a signed app path that doesn't need each
  author's Developer ID.
