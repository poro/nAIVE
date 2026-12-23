//! `naive init` — scaffold a new nAIVE game project.

use std::fs;
use std::path::Path;

pub fn create_project(name: &str) -> Result<(), String> {
    let root = Path::new(name);

    if root.symlink_metadata().is_ok() {
        return Err(format!("Directory '{}' already exists", name));
    }

    let project_name = project_name(root)?;
    let yaml_name = yaml_scalar(&project_name)?;
    let yaml_scene_name = yaml_scalar(&format!("{project_name} — Main Scene"))?;

    println!("Creating nAIVE project: {}", name);

    // Create directory tree
    let dirs = [
        "",
        "scenes",
        "logic",
        "assets",
        "assets/meshes",
        "assets/materials",
        "assets/textures",
        "assets/audio",
        "shaders",
        "shaders/passes",
        "shaders/modules",
        "pipelines",
        "input",
        "events",
        "tests",
        "docs",
    ];

    for dir in &dirs {
        let path = root.join(dir);
        fs::create_dir_all(&path)
            .map_err(|e| format!("Failed to create {}: {}", path.display(), e))?;
    }

    // naive.yaml
    write_file(
        &root.join("naive.yaml"),
        &format!(
            r#"name: {yaml_name}
version: "0.1.0"
engine: "naive-runtime"
default_scene: "scenes/main.yaml"
default_pipeline: "pipelines/render.yaml"

# audio:
#   generate_default_sounds: false  # skip writing placeholder WAVs on start

test:
  directory: "tests"

build:
  targets:
    - "macos"
    - "linux"

dev_log:
  enabled: true
  submit_on_complete: true
"#
        ),
    )?;

    // CLAUDE.md
    write_file(
        &root.join("CLAUDE.md"),
        &format!(
            r#"# {project_name} — nAIVE Game Project

This is a game built with the nAIVE engine. Games are NOT Rust projects — they are
YAML scenes + Lua scripts + assets, run by the `naive` binary.

## Project Structure
- `naive.yaml` — Project configuration (name, version, default scene/pipeline)
- `scenes/` — Scene definitions (YAML) — entities, components, world settings
- `logic/` — Game scripts (Lua) — attached to entities via the `script` component
- `assets/` — Meshes (.gltf, .glb, .ply), materials (.yaml), textures (.png, .jpg), audio (.ogg, .wav)
- `shaders/` — Custom SLANG shaders (passes/ and modules/)
- `pipelines/` — Render pipeline definitions (YAML)
- `input/` — Input binding configurations (YAML)
- `events/` — Event schema definitions (YAML)
- `tests/` — Automated Lua test scripts (headless, no GPU needed)
- `docs/` — PRD, game design documents, and project notes

## Commands
- `naive run` — Run the game (loads default_scene from naive.yaml)
- `naive run --scene scenes/other.yaml` — Run a specific scene
- `naive test` — Run all tests (discovers test_*.lua in tests/)
- `naive test tests/test_basic.lua` — Run a specific test file
- `naive build` — Bundle for standalone distribution (for the platform you run it on)

## Development Workflow
- Edit YAML scenes to add/modify entities and components
- Write Lua scripts for game logic (attached via `script` component)
- The engine hot-reloads scenes, scripts, materials, and shaders on file save
- Use `naive test` to verify gameplay logic in headless mode
- Pipeline `builtin:` shaders are provided by the engine; custom `.slang` passes must compile successfully for `naive build`
- Without the Slang SDK, custom passes need a precompiled `<name>.slang.wgsl` artifact (or a direct `.wgsl` reference)
- Each entity has a unique string `id` in the scene YAML — this is how Lua references entities

## Scene Format (YAML)

Scenes define entities with components:

```yaml
name: "Scene Name"
settings:
  ambient_light: [0.3, 0.3, 0.35]   # RGB
  gravity: [0, -9.81, 0]             # physics gravity

entities:
  - id: my_entity                    # unique string ID
    components:
      transform:
        position: [x, y, z]
        rotation: [pitch, yaw, roll]  # degrees
        scale: [sx, sy, sz]
      mesh_renderer:
        mesh: procedural:cube         # see "Available Meshes" below
        material: assets/materials/mat.yaml
      rigid_body:
        body_type: dynamic            # dynamic | fixed | kinematic
      camera:
        fov: 75
        mode: third_person            # first_person | third_person
        distance: 5.0                 # orbit distance (third_person)
        height_offset: 2.0            # above player (third_person)
        pitch_limits: [-60, 75]       # look up/down limits in degrees
      collider:
        shape: cuboid                 # cuboid | sphere | capsule
        half_extents: [x, y, z]       # for cuboid
      point_light:
        color: [r, g, b]
        intensity: 15.0
        range: 100.0
      script:
        source: logic/my_script.lua
      player: {{}}                      # marks as FPS player
      character_controller:
        speed: 5.0
        jump_force: 8.0
      health:
        max: 100                        # current defaults to max
      collision_damage:
        damage: 25                      # damage dealt on contact
        destroy_on_hit: false           # destroy self after hitting
```

### Available Components

`transform`, `camera`, `mesh_renderer`, `point_light`, `directional_light`,
`rigid_body`, `collider`, `character_controller`, `player`, `script`,
`gaussian_splat`, `tags`, `health`, `collision_damage`.

### Available Meshes

- `procedural:cube` — unit cube (built-in)
- `procedural:sphere` — UV sphere, radius 0.5 (built-in)
- `procedural:plane` — XZ plane, 1x1 (built-in)
- `procedural:cylinder` — Y-axis cylinder, radius 0.5, height 1.0 (built-in)
- `procedural:cone` — Y-axis cone, radius 0.5, height 1.0 (built-in)
- `procedural:torus` — torus (donut), major radius 0.3, minor radius 0.1 (built-in)
- `procedural:capsule` — Y-axis capsule, radius 0.5, cylinder height 1.0 (built-in)
- `assets/meshes/file.gltf` — load a glTF/GLB model file
- `assets/meshes/file.ply` — load a PLY point cloud
- If a mesh file is missing, the engine silently falls back to a procedural cube

### Material Format

Materials are YAML files in `assets/materials/`:

```yaml
shader: shaders/passes/mesh_forward.slang
properties:
  base_color: [r, g, b]    # 0.0-1.0
  roughness: 0.5            # 0.0 (smooth) to 1.0 (rough)
  metallic: 0.0             # 0.0 (dielectric) to 1.0 (metal)
  emission: [r, g, b]       # emissive color (0 = no glow)
  albedo_map: assets/textures/brick.png    # optional texture (PNG/JPG/WEBP)
  normal_map: assets/textures/brick_n.png  # optional normal map
blend_mode: opaque           # opaque | transparent
cull_mode: back              # back | front | none
```

Textures are multiplied by base_color, so use `[1,1,1]` for unmodified texture appearance.
All procedural meshes have UV coordinates for texture mapping.

## Lua Scripting API — COMPLETE REFERENCE

### Script Lifecycle

Scripts are attached to entities. Each script runs in its own sandbox.
The variable `_entity_string_id` contains this entity's YAML id.
Use the `self` table for per-script persistent state.

Only `math`, `string`, `table`, `utf8` and the base functions are available:
there is no `os`, `io`, `require`, `package`, `coroutine` or `debug`.
A script that runs too long in one call (50 million Lua instructions) or uses
too much memory (256 MB across all scripts) is stopped until its file is saved again.

```lua
function init()              -- called once on entity creation
function update(dt)          -- called every frame (dt = seconds)
function fixed_update(dt)    -- called at fixed physics timestep
function on_destroy()        -- called when entity is destroyed
function on_collision(other_entity_id)    -- physics collision
function on_trigger_enter(other_entity_id) -- trigger volume enter
function on_trigger_exit(other_entity_id)  -- trigger volume exit
function on_damage(amount, source_id)     -- entity took damage (requires health component)
function on_death()                       -- entity health reached 0 (requires health component)
function on_reload()         -- called after hot-reload
```

### Entity API — `entity.*`

All functions take an entity's string ID as the first argument:

```lua
-- Transform
local x, y, z = entity.get_position(id)
entity.set_position(id, x, y, z)
local pitch, yaw, roll = entity.get_rotation(id)   -- returns degrees
entity.set_rotation(id, pitch_deg, yaw_deg, roll_deg)
local sx, sy, sz = entity.get_scale(id)
entity.set_scale(id, sx, sy, sz)

-- Entity queries
local alive = entity.exists(id)  -- true if entity is in the world

-- Lighting
entity.set_light(id, intensity)
entity.set_light_color(id, r, g, b)
entity.set_sun(id, intensity)
entity.set_sun_color(id, r, g, b)
entity.set_sun_direction(id, x, y, z)
scene.set_ambient(r, g, b)
scene.set_sky_zenith(r, g, b)
scene.set_sky_horizon(r, g, b)
scene.set_sky_ground(r, g, b)
scene.set_sky_tint(r, g, b)
scene.set_sky_intensity(intensity)

-- Material overrides (runtime only)
entity.set_base_color(id, r, g, b)   -- override base albedo color
entity.set_emission(id, r, g, b)
entity.set_roughness(id, value)
entity.set_metallic(id, value)

-- Spawn new entity: entity.spawn(id, mesh, material, x, y, z, sx, sy, sz)
entity.spawn("bullet_1", "procedural:sphere", "assets/materials/default.yaml", 0, 1, 0, 0.1, 0.1, 0.1)

-- Spawn with physics and script: entity.spawn_ex(config)
entity.spawn_ex({{
    id = "crate_1",
    mesh = "procedural:cube",
    material = "assets/materials/wood.yaml",
    position = {{0, 5, 0}},
    scale = {{1, 1, 1}},
    rigid_body = "dynamic",                -- "dynamic", "fixed", or "kinematic"
    -- rigid_body = {{ type = "dynamic", mass = 25, ccd = true }},
    collider = {{
        shape = "cuboid",                   -- "sphere", "cuboid", "capsule"
        half_extents = {{0.5, 0.5, 0.5}},  -- for cuboid
        -- radius = 0.5,                    -- for sphere/capsule
        restitution = 0.3,
        friction = 0.5,
        is_trigger = false,
        -- mass = 25, ccd = true,           -- also accepted here
    }},
    script = "logic/crate.lua",            -- optional script attachment
}})

-- Swap texture at runtime: entity.set_texture(id, slot, path)
entity.set_texture("ground", "albedo", "assets/textures/grass.png")
entity.set_texture("wall", "normal", "assets/textures/brick_normal.png")

-- Create runtime mesh from Lua: mesh.create(name, vertices, indices, uvs)
mesh.create("my_terrain", {{
    {{-5, 0, -5}}, {{5, 0, -5}}, {{5, 0, 5}}, {{-5, 0, 5}}
}}, {{
    0, 2, 1, 0, 3, 2
}}, {{
    {{0, 0}}, {{1, 0}}, {{1, 1}}, {{0, 1}}
}})
-- Then use: entity.spawn("ground", "runtime:my_terrain", "assets/materials/grass.yaml", 0,0,0, 1,1,1)

-- Destroy entity (CAUTION: deferred to end-of-frame — see Important Notes below)
entity.destroy(id)
entity.destroy_by_prefix("bullet_")  -- bulk destroy all entities with matching prefix

-- Visibility
entity.set_visible(id, true)  -- or false to hide

-- Health & Damage (requires health component on entity)
local current, max = entity.get_health(id)
entity.set_health(id, current, max)
local new_hp = entity.damage(id, amount)   -- returns new current (clamped to 0)
local new_hp = entity.heal(id, amount)     -- returns new current (clamped to max)
local alive = entity.is_alive(id)          -- false if dead or health <= 0

-- Projectile spawning (runtime, physics-driven, auto-damages on hit)
-- entity.spawn_projectile(owner_id, mesh, material, ox, oy, oz, dx, dy, dz, speed, damage, lifetime, gravity)
entity.spawn_projectile(_entity_string_id, "procedural:sphere", "assets/materials/bullet.yaml",
    x, y, z, dx, dy, dz, 20, 10, 5.0, false)
-- owner_id: projectile won't damage its owner
-- gravity: false = flies straight, true = affected by gravity
-- automatically destroyed on hit or when lifetime expires
```

### Input API — `input.*`

Actions are defined in `input/bindings.yaml`.

```lua
input.pressed("action_name")       -- true while held down
input.just_pressed("action_name")  -- true only on the frame pressed
input.any_just_pressed()           -- true if ANY action pressed this frame
local mx, my = input.mouse_delta() -- mouse movement since last frame
local sx, sy = input.mouse_position() -- cursor position in screen pixels
local dx, dy = input.scroll_delta() -- scroll wheel delta this frame
```

### UI API — `ui.*`

Draw HUD elements (called every frame in update):

```lua
ui.text(x, y, "text string", font_size, r, g, b, a)
ui.rect(x, y, width, height, r, g, b, a)   -- filled rectangle
ui.rounded_rect(x, y, width, height, radius, r, g, b, a)
ui.image(x, y, width, height, "assets/textures/icon.png")  -- optional r, g, b, a tint
ui.flash(r, g, b, a, duration_seconds)      -- screen flash effect
local w = ui.screen_width()
local h = ui.screen_height()
local tw = ui.text_width("hello", 24)       -- pixel width of text at font size
```

### Audio API — `audio.*`

```lua
audio.play_sfx("sound_id", "assets/audio/file.ogg", volume [, pitch [, pan]])
audio.play_music("assets/audio/music.ogg", volume, fade_in_secs)
audio.music_position()                 -- seconds into the current track
audio.game_time()                      -- seconds of game time
audio.schedule_sfx("sound_id", "assets/audio/file.ogg", volume, at [, pitch [, pan]])
audio.stop_sound("sound_id", fade_out_secs)
audio.stop_music(fade_out_secs)
```

### Camera API — `camera.*`

```lua
-- Project world coordinates to screen pixels
local sx, sy, visible = camera.world_to_screen(x, y, z)
-- sx, sy = screen pixel coordinates
-- visible = true if the point is in front of the camera and inside the viewport

-- Unproject screen pixel to world ray (for mouse picking)
local ox, oy, oz, dx, dy, dz = camera.screen_to_ray(sx, sy)
-- ox,oy,oz = ray origin (near plane), dx,dy,dz = ray direction (normalized)
-- Use with physics.hitscan(ox,oy,oz, dx,dy,dz, range) for click-to-select
```

Camera mode is set in the scene YAML on the camera component:

```yaml
camera:
  fov: 75
  mode: first_person          # "first_person" (default) or "third_person"
  distance: 5.0               # third_person only: orbit distance behind player
  height_offset: 2.0          # third_person only: camera target height above player
  pitch_limits: [-60, 75]     # [min_degrees, max_degrees] for look up/down
```

Third-person camera automatically orbits behind the player and handles wall
collision (pulls camera closer to avoid clipping through geometry).

### Physics API — `physics.*`

```lua
-- Raycast returns: hit(bool), distance, normal_x, normal_y, normal_z
local hit, dist, nx, ny, nz = physics.raycast(ox, oy, oz, dx, dy, dz, max_dist)

-- Hitscan: raycast that returns entity info + hit point
-- Returns: hit(bool), entity_id(string), distance, hit_x, hit_y, hit_z, normal_x, normal_y, normal_z
local hit, eid, dist, hx, hy, hz, nx, ny, nz = physics.hitscan(ox, oy, oz, dx, dy, dz, range)
-- Use with entity.damage(): if hit then entity.damage(eid, 25) end
```

### Math Utilities

Added to the standard Lua `math` table:

```lua
math.lerp(a, b, t)           -- linear interpolation: a + (b - a) * t
math.clamp(value, min, max)  -- clamp value to [min, max]
```

### Events API — `events.*`

Event types are defined in `events/schema.yaml`.

```lua
events.emit("event.type", {{ key1 = "value1", key2 = "value2" }})
```

### Game State — `game` table

Shared across all scripts. Comes with defaults; add your own keys:

```lua
game.player_health   -- default: 100
game.game_over       -- default: false
game.level_complete  -- default: false
game.score = (game.score or 0) + 10  -- add custom keys
```

### Logging

```lua
log("message")         -- appears in engine output as [Lua] message
print("debug", value)  -- also logs to engine output
```

### Per-Script State — `self` table

Persists across frames and survives hot-reload:

```lua
function init()
    self.health = 100
    self.timer = 0
end
function update(dt)
    self.timer = self.timer + dt
end
```

## Important Notes

### `entity.destroy()` Is Deferred

`entity.destroy(id)` is queued and executes at END of frame. If you call
`entity.spawn(id)` with the same ID in the same frame, the spawn is a no-op
(entity still exists) and the deferred destroy then removes it — leaving no entity.

**Safe pattern:** Never destroy entities you plan to re-use. Instead, hide them
with `entity.set_visible(id, false)` and reposition. Use `entity.exists(id)` to
check if an entity is alive before operating on it.

## Known Limitations

Know what the engine does NOT have so you don't waste time:

- **No `scene.find()` in runtime scripts** — only available in the test API.
  You must know entity IDs upfront from your YAML. Plan your entity IDs.
- **No `scene.load()` in runtime scripts** — cannot switch scenes from Lua.
  For multi-screen games (title/gameplay/gameover), use a single scene with
  visibility toggling: hide/show groups of entities with `entity.set_visible()`.
- **No `events.on()` subscription** — `events.emit()` fires events but there
  is no way to listen for events in runtime scripts. Use the `game` table for
  cross-script communication instead.
- **No tween/animation API** — animate manually in `update(dt)` using `self`
  state, `math.lerp()`, and `entity.set_position/set_rotation/set_scale`.
- **No particle system** — build particle effects by spawning/destroying
  entities with `entity.spawn()` and `entity.destroy()`.
- **No camera shake API** — implement by moving the camera entity's position
  with small random offsets in `update(dt)`.
- **Camera is just an entity** — move/rotate the camera from any script using
  `entity.set_position("main_camera", x, y, z)` and
  `entity.set_rotation("main_camera", pitch, yaw, roll)`.

## Common Patterns

### Grid of Entities (boards, tile maps)
Spawn entities in `init()` of a manager script:
```lua
function init()
    for row = 0, 16 do
        for col = 0, 16 do
            local id = "tile_" .. row .. "_" .. col
            entity.spawn(id, "procedural:cube", "assets/materials/default.yaml",
                col - 8, 0, row - 8, 0.9, 0.1, 0.9)
        end
    end
end
```

### Multi-Screen Game (title, gameplay, gameover)
Define all screens in one scene. Use visibility and a state variable:
```lua
function init()
    self.state = "title"
    show_title()
end

function update(dt)
    if self.state == "title" and input.just_pressed("interact") then
        self.state = "playing"
        hide_title()
        show_gameplay()
    end
end

function show_title()
    entity.set_visible("title_text", true)
    entity.set_visible("game_board", false)
end
```

### Cross-Script Communication
Use the shared `game` table:
```lua
-- In player script:
game.score = game.score + 10
game.player_alive = true

-- In HUD script:
function update(dt)
    ui.text(10, 10, "Score: " .. (game.score or 0), 24, 1, 1, 1, 1)
end
```

### Timer / Delayed Action
```lua
function init()
    self.timer = 3.0  -- 3 second countdown
end
function update(dt)
    self.timer = self.timer - dt
    if self.timer <= 0 then
        -- do something once
        self.timer = 999  -- prevent re-trigger
    end
end
```

### Smooth Animation
```lua
function init()
    self.t = 0
end
function update(dt)
    self.t = self.t + dt
    local y = 1 + math.sin(self.t * 2) * 0.5  -- bob up and down
    entity.set_position(_entity_string_id, 0, y, 0)
end
```

### Hitscan Shooting (click to damage)
```lua
function update(dt)
    if input.just_pressed("attack") then
        -- Get player position and forward direction for the ray
        local px, py, pz = entity.get_position(_entity_string_id)
        local hit, eid, dist, hx, hy, hz = physics.hitscan(
            px, py + 1.5, pz, 0, 0, -1, 100)
        if hit and eid ~= "" then
            entity.damage(eid, 25)
        end
    end
end
```

### Damageable Enemy with Death Callback
In the scene YAML:
```yaml
  - id: enemy_01
    components:
      transform: {{ position: [5, 0, 0] }}
      mesh_renderer: {{ mesh: procedural:cube, material: assets/materials/enemy.yaml }}
      health: {{ max: 50 }}
      collision_damage: {{ damage: 10, destroy_on_hit: false }}
      collider: {{ shape: cuboid, half_extents: [0.5, 0.5, 0.5] }}
      rigid_body: {{ body_type: fixed }}
      script: {{ source: logic/enemy.lua }}
```
In `logic/enemy.lua`:
```lua
function on_damage(amount, source_id)
    ui.flash(1, 0, 0, 0.3, 0.1)  -- red flash
    log("Took " .. amount .. " damage from " .. source_id)
end

function on_death()
    log(_entity_string_id .. " died!")
    entity.destroy(_entity_string_id)
end
```

### Projectile Shooting
```lua
function update(dt)
    if input.just_pressed("attack") then
        local px, py, pz = entity.get_position(_entity_string_id)
        entity.spawn_projectile(
            _entity_string_id,          -- owner (won't damage self)
            "procedural:sphere",        -- mesh
            "assets/materials/bullet.yaml",  -- material
            px, py + 1.5, pz,          -- spawn position
            0, 0, -1,                   -- direction
            30,                         -- speed
            10,                         -- damage
            5.0,                        -- lifetime (seconds)
            false                       -- gravity (false = flies straight)
        )
    end
end
```

## Test API (for tests/ scripts)

Tests run headless (no GPU). Each `test_*()` function gets a fresh runner.
Physics, scripts, events, collision damage, health and entity destruction run;
spawning entities or projectiles needs the full engine and is dropped.

```lua
scene.load("scenes/main.yaml")                -- load a scene
scene.find("entity_id")                       -- returns table or nil
  :get("transform")                           -- returns {{position={{x,y,z}}}}
wait_for_event("lifecycle.scene_loaded", 10)  -- wait with timeout
wait_seconds(1.0)                             -- advance game time
wait_frames(5)                                -- advance N frames
wait_until(function() return cond end, 10)    -- wait for condition
get_position("entity_id")                     -- returns x, y, z; errors if missing
get_game_value("key")                         -- read game table
event_occurred("event.type", {{key="val"}})    -- check event log
input.inject("action", "press", nil)          -- simulate input
input.inject("action", "release", nil)
input.inject("action", "axis", {{0, 1}})       -- axis: {{x, y}}
log.info("test message")
assert(condition, "error message")
```

## Dev Log

This project includes a `dev.log` file for recording engine feedback — what worked,
what didn't, pain points, and missing features. This feedback is invaluable for
improving the nAIVE engine.

- **Maintain `dev.log`** throughout development — update it as you encounter issues
  or discover things that work well
- Run `naive submit-log` to submit your feedback as a GitHub issue
- Requires `NAIVE_GITHUB_TOKEN` env var (GitHub PAT with `public_repo` scope)
- The log is tracked in git (`!dev.log` overrides `*.log` in `.gitignore`)
"#
        ),
    )?;

    // .gitignore
    write_file(
        &root.join(".gitignore"),
        r#"dist/
*.log
!dev.log
.DS_Store
*.swp
*.swo
*~
"#,
    )?;

    // scenes/main.yaml — minimal scene
    write_file(
        &root.join("scenes/main.yaml"),
        &format!(
            r#"name: {yaml_scene_name}
settings:
  ambient_light: [0.3, 0.3, 0.35]
  gravity: [0, -9.81, 0]

entities:
  - id: main_camera
    components:
      transform:
        position: [0, 3, 8]
        rotation: [-15, 0, 0]
      camera:
        fov: 75
        near: 0.1
        far: 500
        role: main

  - id: sun
    components:
      transform:
        position: [10, 20, -5]
      point_light:
        color: [1.0, 0.95, 0.9]
        intensity: 15.0
        range: 100.0

  - id: floor
    components:
      transform:
        position: [0, 0, 0]
        scale: [20, 0.1, 20]
      mesh_renderer:
        mesh: procedural:cube
        material: assets/materials/default.yaml
      rigid_body:
        body_type: fixed
      collider:
        shape: cuboid
        half_extents: [10, 0.05, 10]

  - id: welcome_cube
    components:
      transform:
        position: [0, 1, 0]
      mesh_renderer:
        mesh: procedural:cube
        material: assets/materials/default.yaml
      script:
        source: logic/main.lua
"#
        ),
    )?;

    // logic/main.lua — hello world
    write_file(
        &root.join("logic/main.lua"),
        r#"-- Main game logic script
-- Attached to welcome_cube in scenes/main.yaml

function init()
    self.angle = 0
    log("Hello from " .. _entity_string_id .. "!")
end

function update(dt)
    -- Rotate the cube slowly
    self.angle = self.angle + 30 * dt
    entity.set_rotation(_entity_string_id, 0, self.angle, 0)
end
"#,
    )?;

    // assets/materials/default.yaml
    write_file(
        &root.join("assets/materials/default.yaml"),
        r#"shader: shaders/passes/mesh_forward.slang
properties:
  base_color: [0.8, 0.8, 0.8]
  roughness: 0.5
  metallic: 0.0
  emission: [0, 0, 0]
blend_mode: opaque
cull_mode: back
"#,
    )?;

    // pipelines/render.yaml — default deferred pipeline
    write_file(
        &root.join("pipelines/render.yaml"),
        r#"version: 2
settings:
  vsync: true
  hdr: true

resources:
  - name: gbuffer_albedo
    type: texture_2d
    format: rgba8
    size: viewport
  - name: gbuffer_normal
    type: texture_2d
    format: rgba16f
    size: viewport
  - name: gbuffer_depth
    type: texture_2d
    format: depth32f
    size: viewport
  - name: gbuffer_emission
    type: texture_2d
    format: rgba16f
    size: viewport
  - name: splat_color
    type: texture_2d
    format: rgba16f
    size: viewport
  - name: splat_depth
    type: texture_2d
    format: depth32f
    size: viewport
  - name: hdr_buffer
    type: texture_2d
    format: rgba16f
    size: viewport
  - name: bloom_buffer
    type: texture_2d
    format: rgba16f
    size: viewport/2
  - name: ldr_buffer
    type: texture_2d
    format: rgba8
    size: viewport
  - name: shadow_map
    type: texture_2d
    format: depth32f
    # Four shadow cascades, each a 2048 x 2048 quarter.
    size: "[4096, 4096]"

passes:
  - name: shadow_pass
    type: shadow
    shader: builtin:shadow
    inputs:
      scene_meshes: auto
    outputs:
      depth: shadow_map

  - name: geometry_pass
    type: rasterize
    shader: builtin:gbuffer
    inputs:
      scene_meshes: auto
      scene_materials: auto
    outputs:
      color: gbuffer_albedo
      emission: gbuffer_emission
      normal: gbuffer_normal
      depth: gbuffer_depth

  - name: splat_pass
    type: splat
    shader: builtin:gaussian_splat
    inputs:
      scene_splats: auto
    outputs:
      color: splat_color
      depth: splat_depth

  - name: lighting_pass
    type: fullscreen
    shader: builtin:deferred_light
    inputs:
      gbuffer_albedo: gbuffer_albedo
      gbuffer_normal: gbuffer_normal
      gbuffer_depth: gbuffer_depth
      gbuffer_emission: gbuffer_emission
      splat_color: splat_color
      splat_depth: splat_depth
      shadow_map: shadow_map
      scene_lights: auto
    outputs:
      color: hdr_buffer

  - name: bloom_pass
    type: fullscreen
    shader: builtin:bloom
    inputs:
      hdr: hdr_buffer
    outputs:
      color: bloom_buffer

  - name: tonemap_pass
    type: fullscreen
    shader: builtin:tonemap
    inputs:
      hdr: hdr_buffer
      bloom: bloom_buffer
    outputs:
      color: ldr_buffer

  - name: fxaa_pass
    type: fullscreen
    shader: builtin:fxaa
    inputs:
      ldr: ldr_buffer
    outputs:
      color: swapchain
"#,
    )?;

    // input/bindings.yaml
    write_file(
        &root.join("input/bindings.yaml"),
        r#"actions:
  move_forward:
    - W
  move_backward:
    - S
  move_left:
    - A
  move_right:
    - D
  jump:
    - Space
  interact:
    - E
  sprint:
    - ShiftLeft
  attack:
    - Left
"#,
    )?;

    // events/schema.yaml
    write_file(
        &root.join("events/schema.yaml"),
        r#"events:
  player.interacted:
    description: "Player pressed interact"
    fields: []
  item.collected:
    description: "Player collected an item"
    fields:
      - item_id
      - item_type
  game.level_complete:
    description: "The level was completed"
    fields: []
"#,
    )?;

    // docs/PRD.md — Product Requirements Document
    write_file(
        &root.join("docs/PRD.md"),
        &format!(
            r#"# {project_name} — Product Requirements Document

## 1. Overview

**Project:** {project_name}
**Engine:** nAIVE (AI-native game engine)
**Version:** 0.1.0

### Vision
<!-- What is this game? One paragraph that captures the core experience. -->

### Target Audience
<!-- Who is this game for? -->

## 2. Core Gameplay

### Game Loop
<!-- Describe the primary gameplay loop: what does the player do repeatedly? -->

### Win/Loss Conditions
<!-- How does the player win? How do they lose? -->

### Controls
<!-- List the key actions and what they do. These map to input/bindings.yaml. -->

| Action | Default Key | Description |
|--------|------------|-------------|
| move_forward | W | Move forward |
| move_backward | S | Move backward |
| move_left | A | Strafe left |
| move_right | D | Strafe right |
| jump | Space | Jump |
| interact | E | Interact with objects |

## 3. Scenes

### Scene List
<!-- List all planned scenes/levels. -->

| Scene | File | Description |
|-------|------|-------------|
| Main | `scenes/main.yaml` | Default starting scene |

## 4. Entities & Components

### Entity Catalog
<!-- List the key entities in the game. -->

| Entity | Components | Description |
|--------|-----------|-------------|
| main_camera | transform, camera | Player camera |
| sun | transform, point_light | Scene lighting |

## 5. Events

### Event Catalog
<!-- List game events. These map to events/schema.yaml. -->

| Event | Fields | Description |
|-------|--------|-------------|
| lifecycle.scene_loaded | — | Scene finished loading |

## 6. Art & Audio

### Visual Style
<!-- Describe the visual direction. -->

### Audio
<!-- List key sounds and music tracks needed. -->

## 7. Milestones

- [ ] **v0.1.0** — Prototype: basic scene loads and runs
- [ ] **v0.2.0** — Core mechanics implemented
- [ ] **v0.3.0** — Content complete
- [ ] **v1.0.0** — Release
"#
        ),
    )?;

    // docs/GDD.md — Game Design Document
    write_file(
        &root.join("docs/GDD.md"),
        &format!(
            r#"# {project_name} — Game Design Document

## 1. Concept

### Elevator Pitch
<!-- One or two sentences that sell the game. -->

### Genre & References
<!-- What genre? What existing games inspired this? -->

### Unique Selling Point
<!-- What makes this game different? -->

## 2. Mechanics

### Core Mechanics
<!-- Describe each mechanic in detail. For each mechanic:
     - What does it do?
     - How does the player interact with it?
     - What entities/components does it require?
     - What Lua scripts implement it? -->

### Progression
<!-- How does difficulty or complexity increase over time? -->

### Economy / Resources
<!-- If applicable: what resources exist, how are they earned/spent? -->

## 3. World Design

### Setting
<!-- Where and when does the game take place? -->

### Level Design Principles
<!-- What makes a good level in this game? -->

### Level List
<!-- Detailed breakdown of each level/scene. -->

| Level | Scene File | Description | Key Entities |
|-------|-----------|-------------|--------------|
| 1 | `scenes/main.yaml` | Starting area | camera, sun, floor |

## 4. Narrative

### Story Summary
<!-- If applicable: what's the story? -->

### Characters
<!-- Key characters and their roles. -->

## 5. Visual Design

### Art Direction
<!-- Color palette, style (realistic, stylized, pixel), mood. -->

### Materials
<!-- Key materials and their properties. -->

| Material | File | Description |
|----------|------|-------------|
| Default | `assets/materials/default.yaml` | Base PBR material |

## 6. Audio Design

### Music
<!-- Tracks needed, mood, when they play. -->

### Sound Effects
<!-- Key sounds and when they trigger. -->

## 7. UI/UX

### HUD Elements
<!-- What's always on screen? (health, score, minimap, etc.) -->

### Menus
<!-- Main menu, pause menu, settings, etc. -->

## 8. Technical Notes

### Performance Targets
<!-- Target FPS, supported platforms, min specs. -->

### Known Constraints
<!-- Engine limitations or design constraints to be aware of. -->
"#
        ),
    )?;

    // tests/test_basic.lua
    write_file(
        &root.join("tests/test_basic.lua"),
        r#"-- tests/test_basic.lua
-- Basic automated tests for the game project.

function test_scene_loads()
    scene.load("scenes/main.yaml")
    wait_for_event("lifecycle.scene_loaded")

    local camera = scene.find("main_camera")
    assert(camera ~= nil, "Main camera must exist")

    local floor = scene.find("floor")
    assert(floor ~= nil, "Floor entity must exist")

    log.info("Scene loads test passed!")
end

function test_welcome_cube_exists()
    scene.load("scenes/main.yaml")
    wait_for_event("lifecycle.scene_loaded")

    local cube = scene.find("welcome_cube")
    assert(cube ~= nil, "Welcome cube must exist")

    -- Wait a moment for scripts to init
    wait_frames(2)

    log.info("Welcome cube test passed!")
end
"#,
    )?;

    // dev.log — engine feedback template
    write_file(
        &root.join("dev.log"),
        &format!(
            r#"# Dev Log — {project_name}

## Engine Version
nAIVE v{engine_version}

## Game Type
<!-- What kind of game are you building? (e.g., FPS, puzzle, platformer, RTS) -->

## Agent
<!-- Who/what is building this? (e.g., Claude, GPT-4, human, pair) -->

## Date
<!-- When did you start? -->

---

## What Worked Well
<!-- What parts of the engine made development smooth or enjoyable? -->
-

## Pain Points
<!-- What was frustrating, confusing, or broken? -->
-

## Workarounds
<!-- Did you have to hack around any engine limitations? How? -->
-

## Missing Features
<!-- What features would have made this project significantly easier? -->
-

## Performance Notes
<!-- Any FPS issues, slow loads, memory problems? -->
-

## Overall Rating
<!-- Rate the engine 1-5 for this project, with a brief explanation. -->
Rating: /5
Notes:
"#,
            engine_version = env!("CARGO_PKG_VERSION"),
        ),
    )?;

    println!();
    println!("  Project created at ./{}/", name);
    println!();
    println!("  Get started:");
    println!("    cd {}", name);
    println!("    naive run");
    println!();
    println!("  Project structure:");
    println!("    naive.yaml        Project configuration");
    println!("    scenes/main.yaml  Default scene");
    println!("    logic/main.lua    Game logic scripts");
    println!("    assets/           Meshes, materials, textures");
    println!("    pipelines/        Render pipeline definitions");
    println!("    input/            Input bindings");
    println!("    events/           Event schemas");
    println!("    tests/            Automated test scripts");
    println!("    docs/             PRD, game design docs");
    println!("    dev.log           Engine feedback log (submit with `naive submit-log`)");

    Ok(())
}

fn write_file(path: &Path, contents: &str) -> Result<(), String> {
    fs::write(path, contents).map_err(|e| format!("Failed to write {}: {}", path.display(), e))
}

/// The project name is the directory basename, so `naive init C:\games\demo`
/// stores `demo` rather than a path full of YAML-sensitive backslashes.
fn project_name(root: &Path) -> Result<String, String> {
    root.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("Project path '{}' has no directory name", root.display()))
}

/// Encode a string as a YAML scalar so `\U` in a Windows path cannot start a
/// Unicode escape inside a double-quoted value.
fn yaml_scalar(value: &str) -> Result<String, String> {
    let encoded = serde_norway::to_string(&value)
        .map_err(|error| format!("Failed to encode YAML string: {error}"))?;
    Ok(encoded.trim_end_matches(['\r', '\n']).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "naive-init-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn init_writes_a_parseable_name_for_a_windows_style_path_with_backslash_u() {
        let parent = temp_dir("backslash-u");
        // `\U` is a YAML Unicode escape. Windows temp paths such as
        // `C:\Users\...` contain it. On Unix, put `\U` in the directory name
        // itself so the same escape is covered without a Windows filesystem.
        let generated = if cfg!(windows) {
            parent.join(r"foo\Users\game")
        } else {
            parent.join(r"C:\Users\game")
        };
        let generated_path = generated.to_str().unwrap();
        assert!(
            generated_path.contains(r"\U"),
            "test path should contain the YAML escape that broke Windows init: {generated_path}"
        );
        create_project(generated_path).unwrap();

        let config = crate::project_config::load_config(&generated.join("naive.yaml")).unwrap();
        let expected = generated.file_name().unwrap().to_str().unwrap();
        assert_eq!(config.name, expected);

        let scene = fs::read_to_string(generated.join("scenes/main.yaml")).unwrap();
        let parsed: serde_norway::Value = serde_norway::from_str(&scene).unwrap();
        assert_eq!(
            parsed.get("name").and_then(|value| value.as_str()),
            Some(format!("{expected} — Main Scene").as_str())
        );

        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn init_pipeline_includes_a_splat_pass_so_splats_draw_out_of_the_box() {
        let parent = temp_dir("splat-pass");
        let generated = parent.join("game");
        create_project(generated.to_str().unwrap()).unwrap();
        let yaml = fs::read_to_string(generated.join("pipelines/render.yaml")).unwrap();
        let pipeline = crate::pipeline::load_pipeline(&generated.join("pipelines/render.yaml"))
            .expect("init pipeline parses");
        assert!(
            pipeline.passes.iter().any(|pass| pass.pass_type == "splat"),
            "naive init pipeline has no splat pass:\n{yaml}"
        );
        assert!(yaml.contains("builtin:gaussian_splat"));
        assert!(yaml.contains("splat_color"));
        fs::remove_dir_all(parent).unwrap();
    }
}
