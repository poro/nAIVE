//! Input recording and deterministic replay.
//!
//! A recording holds, for every frame of a run, the frame's time step and
//! everything the simulation could read of input, captured at the frame's
//! `Input` phase after every source (window, socket, test) has had its say.
//! Replaying it from the same start state through the same build gives the
//! same frames: `docs/determinism.md` says what that covers and what it
//! does not. Both hosts drive the same [`InputTape`] from the shared frame
//! schedule (`crate::sim::frame`), so a run recorded in one can be replayed
//! in the other.
//!
//! The file is JSON Lines: a [`Header`], then one [`FrameRecord`] per frame.

mod hash;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::input::{InputSnapshot, InputState, Key, MouseButton};

pub use hash::{hash_state, project_fingerprint, snapshot_state, StateHash, StateSnapshot};

/// The `format` every recording's header names.
pub const FORMAT: &str = "naive-recording";
/// The format version this engine writes and reads.
pub const FORMAT_VERSION: u32 = 1;
/// How often a recording also stores a readable [`StateSnapshot`], in frames.
/// Divergence reports compare them to say what differs.
pub const SNAPSHOT_EVERY: u64 = 120;

/// The machine a recording was made on: float results are only promised
/// to repeat on the same one.
pub fn current_target() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

/// Line 1 of a recording.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Header {
    pub format: String,
    pub version: u32,
    /// The nAIVE version that recorded it.
    pub engine: String,
    /// CPU architecture and OS that recorded it ([`current_target`]).
    pub target: String,
    /// `headless` or `window`.
    pub host: String,
    /// The project-relative scene the run started from, fresh.
    pub scene: String,
    /// The `math.random` seed of the run.
    pub seed: u32,
    /// The viewport size at the first frame.
    pub viewport: [u32; 2],
    /// Whether the player controller could run at the first frame (it
    /// cannot in the editor, where the free camera has the mouse).
    pub player_control: bool,
    /// Content hashes of the project's scripts, scenes and bindings when
    /// recording started ([`project_fingerprint`]), so a replay can say
    /// which changed since.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

impl Header {
    /// A header for a run of `scene` recorded by this build.
    pub fn new(
        host: &str,
        scene: &str,
        seed: u32,
        viewport: [u32; 2],
        player_control: bool,
        project_root: &Path,
    ) -> Self {
        Self {
            format: FORMAT.into(),
            version: FORMAT_VERSION,
            engine: env!("CARGO_PKG_VERSION").into(),
            target: current_target(),
            host: host.into(),
            scene: scene.into(),
            seed,
            viewport,
            player_control,
            files: project_fingerprint(project_root),
        }
    }
}

/// One frame of a recording. Empty fields are left out of the file.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FrameRecord {
    /// The frame's index, from 0 at the run's first frame.
    pub f: u64,
    /// The frame's time step in seconds.
    pub dt: f32,
    /// Keys and mouse buttons that went down this frame, by their bindings
    /// names (`Space`, `W`, `Left` for the left mouse button).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub down: Vec<String>,
    /// Keys and mouse buttons that went up this frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub up: Vec<String>,
    /// Everything held, only when that is not the previous frame's held
    /// set with `down` added and `up` taken away (a key released and
    /// pressed again within one frame).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Vec<String>>,
    /// Mouse motion this frame, when there was any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse: Option<[f32; 2]>,
    /// Scroll this frame, when there was any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll: Option<[f32; 2]>,
    /// The cursor position, when it moved since the previous frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<[f32; 2]>,
    /// Whether the cursor is captured, when that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured: Option<bool>,
    /// Whether the player controller may run, when that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<bool>,
    /// The viewport size, when it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<[u32; 2]>,
    /// Editor commands applied just before this frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<RecordedCommand>,
    /// The world after the frame ([`StateHash`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<String>,
    /// Every [`SNAPSHOT_EVERY`] frames, the world after the frame in a form
    /// a divergence report can compare.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<StateSnapshot>,
}

/// An editor command that changed the world between frames.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum RecordedCommand {
    /// `run_lua`: the code runs in the game's Lua VM again.
    RunLua { code: String },
    /// `emit_event`: the event is emitted again.
    EmitEvent {
        event_type: String,
        #[serde(default)]
        data: serde_json::Map<String, serde_json::Value>,
    },
    /// A change a replay cannot make (`spawn_entity`, `modify_entity`,
    /// `destroy_entity`, `undo`): the replay stops before this frame.
    Unreplayable { command: String },
}

/// A whole recording in memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub header: Header,
    pub frames: Vec<FrameRecord>,
}

impl Recording {
    /// The recording as JSON Lines.
    pub fn to_jsonl(&self) -> String {
        let mut out = serde_json::to_string(&self.header).expect("headers serialize");
        out.push('\n');
        for frame in &self.frames {
            out.push_str(&serde_json::to_string(frame).expect("frames serialize"));
            out.push('\n');
        }
        out
    }

    /// Parse a recording, checking its format and version.
    pub fn from_jsonl(text: &str) -> Result<Self, String> {
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty());
        let (_, first) = lines.next().ok_or("the recording is empty")?;
        let header: Header =
            serde_json::from_str(first).map_err(|e| format!("line 1 (header): {e}"))?;
        if header.format != FORMAT {
            return Err(format!(
                "not a nAIVE recording (format '{}', expected '{FORMAT}')",
                header.format
            ));
        }
        if header.version != FORMAT_VERSION {
            return Err(format!(
                "recording format version {} is not supported (this engine reads {FORMAT_VERSION})",
                header.version
            ));
        }
        let mut frames = Vec::new();
        for (index, line) in lines {
            let frame: FrameRecord =
                serde_json::from_str(line).map_err(|e| format!("line {}: {e}", index + 1))?;
            if frame.f != frames.len() as u64 {
                return Err(format!(
                    "line {}: frame {} where frame {} was expected",
                    index + 1,
                    frame.f,
                    frames.len()
                ));
            }
            if !(frame.dt.is_finite() && frame.dt >= 0.0) {
                return Err(format!("line {}: invalid dt {}", index + 1, frame.dt));
            }
            frames.push(frame);
        }
        Ok(Self { header, frames })
    }

    /// Read a recording from a file.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = naive_core::files::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Self::from_jsonl(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Write the recording to a file, creating its folder.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::write(path, self.to_jsonl())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

/// What a replay found.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ReplayReport {
    /// Frames in the recording.
    pub recorded_frames: u64,
    /// Frames the replay ran.
    pub frames_run: u64,
    /// The first frame whose world differed from the recording's, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diverged_at: Option<u64>,
    /// What differed at the first divergence: `transforms`, `bodies`,
    /// `lua` and/or `events`, then the differences the nearest snapshot
    /// shows, such as `seed_3 position [0, 1.2, 0] → [0, 1.1, 0]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<String>,
    /// Whether the recording was made by this engine version on this kind
    /// of machine. When it was not, a divergence may be the machine's
    /// floats rather than the game.
    pub same_engine: bool,
    /// Project files changed since the recording was made: added, removed
    /// or edited scripts, scenes and bindings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_files: Vec<String>,
    /// Why the replay stopped before the end, if it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    /// Script errors and other failures during the replay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
    /// The input trace of the frames asked for (`naive replay --trace`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<crate::input_trace::TraceFrame>,
    /// The state hash after the last replayed frame: two replays that end
    /// with the same one ended in the same world.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_state: Option<String>,
}

impl ReplayReport {
    /// One line for people and logs.
    pub fn summary(&self) -> String {
        let mut line = format!(
            "replayed {} of {} frames",
            self.frames_run, self.recorded_frames
        );
        match self.diverged_at {
            Some(frame) => {
                line.push_str(&format!("; diverged at frame {frame}"));
                if let Some(first) = self.differences.first() {
                    line.push_str(&format!(" ({first})"));
                }
            }
            None => line.push_str("; every frame matched the recording"),
        }
        if !self.changed_files.is_empty() {
            line.push_str(&format!(
                "; changed since recording: {}",
                self.changed_files.join(", ")
            ));
        }
        if !self.same_engine {
            line.push_str("; recorded by another engine version or machine");
        }
        if let Some(stopped) = &self.stopped {
            line.push_str(&format!("; stopped: {stopped}"));
        }
        if !self.errors.is_empty() {
            line.push_str(&format!(
                "; {} error(s), first: {}",
                self.errors.len(),
                self.errors[0]
            ));
        }
        line
    }
}

/// The name a recording uses for a key or mouse button.
fn key_names(keys: &[Key], buttons: &[MouseButton]) -> Vec<String> {
    keys.iter()
        .map(|key| key.name().to_string())
        .chain(buttons.iter().map(|button| button.name().to_string()))
        .collect()
}

/// Keys and buttons back from their names; unknown names are an error.
fn parse_names(names: &[String]) -> Result<(Vec<Key>, Vec<MouseButton>), String> {
    let mut keys = Vec::new();
    let mut buttons = Vec::new();
    for name in names {
        if let Some(button) = MouseButton::from_name(name) {
            buttons.push(button);
        } else if let Some(key) = Key::from_name(name) {
            keys.push(key);
        } else {
            return Err(format!("unknown key or button '{name}'"));
        }
    }
    keys.sort_unstable();
    keys.dedup();
    buttons.sort_unstable();
    buttons.dedup();
    Ok((keys, buttons))
}

/// `previous` with `down` added and `up` taken away, sorted.
fn implied<T: Ord + Copy>(previous: &[T], down: &[T], up: &[T]) -> Vec<T> {
    let mut held: Vec<T> = previous
        .iter()
        .chain(down)
        .copied()
        .filter(|item| !up.contains(item))
        .collect();
    held.sort_unstable();
    held.dedup();
    held
}

fn vec2(v: Vec2) -> Option<[f32; 2]> {
    (v != Vec2::ZERO).then_some([v.x, v.y])
}

/// The input part of a frame record for `now`, given the previous frame's.
fn encode_input(record: &mut FrameRecord, now: &InputSnapshot, previous: &InputSnapshot) {
    record.down = key_names(&now.keys_down, &now.buttons_down);
    record.up = key_names(&now.keys_up, &now.buttons_up);
    let keys = implied(&previous.keys_held, &now.keys_down, &now.keys_up);
    let buttons = implied(&previous.buttons_held, &now.buttons_down, &now.buttons_up);
    if keys != now.keys_held || buttons != now.buttons_held {
        record.held = Some(key_names(&now.keys_held, &now.buttons_held));
    }
    record.mouse = vec2(now.mouse_delta);
    record.scroll = vec2(now.scroll_delta);
    if now.cursor != previous.cursor {
        record.cursor = Some([now.cursor.x, now.cursor.y]);
    }
    if now.cursor_captured != previous.cursor_captured {
        record.captured = Some(now.cursor_captured);
    }
}

/// The input of `record`, given the previous frame's.
fn decode_input(record: &FrameRecord, previous: &InputSnapshot) -> Result<InputSnapshot, String> {
    let (keys_down, buttons_down) = parse_names(&record.down)?;
    let (keys_up, buttons_up) = parse_names(&record.up)?;
    let (keys_held, buttons_held) = match &record.held {
        Some(held) => parse_names(held)?,
        None => (
            implied(&previous.keys_held, &keys_down, &keys_up),
            implied(&previous.buttons_held, &buttons_down, &buttons_up),
        ),
    };
    let pair = |v: Option<[f32; 2]>| v.map(Vec2::from).unwrap_or(Vec2::ZERO);
    Ok(InputSnapshot {
        keys_held,
        keys_down,
        keys_up,
        buttons_held,
        buttons_down,
        buttons_up,
        mouse_delta: pair(record.mouse),
        scroll_delta: pair(record.scroll),
        cursor: record.cursor.map(Vec2::from).unwrap_or(previous.cursor),
        cursor_captured: record.captured.unwrap_or(previous.cursor_captured),
    })
}

/// The first frame whose input does not decode, and why.
fn first_unreadable_frame(frames: &[FrameRecord]) -> Option<(u64, String)> {
    let mut previous = InputSnapshot::default();
    for frame in frames {
        match decode_input(frame, &previous) {
            Ok(snapshot) => previous = snapshot,
            Err(error) => return Some((frame.f, format!("frame {}: {error}", frame.f))),
        }
    }
    None
}

/// What a host needs at the start of a frame the tape drives.
pub struct FrameStart {
    /// The time step to run the frame with.
    pub dt: f32,
    /// Editor commands to apply before the frame, in order.
    pub commands: Vec<RecordedCommand>,
}

/// The state a frame leaves, for the tape to record or check.
pub struct FrameEnd<'a> {
    pub scene_world: &'a crate::world::SceneWorld,
    pub physics_world: &'a crate::physics::PhysicsWorld,
    pub script_runtime: &'a crate::scripting::ScriptRuntime,
    pub event_bus: &'a crate::events::EventBus,
}

/// Records a run.
struct Recorder {
    recording: Recording,
    previous: InputSnapshot,
    control: bool,
    viewport: [u32; 2],
    /// Commands applied since the last frame, for the next frame record.
    commands: Vec<RecordedCommand>,
    /// Events logged before the frame running now; set as the first frame
    /// begins, so nothing logged before the run counts.
    events_seen: Option<u64>,
}

/// Replays a recording.
struct Player {
    recording: Recording,
    next: usize,
    previous: InputSnapshot,
    control: bool,
    viewport: [u32; 2],
    /// The frame running now, between `begin_frame` and `end_frame`.
    current: Option<usize>,
    /// Stop after this frame.
    stop_after: Option<u64>,
    report: ReplayReport,
    /// As [`Recorder::events_seen`].
    events_seen: Option<u64>,
    /// The first frame whose input cannot be read, and why: the replay ends
    /// before it rather than run it on live input.
    unreadable: Option<(u64, String)>,
    /// Whether the divergence report already names what differs.
    detailed: bool,
}

impl Player {
    /// Whether the replay ends before its next frame: `Some(None)` at the
    /// end or past `stop_after`, `Some(Some(why))` before a frame that
    /// follows a command a replay cannot repeat.
    fn end_before_next(&self) -> Option<Option<String>> {
        let Some(next) = self.recording.frames.get(self.next) else {
            return Some(None);
        };
        if self.stop_after.is_some_and(|last| next.f > last) {
            return Some(None);
        }
        if let Some((frame, why)) = &self.unreadable {
            if next.f == *frame {
                return Some(Some(why.clone()));
            }
        }
        next.commands.iter().find_map(|command| match command {
            RecordedCommand::Unreplayable { command } => Some(Some(format!(
                "frame {} follows a {command} command, which a replay cannot repeat",
                next.f
            ))),
            _ => None,
        })
    }
}

enum Mode {
    Off,
    Recording(Box<Recorder>),
    Replaying(Box<Player>),
}

/// Records or replays the input of every frame. Each host keeps one and
/// hands it to the shared frame schedule, which calls it at the start of a
/// frame ([`InputTape::begin_frame`]), at its `Input` phase
/// ([`InputTape::input`]) and at its end ([`InputTape::end_frame`]).
pub struct InputTape {
    mode: Mode,
    /// The report of the last replay, kept after it finishes.
    last_report: Option<ReplayReport>,
}

/// The tape both hosts share with their frame schedule.
pub type SharedTape = Rc<RefCell<InputTape>>;

impl Default for InputTape {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            last_report: None,
        }
    }
}

impl InputTape {
    /// Start recording. The host has just started `header.scene` fresh with
    /// `header.seed`, at `header.viewport`; frame 0 is the next frame.
    pub fn start_recording(&mut self, header: Header) {
        let viewport = header.viewport;
        let control = header.player_control;
        self.mode = Mode::Recording(Box::new(Recorder {
            recording: Recording {
                header,
                frames: Vec::new(),
            },
            previous: InputSnapshot::default(),
            control,
            viewport,
            commands: Vec::new(),
            events_seen: None,
        }));
    }

    /// Stop recording and return what was recorded, or `None` when not
    /// recording.
    pub fn stop_recording(&mut self) -> Option<Recording> {
        match std::mem::replace(&mut self.mode, Mode::Off) {
            Mode::Recording(recorder) => Some(recorder.recording),
            other => {
                self.mode = other;
                None
            }
        }
    }

    /// Start replaying `recording`. The host has just started its scene
    /// fresh with its seed; the replay's frame 0 is the next frame. With
    /// `stop_after`, the replay ends after that frame.
    pub fn start_replay(&mut self, recording: Recording, stop_after: Option<u64>, root: &Path) {
        let now = project_fingerprint(root);
        let recorded = &recording.header.files;
        let mut changed: Vec<String> = recorded
            .iter()
            .filter(|(path, hash)| now.get(*path) != Some(*hash))
            .map(|(path, _)| path.clone())
            .chain(
                now.keys()
                    .filter(|path| !recorded.contains_key(*path))
                    .cloned(),
            )
            .collect();
        changed.sort();
        changed.dedup();
        let report = ReplayReport {
            recorded_frames: recording.frames.len() as u64,
            same_engine: recording.header.engine == env!("CARGO_PKG_VERSION")
                && recording.header.target == current_target(),
            changed_files: changed,
            ..ReplayReport::default()
        };
        self.last_report = None;
        let unreadable = first_unreadable_frame(&recording.frames);
        self.mode = Mode::Replaying(Box::new(Player {
            viewport: recording.header.viewport,
            control: recording.header.player_control,
            recording,
            next: 0,
            previous: InputSnapshot::default(),
            current: None,
            stop_after,
            report,
            events_seen: None,
            unreadable,
            detailed: false,
        }));
        // A recording with nothing to replay ends at once, before the host
        // runs a frame on live input.
        if let Mode::Replaying(player) = &self.mode {
            if let Some(reason) = player.end_before_next() {
                self.stop_replay(reason);
            }
        }
    }

    /// The index of the frame running now, while recording or replaying.
    pub fn current_frame(&self) -> Option<u64> {
        match &self.mode {
            Mode::Off => None,
            Mode::Recording(recorder) => recorder.recording.frames.last().map(|f| f.f),
            Mode::Replaying(player) => player.current.map(|index| index as u64),
        }
    }

    /// Whether the tape is recording or replaying.
    pub fn is_active(&self) -> bool {
        !matches!(self.mode, Mode::Off)
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.mode, Mode::Recording(_))
    }

    pub fn is_replaying(&self) -> bool {
        matches!(self.mode, Mode::Replaying(_))
    }

    /// Frames recorded or replayed so far in the current run.
    pub fn frame(&self) -> u64 {
        match &self.mode {
            Mode::Off => 0,
            Mode::Recording(recorder) => recorder.recording.frames.len() as u64,
            Mode::Replaying(player) => player.next as u64,
        }
    }

    /// The report of the replay running now, or of the last one.
    pub fn report(&self) -> Option<&ReplayReport> {
        match &self.mode {
            Mode::Replaying(player) => Some(&player.report),
            _ => self.last_report.as_ref(),
        }
    }

    /// End a replay early, keeping its report.
    pub fn stop_replay(&mut self, reason: Option<String>) -> Option<ReplayReport> {
        match std::mem::replace(&mut self.mode, Mode::Off) {
            Mode::Replaying(mut player) => {
                if player.report.stopped.is_none() {
                    player.report.stopped = reason;
                }
                self.last_report = Some(player.report.clone());
                Some(player.report)
            }
            other => {
                self.mode = other;
                None
            }
        }
    }

    /// Note an editor command applied before the next frame. Recorded in
    /// that frame's record; ignored when not recording.
    pub fn note_command(&mut self, command: RecordedCommand) {
        if let Mode::Recording(recorder) = &mut self.mode {
            recorder.commands.push(command);
        }
    }

    /// The start of a running frame the host would run with `host_dt`.
    /// Recording keeps the host's time step; a replay supplies the recorded
    /// one and the editor commands to apply first. A replay that has run
    /// out of frames, or reached a command it cannot replay, ends here and
    /// the host's own time step is used. `events_logged` is the host's
    /// [`crate::events::EventBus::logged_count`] now.
    pub fn begin_frame(&mut self, host_dt: f32, events_logged: u64) -> FrameStart {
        let Mode::Replaying(player) = &mut self.mode else {
            if let Mode::Recording(recorder) = &mut self.mode {
                recorder.events_seen.get_or_insert(events_logged);
                recorder.recording.frames.push(FrameRecord {
                    f: recorder.recording.frames.len() as u64,
                    dt: host_dt,
                    commands: std::mem::take(&mut recorder.commands),
                    ..FrameRecord::default()
                });
            }
            return FrameStart {
                dt: host_dt,
                commands: Vec::new(),
            };
        };
        if let Some(reason) = player.end_before_next() {
            self.stop_replay(reason);
            return FrameStart {
                dt: host_dt,
                commands: Vec::new(),
            };
        }
        player.events_seen.get_or_insert(events_logged);
        let record = &player.recording.frames[player.next];
        player.current = Some(player.next);
        player.next += 1;
        FrameStart {
            dt: record.dt,
            commands: record.commands.clone(),
        }
    }

    /// The frame's `Input` phase, after the host's own input step: record
    /// what the simulation can read of input, or replace it with the
    /// recording's. `control` is whether the host lets the player
    /// controller run, and `viewport` the host's viewport size. Returns
    /// whether the player controller may run this frame; a replay also
    /// writes the recorded viewport size into `viewport`.
    pub fn input(
        &mut self,
        input: &mut InputState,
        control: bool,
        viewport: &mut [u32; 2],
    ) -> bool {
        match &mut self.mode {
            Mode::Off => control,
            Mode::Recording(recorder) => {
                let now = input.snapshot();
                let Some(record) = recorder.recording.frames.last_mut() else {
                    return control;
                };
                encode_input(record, &now, &recorder.previous);
                if control != recorder.control {
                    record.control = Some(control);
                }
                if *viewport != recorder.viewport {
                    record.viewport = Some(*viewport);
                }
                recorder.previous = now;
                recorder.control = control;
                recorder.viewport = *viewport;
                control
            }
            Mode::Replaying(player) => {
                let Some(index) = player.current else {
                    return control;
                };
                let record = &player.recording.frames[index];
                match decode_input(record, &player.previous) {
                    Ok(snapshot) => {
                        input.restore(&snapshot);
                        player.previous = snapshot;
                    }
                    Err(error) => {
                        player.report.stopped = Some(format!("frame {index}: {error}"));
                    }
                }
                if let Some(control) = record.control {
                    player.control = control;
                }
                if let Some(size) = record.viewport {
                    player.viewport = size;
                }
                *viewport = player.viewport;
                player.control
            }
        }
    }

    /// The end of a running frame: record the world it left, or check it
    /// against the recording.
    pub fn end_frame(&mut self, state: Option<FrameEnd<'_>>) {
        match &mut self.mode {
            Mode::Off => {}
            Mode::Recording(recorder) => {
                let Some(record) = recorder.recording.frames.last_mut() else {
                    return;
                };
                if let Some(state) = state {
                    let seen = recorder.events_seen.unwrap_or_default();
                    let events = state.event_bus.logged_since(seen);
                    record.h = Some(hash_state(&state, events).to_string());
                    recorder.events_seen = Some(state.event_bus.logged_count());
                    if record.f % SNAPSHOT_EVERY == 0 {
                        record.snapshot = Some(snapshot_state(&state));
                    }
                }
            }
            Mode::Replaying(player) => {
                let Some(index) = player.current.take() else {
                    return;
                };
                player.report.frames_run += 1;
                let Some(state) = state else {
                    return;
                };
                let seen = player.events_seen.unwrap_or_default();
                let events = state.event_bus.logged_since(seen);
                let hash = hash_state(&state, events);
                player.events_seen = Some(state.event_bus.logged_count());
                player.report.final_state = Some(hash.to_string());
                let record = &player.recording.frames[index];
                if player.report.diverged_at.is_none() {
                    if let Some(recorded) = record.h.as_deref() {
                        let parts = hash.differing_parts(recorded);
                        if !parts.is_empty() {
                            player.report.diverged_at = Some(record.f);
                            player.report.differences = parts;
                        }
                    }
                }
                // Name what differs, from the first snapshot at or after the
                // divergence.
                if player.report.diverged_at.is_some() && !player.detailed {
                    if let Some(recorded) = &record.snapshot {
                        let now = snapshot_state(&state);
                        let named = recorded.differences(&now, 12);
                        let frame = record.f;
                        player
                            .report
                            .differences
                            .extend(named.into_iter().map(|d| format!("frame {frame}: {d}")));
                        player.detailed = true;
                    }
                }
                // End as soon as the last frame is done, so the host runs no
                // live frame in between.
                if let Some(stopped) = player.report.stopped.take() {
                    self.stop_replay(Some(stopped));
                } else if let Some(reason) = player.end_before_next() {
                    self.stop_replay(reason);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
