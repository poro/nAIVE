//! The world state a recording stores after each frame: a [`StateHash`]
//! every frame and a readable [`StateSnapshot`] now and then.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use mlua::prelude::*;
use serde::{Deserialize, Serialize};

use super::FrameEnd;
use crate::components::{EntityId, Transform};
use crate::events::GameEvent;

/// 64-bit FNV-1a: the same on every run and machine, unlike `std`'s
/// hashers, which promise neither.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.u64(u64::from(v.to_bits()));
    }
    fn str(&mut self, s: &str) {
        self.u64(s.len() as u64);
        self.bytes(s.as_bytes());
    }
    /// 32 bits are plenty to notice a difference.
    fn finish(self) -> u32 {
        (self.0 ^ (self.0 >> 32)) as u32
    }
}

/// What a frame left, in four parts, so a report can say which differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateHash {
    /// Every registered entity's transform, by entity id.
    pub transforms: u32,
    /// Every physics body's pose and velocities.
    pub bodies: u32,
    /// The Lua `game` table and every script's own variables.
    pub lua: u32,
    /// The events logged during the frame.
    pub events: u32,
}

const PART_NAMES: [&str; 4] = ["transforms", "bodies", "lua", "events"];

impl std::fmt::Display for StateHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:08x}.{:08x}.{:08x}.{:08x}",
            self.transforms, self.bodies, self.lua, self.events
        )
    }
}

impl StateHash {
    /// The names of the parts that differ from `recorded`, as a recording
    /// stores it.
    pub fn differing_parts(&self, recorded: &str) -> Vec<String> {
        let now = self.to_string();
        if now == recorded {
            return Vec::new();
        }
        let ours: Vec<&str> = now.split('.').collect();
        let theirs: Vec<&str> = recorded.split('.').collect();
        if theirs.len() != ours.len() {
            return vec![format!("unreadable recorded state hash '{recorded}'")];
        }
        PART_NAMES
            .iter()
            .zip(ours.iter().zip(&theirs))
            .filter(|(_, (a, b))| a != b)
            .map(|(name, _)| name.to_string())
            .collect()
    }
}

/// At most this many Lua values go into a hash or snapshot, so a huge
/// table cannot stall a frame. Beyond it, the rest are not compared.
const LUA_VALUE_BUDGET: usize = 20_000;

/// Hash the world `state` holds, with `events`, the events of the frame.
pub fn hash_state<'e>(
    state: &FrameEnd<'_>,
    events: impl Iterator<Item = &'e GameEvent>,
) -> StateHash {
    let world = state.scene_world;
    let mut ids: Vec<(&String, &hecs::Entity)> = world.entity_registry.iter().collect();
    ids.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut transforms = Fnv::new();
    for (id, &entity) in &ids {
        transforms.str(id);
        if let Ok(t) = world.world.get::<&Transform>(entity) {
            for v in t.position.to_array() {
                transforms.f32(v);
            }
            for v in t.rotation.to_array() {
                transforms.f32(v);
            }
            for v in t.scale.to_array() {
                transforms.f32(v);
            }
        }
    }

    let mut bodies = Fnv::new();
    for (handle, body) in state.physics_world.rigid_body_set.iter() {
        let (index, generation) = handle.into_raw_parts();
        bodies.u64((u64::from(index) << 32) | u64::from(generation));
        let pose = body.position();
        for v in pose.translation.to_array() {
            bodies.f32(v);
        }
        for v in pose.rotation.to_array() {
            bodies.f32(v);
        }
        for v in body.linvel().to_array() {
            bodies.f32(v);
        }
        for v in body.angvel().to_array() {
            bodies.f32(v);
        }
    }

    let mut lua = Fnv::new();
    let mut walk = LuaWalk::new();
    let runtime = state.script_runtime;
    if let Ok(game) = runtime.lua.globals().raw_get::<LuaValue>("game") {
        walk.hash(&mut lua, &game, 0);
    }
    for (id, env) in script_envs(state) {
        lua.str(&id);
        walk.hash(&mut lua, &LuaValue::Table(env), 0);
    }

    let mut event_hash = Fnv::new();
    for event in events {
        event_hash.str(&event.event_type);
        let mut data: Vec<_> = event.data.iter().collect();
        data.sort_unstable_by(|a, b| a.0.cmp(b.0));
        for (key, value) in data {
            event_hash.str(key);
            event_hash.str(&value.to_string());
        }
    }

    StateHash {
        transforms: transforms.finish(),
        bodies: bodies.finish(),
        lua: lua.finish(),
        events: event_hash.finish(),
    }
}

/// Every script's environment, by entity id.
fn script_envs(state: &FrameEnd<'_>) -> Vec<(String, LuaTable)> {
    let world = &state.scene_world.world;
    let runtime = state.script_runtime;
    let mut envs: Vec<(String, LuaTable)> = runtime
        .entity_envs
        .iter()
        .filter_map(|(entity, key)| {
            let env = runtime.lua.registry_value::<LuaTable>(key).ok()?;
            let id = world
                .get::<&EntityId>(*entity)
                .map(|id| id.0.clone())
                .unwrap_or_else(|_| format!("#{}", entity.id()));
            Some((id, env))
        })
        .collect();
    envs.sort_by(|a, b| a.0.cmp(&b.0));
    envs
}

/// A bounded, cycle-safe walk over Lua values.
struct LuaWalk {
    seen: HashSet<usize>,
    budget: usize,
}

impl LuaWalk {
    fn new() -> Self {
        Self {
            seen: HashSet::new(),
            budget: LUA_VALUE_BUDGET,
        }
    }

    /// A table's entries in a canonical order: keys sorted by type, then
    /// value. Functions and userdata count by type only; their identity
    /// is an address.
    fn entries(table: &LuaTable) -> Vec<(String, LuaValue)> {
        let mut entries: Vec<(String, LuaValue)> = table
            .clone()
            .pairs::<LuaValue, LuaValue>()
            .flatten()
            .map(|(key, value)| (key_text(&key), value))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    fn hash(&mut self, h: &mut Fnv, value: &LuaValue, depth: u32) {
        if self.budget == 0 {
            return;
        }
        self.budget -= 1;
        match value {
            LuaValue::Nil => h.u64(0),
            LuaValue::Boolean(b) => h.u64(1 + u64::from(*b)),
            LuaValue::Integer(i) => {
                h.u64(3);
                h.u64(*i as u64);
            }
            LuaValue::Number(n) => {
                h.u64(4);
                h.u64(n.to_bits());
            }
            LuaValue::String(s) => {
                h.u64(5);
                h.bytes(&s.as_bytes());
            }
            LuaValue::Table(table) => {
                h.u64(6);
                if depth > 16 || !self.seen.insert(table.to_pointer() as usize) {
                    return;
                }
                for (key, value) in Self::entries(table) {
                    if matches!(value, LuaValue::Function(_)) {
                        continue;
                    }
                    h.str(&key);
                    self.hash(h, &value, depth + 1);
                }
            }
            LuaValue::Function(_) => h.u64(7),
            _ => h.u64(8),
        }
    }

    /// The value as JSON, bounded, for a snapshot.
    fn json(&mut self, value: &LuaValue, depth: u32) -> serde_json::Value {
        use serde_json::Value;
        if self.budget == 0 {
            return Value::String("…".into());
        }
        self.budget -= 1;
        match value {
            LuaValue::Nil => Value::Null,
            LuaValue::Boolean(b) => Value::Bool(*b),
            LuaValue::Integer(i) => Value::from(*i),
            LuaValue::Number(n) => serde_json::Number::from_f64(*n)
                .map(Value::Number)
                .unwrap_or_else(|| Value::String(n.to_string())),
            LuaValue::String(s) => {
                let text = s.to_string_lossy();
                Value::String(text.chars().take(200).collect())
            }
            LuaValue::Table(table) => {
                if depth > 4 || !self.seen.insert(table.to_pointer() as usize) {
                    return Value::String("table".into());
                }
                let mut map = serde_json::Map::new();
                for (key, value) in Self::entries(table).into_iter().take(200) {
                    if matches!(value, LuaValue::Function(_)) {
                        continue;
                    }
                    let json = self.json(&value, depth + 1);
                    map.insert(key, json);
                }
                Value::Object(map)
            }
            other => Value::String(other.type_name().into()),
        }
    }
}

fn key_text(key: &LuaValue) -> String {
    match key {
        LuaValue::String(s) => s.to_string_lossy(),
        LuaValue::Integer(i) => format!("[{i}]"),
        LuaValue::Number(n) => format!("[{n}]"),
        LuaValue::Boolean(b) => format!("[{b}]"),
        other => format!("[{}]", other.type_name()),
    }
}

/// The world after a frame in a form a divergence report can compare and
/// a person can read.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StateSnapshot {
    /// Entity id to position.
    #[serde(default)]
    pub positions: BTreeMap<String, [f32; 3]>,
    /// The Lua `game` table, bounded.
    #[serde(default)]
    pub game: serde_json::Value,
}

/// At most this many entities go into a snapshot, the first by id.
const SNAPSHOT_ENTITIES: usize = 512;

/// A snapshot of the world `state` holds.
pub fn snapshot_state(state: &FrameEnd<'_>) -> StateSnapshot {
    let world = state.scene_world;
    let mut ids: Vec<(&String, &hecs::Entity)> = world.entity_registry.iter().collect();
    ids.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let positions = ids
        .into_iter()
        .filter_map(|(id, &entity)| {
            let t = world.world.get::<&Transform>(entity).ok()?;
            Some((id.clone(), t.position.to_array()))
        })
        .take(SNAPSHOT_ENTITIES)
        .collect();
    let game = state
        .script_runtime
        .lua
        .globals()
        .raw_get::<LuaValue>("game")
        .map(|game| LuaWalk::new().json(&game, 0))
        .unwrap_or_default();
    StateSnapshot { positions, game }
}

impl StateSnapshot {
    /// What differs from `now`, as lines such as
    /// `seed_3 position [0, 1.2, 0] → [0, 1.1, 0]` or `game.score 450 → 300`,
    /// at most `limit` of them.
    pub fn differences(&self, now: &StateSnapshot, limit: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let fmt = |p: &[f32; 3]| format!("[{}, {}, {}]", p[0], p[1], p[2]);
        for (id, recorded) in &self.positions {
            match now.positions.get(id) {
                None => lines.push(format!("{id} was in the recording, not in the replay")),
                Some(replayed) if replayed != recorded => lines.push(format!(
                    "{id} position {} → {}",
                    fmt(recorded),
                    fmt(replayed)
                )),
                Some(_) => {}
            }
        }
        for id in now.positions.keys() {
            if !self.positions.contains_key(id) {
                lines.push(format!("{id} is in the replay, not in the recording"));
            }
        }
        json_differences("game", &self.game, &now.game, &mut lines);
        lines.truncate(limit);
        lines
    }
}

fn json_differences(
    path: &str,
    recorded: &serde_json::Value,
    now: &serde_json::Value,
    lines: &mut Vec<String>,
) {
    use serde_json::Value;
    match (recorded, now) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                let child = format!("{path}.{key}");
                json_differences(&child, value, b.get(key).unwrap_or(&Value::Null), lines);
            }
            for (key, value) in b {
                if !a.contains_key(key) {
                    json_differences(&format!("{path}.{key}"), &Value::Null, value, lines);
                }
            }
        }
        (a, b) if a != b => lines.push(format!("{path} {a} → {b}")),
        _ => {}
    }
}

/// Folders a project fingerprint skips: build output, captures and the
/// recordings themselves.
#[cfg(not(target_arch = "wasm32"))]
const SKIPPED_DIRS: [&str; 6] = [
    "recordings",
    "captures",
    "target",
    "node_modules",
    "logs",
    "dist",
];

/// Content hashes of a project's `.lua` and `.yaml` files, by project-
/// relative path, so a replay can say which changed since a recording.
/// Empty in the browser, which cannot list folders.
pub fn project_fingerprint(root: &Path) -> BTreeMap<String, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut files = BTreeMap::new();
        fingerprint_dir(root, root, &mut files, 0);
        files
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = root;
        BTreeMap::new()
    }
}

/// At most this many files go into a fingerprint.
#[cfg(not(target_arch = "wasm32"))]
const FINGERPRINT_FILES: usize = 4_000;

/// Files are read through `naive_core::files`; only the listing uses
/// `std::fs`, which `files` has no call for (and the browser can't do).
#[cfg(not(target_arch = "wasm32"))]
fn fingerprint_dir(root: &Path, dir: &Path, files: &mut BTreeMap<String, String>, depth: u32) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if files.len() >= FINGERPRINT_FILES {
            return;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        // Symlinks are skipped: they could lead outside the project.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if depth < 8 && !SKIPPED_DIRS.contains(&name.as_ref()) {
                fingerprint_dir(root, &path, files, depth + 1);
            }
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("lua" | "yaml" | "yml")
            )
        {
            let bytes = naive_core::files::read(&path);
            if let (Ok(bytes), Ok(relative)) = (bytes, path.strip_prefix(root)) {
                let mut h = Fnv::new();
                h.bytes(&bytes);
                let relative = relative
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                files.insert(relative, format!("{:016x}", h.0));
            }
        }
    }
}
