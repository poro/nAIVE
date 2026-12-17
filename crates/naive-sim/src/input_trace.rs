//! The input trace: for each frame, which keys and buttons went down or
//! up, which actions the bindings turned them into, who read which action
//! and what they got, and whether the player controller could run. It
//! answers "I pressed jump and nothing happened": the key isn't bound to
//! `jump`, nothing read `jump` that frame, the player controller was off
//! (cursor not captured, editor), it ran and ignored the jump (not
//! grounded), or a script read it and did nothing.
//!
//! [`crate::input::InputState`] keeps the trace; the frame schedule opens a
//! frame at its `Input` phase and closes it at the end (`sim/frame.rs`).
//! Reads made before a frame opens (the engine's cursor capture runs ahead
//! of the schedule) count toward the frame about to run.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::input::{InputBindings, InputSnapshot, InputTrigger, Key, MouseButton};

/// Who read an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// The engine itself, e.g. `player_controller` or `cursor_capture`.
    Engine(&'static str),
    /// A script, by its entity (`hecs::Entity::to_bits`); the frame names
    /// it by script and entity id when it closes.
    Script(u64),
    /// Lua running for no entity: an event listener or the editor's
    /// `run_lua`.
    Lua,
}

/// One read of an action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TracedRead {
    /// `engine.player_controller`, `script logic/player.lua (player)`, `lua`.
    pub by: String,
    pub action: String,
    /// `pressed`, `just_pressed` or `any_just_pressed`.
    pub query: String,
    /// What the reader got.
    pub result: bool,
    /// What the reader did with it, when the engine knows: `jumped`,
    /// `ignored: not grounded`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

/// A key or mouse button that went down or up.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KeyChange {
    /// Its bindings name: `Space`, `W`, `Left` (mouse).
    pub key: String,
    pub down: bool,
}

/// An action a key or button change produced.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActionChange {
    pub action: String,
    /// The key or button that produced it.
    pub from: String,
    /// `just_pressed` or `just_released`.
    pub state: String,
}

/// One frame of the trace.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TraceFrame {
    /// The frame: a recording's or replay's frame index, otherwise a count
    /// of the frames run since the input state was made.
    pub frame: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<KeyChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionChange>,
    /// Keys and buttons that went down but are bound to no action.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unbound: Vec<String>,
    /// Every read of an action, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<TracedRead>,
    pub cursor_captured: bool,
    /// `ran`, `off: cursor not captured`, `off: not allowed here` (the
    /// editor's free camera has the keys) or `no player` (nothing in the
    /// scene for it to move).
    pub player_controller: String,
    /// The frame in sentences.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<String>,
}

/// Frames kept while live: 10 s at 60 fps.
pub const LIVE_FRAMES: usize = 600;
/// Most frames a range keeps (`InputState::set_trace_range`).
pub const RANGE_FRAMES: usize = 20_000;
/// Reads kept per frame, and before a frame opens.
const READS_PER_FRAME: usize = 512;

/// A frame being traced.
#[derive(Debug)]
struct Open {
    frame: TraceFrame,
    reads: Vec<(Reader, TracedRead)>,
}

/// The trace an input state keeps.
#[derive(Debug, Default)]
pub struct TraceLog {
    frames: VecDeque<TraceFrame>,
    open: Option<Open>,
    /// Reads made before the next frame opens.
    pending: Vec<(Reader, TracedRead)>,
    /// Keep only these frames (inclusive), up to [`RANGE_FRAMES`]; else the
    /// last [`LIVE_FRAMES`].
    range: Option<(u64, u64)>,
    /// The next frame number when no recording or replay numbers frames.
    next_live_frame: u64,
}

fn key_names(keys: &[Key], buttons: &[MouseButton]) -> Vec<String> {
    keys.iter()
        .map(|k| k.name().to_string())
        .chain(buttons.iter().map(|b| b.name().to_string()))
        .collect()
}

/// The name a trigger resolves to, if it names a key or button.
fn trigger_name(trigger: &InputTrigger) -> Option<String> {
    let (InputTrigger::Key(name) | InputTrigger::Mouse(name)) = trigger;
    if let Some(button) = MouseButton::from_name(name) {
        return Some(button.name().to_string());
    }
    Key::from_name(name).map(|key| key.name().to_string())
}

impl TraceLog {
    /// Note a read: into the open frame, or the next one if none is open.
    pub fn note(&mut self, reader: Reader, read: TracedRead) {
        let reads = match &mut self.open {
            Some(open) => &mut open.reads,
            None => &mut self.pending,
        };
        if reads.len() < READS_PER_FRAME {
            reads.push((reader, read));
        }
    }

    /// Open a frame for the input `now` holds. `frame` numbers it (a
    /// recording's or replay's index); `None` counts live frames. `control`
    /// is whether the player controller may run, `has_player` whether the
    /// scene has a player for it to move.
    pub fn open(
        &mut self,
        frame: Option<u64>,
        now: &InputSnapshot,
        bindings: &InputBindings,
        control: bool,
        has_player: bool,
    ) {
        // Live frames carry on from the last numbered one, so frame numbers
        // keep rising after a recording or replay ends.
        let frame = frame.unwrap_or(self.next_live_frame);
        self.next_live_frame = frame + 1;
        let down = key_names(&now.keys_down, &now.buttons_down);
        let up = key_names(&now.keys_up, &now.buttons_up);
        let changes = down
            .iter()
            .map(|key| KeyChange {
                key: key.clone(),
                down: true,
            })
            .chain(up.iter().map(|key| KeyChange {
                key: key.clone(),
                down: false,
            }))
            .collect();
        let mut actions = Vec::new();
        let mut bound = std::collections::HashSet::new();
        let mut names: Vec<&String> = bindings.actions.keys().collect();
        names.sort();
        for action in names {
            for trigger in &bindings.actions[action] {
                let Some(name) = trigger_name(trigger) else {
                    continue;
                };
                bound.insert(name.clone());
                for (keys, state) in [(&down, "just_pressed"), (&up, "just_released")] {
                    if keys.contains(&name) {
                        actions.push(ActionChange {
                            action: action.clone(),
                            from: name.clone(),
                            state: state.into(),
                        });
                    }
                }
            }
        }
        let unbound = down
            .into_iter()
            .filter(|key| !bound.contains(key))
            .collect();
        let player_controller = match (has_player, control, now.cursor_captured) {
            (false, _, _) => "no player",
            (true, true, true) => "ran",
            (true, true, false) => "off: cursor not captured",
            (true, false, _) => "off: not allowed here",
        };
        self.open = Some(Open {
            frame: TraceFrame {
                frame,
                changes,
                actions,
                unbound,
                cursor_captured: now.cursor_captured,
                player_controller: player_controller.into(),
                ..TraceFrame::default()
            },
            reads: std::mem::take(&mut self.pending),
        });
    }

    /// A frame ended without running the schedule (the engine is paused):
    /// reads made during it belong to no frame that will be traced.
    pub fn skip_frame(&mut self) {
        self.pending.clear();
    }

    /// Close the open frame, naming script readers with `script_label`.
    pub fn close(&mut self, script_label: impl Fn(u64) -> String) {
        let Some(Open { mut frame, reads }) = self.open.take() else {
            return;
        };
        frame.reads = reads
            .into_iter()
            .map(|(reader, mut read)| {
                read.by = match reader {
                    Reader::Engine(name) => format!("engine.{name}"),
                    Reader::Script(entity) => format!("script {}", script_label(entity)),
                    Reader::Lua => "lua".into(),
                };
                read
            })
            .collect();
        frame.summary = summarize(&frame);
        if let Some((from, to)) = self.range {
            if frame.frame < from || frame.frame > to || self.frames.len() >= RANGE_FRAMES {
                return;
            }
        } else if self.frames.len() >= LIVE_FRAMES {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    /// Keep only frames `from..=to`, for a replay that asks about them.
    pub fn set_range(&mut self, range: Option<(u64, u64)>) {
        self.range = range;
        if let Some((from, to)) = range {
            self.frames.retain(|f| f.frame >= from && f.frame <= to);
        }
    }

    /// The kept frames `from..=to`; with `action`, only frames where that
    /// action was produced or read, and only its reads.
    pub fn frames(&self, from: u64, to: u64, action: Option<&str>) -> Vec<TraceFrame> {
        self.frames
            .iter()
            .filter(|f| f.frame >= from && f.frame <= to)
            .filter_map(|f| about(f, action))
            .collect()
    }

    /// The first and last frame kept.
    pub fn span(&self) -> Option<(u64, u64)> {
        Some((self.frames.front()?.frame, self.frames.back()?.frame))
    }
}

/// `frame`, or with `action`, only what it says about that action (and
/// keys bound to nothing), or `None` when that is nothing: the action did
/// not change, no read of it came back true and no unbound key went down.
pub fn about(frame: &TraceFrame, action: Option<&str>) -> Option<TraceFrame> {
    let Some(action) = action else {
        return Some(frame.clone());
    };
    let mut f = frame.clone();
    f.actions.retain(|a| a.action == action);
    f.reads
        .retain(|r| r.action == action || r.query == "any_just_pressed");
    f.summary
        .retain(|line| line.contains(action) || line.contains("bound to no action"));
    // A frame where the action only got asked about and was not pressed
    // says nothing new.
    (!f.actions.is_empty() || f.reads.iter().any(|r| r.result) || !f.unbound.is_empty())
        .then_some(f)
}

/// The frame in sentences: what each key produced, who read each action
/// that fired, and why the player controller did not run.
fn summarize(frame: &TraceFrame) -> Vec<String> {
    let mut lines = Vec::new();
    for change in frame.changes.iter().filter(|c| c.down) {
        let produced: Vec<&str> = frame
            .actions
            .iter()
            .filter(|a| a.from == change.key && a.state == "just_pressed")
            .map(|a| a.action.as_str())
            .collect();
        if produced.is_empty() {
            lines.push(format!("{} went down: bound to no action", change.key));
        } else {
            lines.push(format!("{} went down: {}", change.key, produced.join(", ")));
        }
    }
    for fired in frame.actions.iter().filter(|a| a.state == "just_pressed") {
        let readers: Vec<String> = frame
            .reads
            .iter()
            .filter(|r| r.action == fired.action)
            .map(|r| match &r.outcome {
                Some(outcome) => format!("{} ({} {}, {outcome})", r.by, r.query, r.result),
                None => format!("{} ({} {})", r.by, r.query, r.result),
            })
            .collect();
        if readers.is_empty() {
            lines.push(format!(
                "{}: nothing read \"{}\" this frame",
                fired.action, fired.action
            ));
        } else {
            lines.push(format!("{} read by {}", fired.action, readers.join(", ")));
        }
    }
    if frame.player_controller.starts_with("off") && !frame.actions.is_empty() {
        lines.push(format!("player controller {}", frame.player_controller));
    }
    lines
}

#[cfg(all(test, feature = "scripting"))]
#[path = "input_trace_tests.rs"]
mod tests;
