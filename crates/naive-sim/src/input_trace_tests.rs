use std::path::PathBuf;

use super::*;
use crate::input::{InputEvent, InputState};
use crate::test_runner::TestRunner;

fn bindings() -> InputBindings {
    serde_norway::from_str("actions:\n  jump: [Space]\n  fire: [F, Left]\n  menu: [Tab]\n").unwrap()
}

#[test]
fn a_frame_says_what_each_key_did_and_who_read_it() {
    let mut input = InputState::new(bindings());
    input.handle_event(InputEvent::Key {
        key: Key::Space,
        pressed: true,
    });
    input.handle_event(InputEvent::Key {
        key: Key::K,
        pressed: true,
    });
    input.cursor_captured = false;
    // The engine's cursor capture reads before the frame opens.
    input.note_read(
        Reader::Engine("cursor_capture"),
        "jump",
        "just_pressed",
        true,
        None,
    );
    input.trace_open_frame(Some(812), true, true);
    input.note_read(Reader::Script(7), "jump", "just_pressed", true, None);
    input.trace_close_frame(|bits| format!("logic/player.lua (player #{bits})"));

    let frame = &input.trace_frames(812, 812, None)[0];
    assert_eq!(frame.frame, 812);
    assert_eq!(frame.unbound, ["K"]);
    assert_eq!(frame.actions[0].action, "jump");
    assert_eq!(frame.player_controller, "off: cursor not captured");
    assert_eq!(frame.reads[0].by, "engine.cursor_capture");
    assert_eq!(frame.reads[1].by, "script logic/player.lua (player #7)");
    assert_eq!(
        frame.summary,
        [
            "K went down: bound to no action",
            "Space went down: jump",
            "jump read by engine.cursor_capture (just_pressed true), script logic/player.lua (player #7) (just_pressed true)",
            "player controller off: cursor not captured",
        ]
    );
    // Asking about `fire` shows only the unbound key; about `jump`, all of it.
    assert_eq!(
        input.trace_frames(812, 812, Some("fire"))[0].actions.len(),
        0
    );
    assert_eq!(input.trace_frames(812, 812, Some("jump"))[0].reads.len(), 2);
}

#[test]
fn live_frames_are_counted_and_only_the_last_ones_kept() {
    let input = InputState::new(bindings());
    for _ in 0..LIVE_FRAMES + 10 {
        input.trace_open_frame(None, true, false);
        input.trace_close_frame(|bits| bits.to_string());
    }
    assert_eq!(input.trace_span(), Some((10, LIVE_FRAMES as u64 + 9)));
}

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn project() -> Project {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("naive-trace-{}-{id}", std::process::id()));
    for dir in ["scenes", "logic", "input"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(
        root.join("input/bindings.yaml"),
        "actions:\n  jump: [Space]\n  fire: [F]\n  move_forward: [W]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("scenes/main.yaml"),
        "name: Trace\nentities:\n  - id: player\n    components:\n      transform: {position: [0, 3, 0]}\n      character_controller: {move_speed: 4.0, height: 1.8, radius: 0.3}\n  - id: floor\n    components:\n      transform: {position: [0, -0.5, 0]}\n      collider: {shape: box, half_extents: [10, 0.5, 10]}\n  - id: menu\n    components:\n      transform: {}\n      script: {source: logic/menu.lua}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("logic/menu.lua"),
        "function update(dt) if input.just_pressed('jump') then game.menu_saw_jump = true end end\n",
    )
    .unwrap();
    Project(root)
}

fn press(runner: &mut TestRunner, key: &str) -> u64 {
    runner.input_state.borrow_mut().inject_key_press(key);
    runner.step_frame();
    let frame = runner.frame_count - 1;
    runner.input_state.borrow_mut().inject_key_release(key);
    runner.step_frame();
    frame
}

#[test]
fn the_trace_explains_a_jump_that_did_nothing() {
    let project = project();
    let mut runner = TestRunner::new(&project.0);
    runner.load_scene("scenes/main.yaml").unwrap();

    // In the air (it starts 3 m up): the controller ignores the jump.
    let in_air = press(&mut runner, "Space");
    let frame = &runner
        .input_state
        .borrow()
        .trace_frames(in_air, in_air, Some("jump"))[0];
    let controller = frame
        .reads
        .iter()
        .find(|r| r.by == "engine.player_controller")
        .unwrap();
    assert_eq!(
        controller.outcome.as_deref(),
        Some("ignored: not on the ground")
    );
    assert!(frame
        .reads
        .iter()
        .any(|r| r.by == "script logic/menu.lua (menu)" && r.result));

    // On the ground: it jumps.
    runner.step_frames(120);
    let landed = press(&mut runner, "Space");
    let frame = &runner
        .input_state
        .borrow()
        .trace_frames(landed, landed, Some("jump"))[0];
    let controller = frame
        .reads
        .iter()
        .find(|r| r.by == "engine.player_controller")
        .unwrap();
    assert_eq!(controller.outcome.as_deref(), Some("jumped"));

    // Bound, but nothing reads it.
    let fire = press(&mut runner, "F");
    let frame = &runner.input_state.borrow().trace_frames(fire, fire, None)[0];
    assert!(
        frame
            .summary
            .contains(&"fire: nothing read \"fire\" this frame".to_string()),
        "{:?}",
        frame.summary
    );
    // Not bound at all.
    let k = press(&mut runner, "K");
    let frame = &runner.input_state.borrow().trace_frames(k, k, None)[0];
    assert_eq!(frame.summary, ["K went down: bound to no action"]);
}

#[test]
fn a_replay_traces_the_frames_asked_for_by_their_recorded_numbers() {
    let project = project();
    let mut runner = TestRunner::new(&project.0);
    runner.load_scene("scenes/main.yaml").unwrap();
    runner.start_recording().unwrap();
    for _ in 0..30 {
        runner.step_frame();
    }
    press(&mut runner, "Space"); // recorded frame 30
    for _ in 0..30 {
        runner.step_frame();
    }
    let recording = runner.stop_recording().unwrap();

    let mut replay = TestRunner::new(&project.0);
    let report = replay
        .run_replay_traced(recording, None, Some((28, 32)))
        .unwrap();
    let frames: Vec<u64> = report.trace.iter().map(|f| f.frame).collect();
    assert_eq!(frames, [28, 29, 30, 31, 32]);
    assert_eq!(report.trace[2].actions[0].action, "jump");
    assert_eq!(report.trace[3].actions[0].state, "just_released");
}

#[test]
fn frame_numbers_keep_rising_after_a_replay_and_paused_reads_are_dropped() {
    let mut input = InputState::new(bindings());
    for frame in 0..5 {
        input.trace_open_frame(Some(frame), true, false);
        input.trace_close_frame(|bits| bits.to_string());
    }
    // Live again: numbering carries on.
    input.trace_open_frame(None, true, false);
    input.trace_close_frame(|bits| bits.to_string());
    assert_eq!(input.trace_span(), Some((0, 5)));

    // Reads made during a paused frame do not land on the next one.
    input.note_read(
        Reader::Engine("cursor_capture"),
        "jump",
        "just_pressed",
        true,
        None,
    );
    input.trace_skip_frame();
    input.handle_event(InputEvent::Key {
        key: Key::Space,
        pressed: true,
    });
    input.trace_open_frame(None, true, false);
    input.note_read(Reader::Script(3), "jump", "pressed", true, None);
    input.trace_close_frame(|bits| format!("#{bits}"));
    let frame = &input.trace_frames(6, 6, None)[0];
    assert_eq!(frame.reads.len(), 1);
    // A pressed() read counts as reading the action.
    assert_eq!(frame.summary[1], "jump read by script #3 (pressed true)");
}
