//! Input state: held and just-pressed keys and mouse buttons, mouse motion,
//! scroll and cursor position, the action bindings from `input/bindings.yaml`
//! and synthetic input for tests and the `inject_input` command.
//!
//! Keys and mouse buttons are nAIVE's own types, not the window system's: the
//! engine turns window events into [`InputEvent`]s at the edge, so headless
//! runs and a server can use the same state without a window.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::input_trace::{Reader, TraceFrame, TraceLog, TracedRead};

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Declares [`Key`] from one table of variant, name and aliases, so the enum,
/// [`Key::ALL`] and the name lookups cannot drift apart.
macro_rules! keys {
    ($($variant:ident = $name:literal $(| $alias:literal)*;)*) => {
        /// A keyboard key by its position on a US layout, whatever the
        /// keyboard's language (`W` is the key above `S`). Keys order as
        /// declared, so snapshots list them the same way every run.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Key {
            $($variant,)*
        }

        impl Key {
            /// Every key, in declaration order.
            pub const ALL: &'static [Key] = &[$(Key::$variant,)*];

            /// The key called `name` in bindings files, Lua and the
            /// `inject_input` command.
            pub fn from_name(name: &str) -> Option<Key> {
                match name {
                    $($name $(| $alias)* => Some(Key::$variant),)*
                    _ => None,
                }
            }

            /// The key's name in bindings files.
            pub fn name(self) -> &'static str {
                match self {
                    $(Key::$variant => $name,)*
                }
            }
        }
    };
}

keys! {
    A = "A"; B = "B"; C = "C"; D = "D"; E = "E"; F = "F"; G = "G";
    H = "H"; I = "I"; J = "J"; K = "K"; L = "L"; M = "M"; N = "N";
    O = "O"; P = "P"; Q = "Q"; R = "R"; S = "S"; T = "T"; U = "U";
    V = "V"; W = "W"; X = "X"; Y = "Y"; Z = "Z";
    Digit0 = "Digit0" | "0";
    Digit1 = "Digit1" | "1";
    Digit2 = "Digit2" | "2";
    Digit3 = "Digit3" | "3";
    Digit4 = "Digit4" | "4";
    Digit5 = "Digit5" | "5";
    Digit6 = "Digit6" | "6";
    Digit7 = "Digit7" | "7";
    Digit8 = "Digit8" | "8";
    Digit9 = "Digit9" | "9";
    Space = "Space";
    ShiftLeft = "ShiftLeft";
    ShiftRight = "ShiftRight";
    ControlLeft = "ControlLeft";
    ControlRight = "ControlRight";
    Escape = "Escape";
    Enter = "Enter";
    Tab = "Tab";
    ArrowUp = "ArrowUp";
    ArrowDown = "ArrowDown";
    ArrowLeft = "ArrowLeft";
    ArrowRight = "ArrowRight";
}

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
    /// The mouse button called `name` in bindings, Lua and the
    /// `inject_input` command: "Left", "Right" or "Middle".
    pub fn from_name(name: &str) -> Option<MouseButton> {
        match name {
            "Left" => Some(MouseButton::Left),
            "Right" => Some(MouseButton::Right),
            "Middle" => Some(MouseButton::Middle),
            _ => None,
        }
    }

    /// The button's name in bindings, Lua and recordings.
    pub fn name(self) -> &'static str {
        match self {
            MouseButton::Left => "Left",
            MouseButton::Right => "Right",
            MouseButton::Middle => "Middle",
        }
    }
}

/// Everything the simulation can read of input in one frame: what a
/// recording stores and a replay restores ([`InputState::snapshot`],
/// [`InputState::restore`]). Sets are sorted.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputSnapshot {
    pub keys_held: Vec<Key>,
    pub keys_down: Vec<Key>,
    pub keys_up: Vec<Key>,
    pub buttons_held: Vec<MouseButton>,
    pub buttons_down: Vec<MouseButton>,
    pub buttons_up: Vec<MouseButton>,
    pub mouse_delta: Vec2,
    pub scroll_delta: Vec2,
    pub cursor: Vec2,
    pub cursor_captured: bool,
}

fn sorted<T: Ord + Copy>(set: &HashSet<T>) -> Vec<T> {
    let mut items: Vec<T> = set.iter().copied().collect();
    items.sort_unstable();
    items
}

/// One change in input, as the engine reports it from window events.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    /// A key went down (`pressed`) or up. Key repeat while held is ignored.
    Key { key: Key, pressed: bool },
    /// A mouse button went down (`pressed`) or up.
    MouseButton { button: MouseButton, pressed: bool },
    /// The cursor moved to this position in window pixels.
    CursorMoved(Vec2),
    /// The scroll wheel moved by this many lines (y > 0 = up).
    Scroll(Vec2),
    /// Raw mouse motion from the device. Counts only while the cursor is
    /// captured; otherwise motion comes from cursor positions
    /// ([`InputState::compute_cursor_delta`]).
    RawMouseMotion(Vec2),
}

/// Semantic action names mapped from physical inputs via bindings.yaml.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InputBindings {
    #[serde(default)]
    pub actions: HashMap<String, Vec<InputTrigger>>,
    #[serde(default)]
    pub axes: HashMap<String, AxisBinding>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum InputTrigger {
    Key(String),
    Mouse(String),
}

/// The physical input a trigger names.
enum Resolved {
    Key(Key),
    Mouse(MouseButton),
}

impl InputTrigger {
    /// Both variants hold a plain string, so bindings.yaml always loads as
    /// `Key`. Mouse button names therefore count as mouse buttons in either
    /// variant; no key shares their names (the arrow keys are `ArrowLeft`
    /// and so on).
    fn resolve(&self) -> Option<Resolved> {
        let (InputTrigger::Key(name) | InputTrigger::Mouse(name)) = self;
        if let Some(button) = MouseButton::from_name(name) {
            return Some(Resolved::Mouse(button));
        }
        match self {
            InputTrigger::Key(name) => Key::from_name(name).map(Resolved::Key),
            InputTrigger::Mouse(_) => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AxisBinding {
    #[serde(default)]
    pub positive: Vec<String>,
    #[serde(default)]
    pub negative: Vec<String>,
    #[serde(default)]
    pub mouse: Option<String>,
}

impl Default for InputBindings {
    fn default() -> Self {
        let mut actions = HashMap::new();
        actions.insert("move_forward".into(), vec![InputTrigger::Key("W".into())]);
        actions.insert("move_backward".into(), vec![InputTrigger::Key("S".into())]);
        actions.insert("move_left".into(), vec![InputTrigger::Key("A".into())]);
        actions.insert("move_right".into(), vec![InputTrigger::Key("D".into())]);
        actions.insert("jump".into(), vec![InputTrigger::Key("Space".into())]);
        actions.insert("interact".into(), vec![InputTrigger::Key("E".into())]);
        actions.insert("sprint".into(), vec![InputTrigger::Key("ShiftLeft".into())]);
        actions.insert("attack".into(), vec![InputTrigger::Mouse("Left".into())]);

        Self {
            actions,
            axes: HashMap::new(),
        }
    }
}

/// Load input bindings from a YAML file, with defaults as fallback.
pub fn load_bindings(project_root: &Path) -> InputBindings {
    let path = project_root.join("input/bindings.yaml");
    if naive_core::files::exists(&path) {
        match naive_core::files::read_to_string(&path) {
            Ok(contents) => match serde_norway::from_str(&contents) {
                Ok(bindings) => {
                    tracing::info!("Loaded input bindings from {:?}", path);
                    return bindings;
                }
                Err(e) => tracing::warn!("Failed to parse bindings.yaml: {}", e),
            },
            Err(e) => tracing::warn!("Failed to read bindings.yaml: {}", e),
        }
    }
    tracing::info!("Using default input bindings");
    InputBindings::default()
}

/// Central input state, updated each frame.
pub struct InputState {
    bindings: InputBindings,
    // Raw key state
    keys_held: HashSet<Key>,
    keys_just_pressed: HashSet<Key>,
    keys_just_released: HashSet<Key>,
    // Raw mouse state
    mouse_buttons_held: HashSet<MouseButton>,
    mouse_buttons_just_pressed: HashSet<MouseButton>,
    mouse_buttons_just_released: HashSet<MouseButton>,
    // Mouse motion accumulated this frame
    mouse_delta: Vec2,
    // Scroll wheel delta accumulated this frame (x=horizontal, y=vertical)
    scroll_delta: Vec2,
    // Cursor position
    cursor_position: Vec2,
    // Cursor position snapshot for frame-level delta computation
    frame_cursor_snapshot: Option<Vec2>,
    // Whether the cursor is captured (for FPS camera)
    pub cursor_captured: bool,
    // Synthetic input queue (for MCP/testing)
    synthetic_keys_pressed: HashSet<Key>,
    synthetic_keys_released: HashSet<Key>,
    synthetic_mouse_pressed: HashSet<MouseButton>,
    synthetic_mouse_released: HashSet<MouseButton>,
    /// Who read what, frame by frame (`crate::input_trace`). Reads take
    /// `&self`, so it sits in a cell.
    trace: RefCell<TraceLog>,
}

impl InputState {
    pub fn new(bindings: InputBindings) -> Self {
        Self {
            bindings,
            keys_held: HashSet::new(),
            keys_just_pressed: HashSet::new(),
            keys_just_released: HashSet::new(),
            mouse_buttons_held: HashSet::new(),
            mouse_buttons_just_pressed: HashSet::new(),
            mouse_buttons_just_released: HashSet::new(),
            mouse_delta: Vec2::ZERO,
            scroll_delta: Vec2::ZERO,
            cursor_position: Vec2::ZERO,
            frame_cursor_snapshot: None,
            cursor_captured: false,
            synthetic_keys_pressed: HashSet::new(),
            synthetic_keys_released: HashSet::new(),
            synthetic_mouse_pressed: HashSet::new(),
            synthetic_mouse_released: HashSet::new(),
            trace: RefCell::new(TraceLog::default()),
        }
    }

    /// Note, for the input trace, that `reader` asked `query` about
    /// `action` and got `result`; `outcome` says what it did with it.
    pub fn note_read(
        &self,
        reader: Reader,
        action: &str,
        query: &str,
        result: bool,
        outcome: Option<String>,
    ) {
        self.trace.borrow_mut().note(
            reader,
            TracedRead {
                by: String::new(),
                action: action.to_string(),
                query: query.to_string(),
                result,
                outcome,
            },
        );
    }

    /// Open the trace's frame for the input held now: the frame schedule's
    /// `Input` phase calls this. `frame` is a recording's or replay's frame
    /// index, if one runs; `control` whether the player controller may run;
    /// `has_player` whether the scene has a player for it to move.
    pub fn trace_open_frame(&self, frame: Option<u64>, control: bool, has_player: bool) {
        let now = self.snapshot();
        self.trace
            .borrow_mut()
            .open(frame, &now, &self.bindings, control, has_player);
    }

    /// Close the trace's frame at the end of the frame, naming script
    /// readers by `script_label` (their entity's bits to a name).
    pub fn trace_close_frame(&self, script_label: impl Fn(u64) -> String) {
        self.trace.borrow_mut().close(script_label);
    }

    /// A frame passed without the schedule (the engine is paused): reads
    /// made during it are not carried into the next traced frame.
    pub fn trace_skip_frame(&self) {
        self.trace.borrow_mut().skip_frame();
    }

    /// Traced frames `from..=to`, optionally only about `action`.
    pub fn trace_frames(&self, from: u64, to: u64, action: Option<&str>) -> Vec<TraceFrame> {
        self.trace.borrow().frames(from, to, action)
    }

    /// The first and last traced frame kept.
    pub fn trace_span(&self) -> Option<(u64, u64)> {
        self.trace.borrow().span()
    }

    /// Keep only traced frames `from..=to` (for a replay asked about them),
    /// or, with `None`, the last few seconds.
    pub fn set_trace_range(&self, range: Option<(u64, u64)>) {
        self.trace.borrow_mut().set_range(range);
    }

    /// Call at the start of each frame to clear transient state.
    pub fn begin_frame(&mut self) {
        self.keys_just_pressed.clear();
        self.keys_just_released.clear();
        self.mouse_buttons_just_pressed.clear();
        self.mouse_buttons_just_released.clear();
        self.mouse_delta = Vec2::ZERO;
        self.scroll_delta = Vec2::ZERO;

        // Apply synthetic inputs
        for key in self.synthetic_keys_pressed.drain() {
            self.keys_held.insert(key);
            self.keys_just_pressed.insert(key);
        }
        for key in self.synthetic_keys_released.drain() {
            self.keys_held.remove(&key);
            self.keys_just_released.insert(key);
        }
        for btn in self.synthetic_mouse_pressed.drain() {
            self.mouse_buttons_held.insert(btn);
            self.mouse_buttons_just_pressed.insert(btn);
        }
        for btn in self.synthetic_mouse_released.drain() {
            self.mouse_buttons_held.remove(&btn);
            self.mouse_buttons_just_released.insert(btn);
        }
    }

    /// Apply one input event from the window.
    pub fn handle_event(&mut self, event: InputEvent) {
        match event {
            InputEvent::Key { key, pressed: true } => {
                if self.keys_held.insert(key) {
                    self.keys_just_pressed.insert(key);
                }
            }
            InputEvent::Key {
                key,
                pressed: false,
            } => {
                self.keys_held.remove(&key);
                self.keys_just_released.insert(key);
            }
            InputEvent::MouseButton {
                button,
                pressed: true,
            } => {
                if self.mouse_buttons_held.insert(button) {
                    self.mouse_buttons_just_pressed.insert(button);
                }
            }
            InputEvent::MouseButton {
                button,
                pressed: false,
            } => {
                self.mouse_buttons_held.remove(&button);
                self.mouse_buttons_just_released.insert(button);
            }
            InputEvent::CursorMoved(position) => self.cursor_position = position,
            InputEvent::Scroll(lines) => self.scroll_delta += lines,
            // Only while the cursor is captured (locked), since CursorMoved
            // does not fire then. When the cursor is free, motion comes from
            // cursor positions instead (reliable on macOS).
            InputEvent::RawMouseMotion(delta) => {
                if self.cursor_captured {
                    self.mouse_delta += delta;
                }
            }
        }
    }

    /// Whether any trigger bound to `action` is in `keys` or `buttons`.
    fn action_in(&self, action: &str, keys: &HashSet<Key>, buttons: &HashSet<MouseButton>) -> bool {
        self.bindings.actions.get(action).is_some_and(|triggers| {
            triggers.iter().any(|trigger| match trigger.resolve() {
                Some(Resolved::Key(code)) => keys.contains(&code),
                Some(Resolved::Mouse(button)) => buttons.contains(&button),
                None => false,
            })
        })
    }

    /// Check if a semantic action is currently held.
    pub fn pressed(&self, action: &str) -> bool {
        self.action_in(action, &self.keys_held, &self.mouse_buttons_held)
    }

    /// Check if a semantic action was just pressed this frame.
    pub fn just_pressed(&self, action: &str) -> bool {
        self.action_in(
            action,
            &self.keys_just_pressed,
            &self.mouse_buttons_just_pressed,
        )
    }

    /// Check if a semantic action was just released this frame.
    pub fn just_released(&self, action: &str) -> bool {
        self.action_in(
            action,
            &self.keys_just_released,
            &self.mouse_buttons_just_released,
        )
    }

    /// Check if any mapped action was just pressed this frame.
    pub fn any_just_pressed(&self) -> bool {
        for action in self.bindings.actions.keys() {
            if self.just_pressed(action) {
                return true;
            }
        }
        false
    }

    /// Get a 2D movement axis from WASD-style bindings.
    pub fn axis_2d(&self, forward: &str, backward: &str, left: &str, right: &str) -> Vec2 {
        let mut axis = Vec2::ZERO;
        if self.pressed(forward) {
            axis.y += 1.0;
        }
        if self.pressed(backward) {
            axis.y -= 1.0;
        }
        if self.pressed(left) {
            axis.x -= 1.0;
        }
        if self.pressed(right) {
            axis.x += 1.0;
        }
        if axis != Vec2::ZERO {
            axis = axis.normalize();
        }
        axis
    }

    /// Compute mouse delta from cursor position snapshot.
    /// Call once per frame before reading mouse_delta(), when cursor is not captured.
    /// Uses position snapshots so event ordering doesn't matter.
    pub fn compute_cursor_delta(&mut self) {
        if !self.cursor_captured {
            if let Some(prev) = self.frame_cursor_snapshot {
                self.mouse_delta = self.cursor_position - prev;
            } else {
                self.mouse_delta = Vec2::ZERO;
            }
            self.frame_cursor_snapshot = Some(self.cursor_position);
        }
    }

    /// Get raw mouse delta this frame.
    pub fn mouse_delta(&self) -> Vec2 {
        self.mouse_delta
    }

    /// Get scroll wheel delta this frame (y > 0 = scroll up).
    pub fn scroll_delta(&self) -> Vec2 {
        self.scroll_delta
    }

    /// Get cursor position.
    pub fn cursor_position(&self) -> Vec2 {
        self.cursor_position
    }

    /// Check if a raw mouse button is held.
    pub fn mouse_button_held(&self, button: MouseButton) -> bool {
        self.mouse_buttons_held.contains(&button)
    }

    /// Check if a raw key is held.
    pub fn key_held(&self, key: Key) -> bool {
        self.keys_held.contains(&key)
    }

    /// Check if a raw key was just pressed this frame (by key, not action name).
    pub fn just_pressed_key(&self, key: Key) -> bool {
        self.keys_just_pressed.contains(&key)
    }

    /// The first key or button bound to `action`, if the bindings have one.
    pub fn first_trigger(&self, action: &str) -> Option<&InputTrigger> {
        self.bindings.actions.get(action)?.first()
    }

    /// What the simulation can read of input now.
    pub fn snapshot(&self) -> InputSnapshot {
        InputSnapshot {
            keys_held: sorted(&self.keys_held),
            keys_down: sorted(&self.keys_just_pressed),
            keys_up: sorted(&self.keys_just_released),
            buttons_held: sorted(&self.mouse_buttons_held),
            buttons_down: sorted(&self.mouse_buttons_just_pressed),
            buttons_up: sorted(&self.mouse_buttons_just_released),
            mouse_delta: self.mouse_delta,
            scroll_delta: self.scroll_delta,
            cursor: self.cursor_position,
            cursor_captured: self.cursor_captured,
        }
    }

    /// Replace everything the simulation can read of input with `snapshot`,
    /// dropping synthetic input still queued: a replay ignores live input.
    pub fn restore(&mut self, snapshot: &InputSnapshot) {
        self.keys_held = snapshot.keys_held.iter().copied().collect();
        self.keys_just_pressed = snapshot.keys_down.iter().copied().collect();
        self.keys_just_released = snapshot.keys_up.iter().copied().collect();
        self.mouse_buttons_held = snapshot.buttons_held.iter().copied().collect();
        self.mouse_buttons_just_pressed = snapshot.buttons_down.iter().copied().collect();
        self.mouse_buttons_just_released = snapshot.buttons_up.iter().copied().collect();
        self.mouse_delta = snapshot.mouse_delta;
        self.scroll_delta = snapshot.scroll_delta;
        self.cursor_position = snapshot.cursor;
        self.cursor_captured = snapshot.cursor_captured;
        self.synthetic_keys_pressed.clear();
        self.synthetic_keys_released.clear();
        self.synthetic_mouse_pressed.clear();
        self.synthetic_mouse_released.clear();
    }

    /// The bindings actions resolve through.
    pub fn bindings(&self) -> &InputBindings {
        &self.bindings
    }

    /// Inject synthetic key press (for MCP/testing).
    /// Cancels any pending release for the same key so last-write wins.
    pub fn inject_key_press(&mut self, key_name: &str) {
        if let Some(key) = Key::from_name(key_name) {
            self.synthetic_keys_pressed.insert(key);
            self.synthetic_keys_released.remove(&key);
        }
    }

    /// Inject synthetic key release (for MCP/testing).
    /// Cancels any pending press for the same key so last-write wins.
    pub fn inject_key_release(&mut self, key_name: &str) {
        if let Some(key) = Key::from_name(key_name) {
            self.synthetic_keys_released.insert(key);
            self.synthetic_keys_pressed.remove(&key);
        }
    }

    /// Inject synthetic mouse button press.
    pub fn inject_mouse_press(&mut self, button: MouseButton) {
        self.synthetic_mouse_pressed.insert(button);
        self.synthetic_mouse_released.remove(&button);
    }

    /// Inject synthetic mouse button release.
    pub fn inject_mouse_release(&mut self, button: MouseButton) {
        self.synthetic_mouse_released.insert(button);
        self.synthetic_mouse_pressed.remove(&button);
    }

    /// Inject synthetic mouse motion.
    pub fn inject_mouse_motion(&mut self, dx: f32, dy: f32) {
        self.mouse_delta.x += dx;
        self.mouse_delta.y += dy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_bindings() {
        let bindings = InputBindings::default();
        assert!(bindings.actions.contains_key("move_forward"));
        assert!(bindings.actions.contains_key("jump"));
    }

    #[test]
    fn test_key_name_mapping() {
        assert_eq!(Key::from_name("W"), Some(Key::W));
        assert_eq!(Key::from_name("Space"), Some(Key::Space));
        assert_eq!(Key::from_name("ShiftLeft"), Some(Key::ShiftLeft));
        assert_eq!(Key::from_name("Digit1"), Some(Key::Digit1));
        assert_eq!(Key::from_name("1"), Some(Key::Digit1));
        assert_eq!(Key::from_name("Invalid"), None);
        // Names are case-sensitive, as before.
        assert_eq!(Key::from_name("w"), None);
    }

    #[test]
    fn every_key_is_found_by_its_name() {
        for &key in Key::ALL {
            assert_eq!(Key::from_name(key.name()), Some(key), "{key:?}");
        }
    }

    #[test]
    fn key_names_used_before_the_move_still_resolve() {
        // The names bindings files, Lua and inject_input accepted when keys
        // were winit's KeyCode.
        let names = [
            "A",
            "B",
            "C",
            "D",
            "E",
            "F",
            "G",
            "H",
            "I",
            "J",
            "K",
            "L",
            "M",
            "N",
            "O",
            "P",
            "Q",
            "R",
            "S",
            "T",
            "U",
            "V",
            "W",
            "X",
            "Y",
            "Z",
            "Digit0",
            "0",
            "Digit1",
            "1",
            "Digit2",
            "2",
            "Digit3",
            "3",
            "Space",
            "ShiftLeft",
            "ShiftRight",
            "ControlLeft",
            "ControlRight",
            "Escape",
            "Enter",
            "Tab",
            "ArrowUp",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
        ];
        for name in names {
            assert!(Key::from_name(name).is_some(), "{name}");
        }
        for name in ["Left", "Right", "Middle"] {
            assert!(MouseButton::from_name(name).is_some(), "{name}");
            assert_eq!(Key::from_name(name), None, "{name}");
        }
    }

    #[test]
    fn window_events_update_held_and_just_pressed() {
        let mut state = InputState::new(InputBindings::default());
        let w_down = InputEvent::Key {
            key: Key::W,
            pressed: true,
        };
        state.handle_event(w_down);
        assert!(state.pressed("move_forward") && state.just_pressed("move_forward"));

        // Key repeat while held is not a new press.
        state.begin_frame();
        state.handle_event(w_down);
        assert!(state.pressed("move_forward") && !state.just_pressed("move_forward"));

        state.handle_event(InputEvent::Key {
            key: Key::W,
            pressed: false,
        });
        assert!(!state.pressed("move_forward") && state.just_released("move_forward"));

        state.handle_event(InputEvent::MouseButton {
            button: MouseButton::Left,
            pressed: true,
        });
        assert!(state.just_pressed("attack") && state.mouse_button_held(MouseButton::Left));

        state.handle_event(InputEvent::CursorMoved(Vec2::new(10.0, 20.0)));
        state.handle_event(InputEvent::Scroll(Vec2::new(0.0, 1.0)));
        state.handle_event(InputEvent::Scroll(Vec2::new(0.0, 0.5)));
        assert_eq!(state.cursor_position(), Vec2::new(10.0, 20.0));
        assert_eq!(state.scroll_delta(), Vec2::new(0.0, 1.5));
    }

    #[test]
    fn raw_mouse_motion_counts_only_while_captured() {
        let mut state = InputState::new(InputBindings::default());
        state.handle_event(InputEvent::RawMouseMotion(Vec2::new(3.0, 4.0)));
        assert_eq!(state.mouse_delta(), Vec2::ZERO);

        state.cursor_captured = true;
        state.handle_event(InputEvent::RawMouseMotion(Vec2::new(3.0, 4.0)));
        state.handle_event(InputEvent::RawMouseMotion(Vec2::new(1.0, 1.0)));
        assert_eq!(state.mouse_delta(), Vec2::new(4.0, 5.0));
    }

    #[test]
    fn mouse_buttons_in_bindings_yaml_are_mouse_buttons() {
        // A plain string in bindings.yaml always loads as a Key trigger.
        let bindings: InputBindings =
            serde_norway::from_str("actions:\n  attack:\n    - Left\n  aim:\n    - Right\n")
                .unwrap();
        assert!(
            matches!(&bindings.actions["attack"][0], InputTrigger::Key(name) if name == "Left")
        );

        let mut state = InputState::new(bindings);
        state.inject_mouse_press(MouseButton::Left);
        state.begin_frame();
        assert!(state.pressed("attack") && state.just_pressed("attack"));
        assert!(!state.pressed("aim"));

        // The arrow key is not the left mouse button.
        state.inject_mouse_release(MouseButton::Left);
        state.inject_key_press("ArrowLeft");
        state.begin_frame();
        assert!(!state.pressed("attack") && state.just_released("attack"));
    }

    #[test]
    fn test_input_state_pressed() {
        let bindings = InputBindings::default();
        let mut state = InputState::new(bindings);
        assert!(!state.pressed("move_forward"));

        // Simulate W key press
        state.keys_held.insert(Key::W);
        assert!(state.pressed("move_forward"));
    }

    #[test]
    fn test_axis_2d() {
        let bindings = InputBindings::default();
        let mut state = InputState::new(bindings);

        state.keys_held.insert(Key::W);
        state.keys_held.insert(Key::D);

        let axis = state.axis_2d("move_forward", "move_backward", "move_left", "move_right");
        assert!(axis.y > 0.0);
        assert!(axis.x > 0.0);
        assert!((axis.length() - 1.0).abs() < 0.001);
    }
}
