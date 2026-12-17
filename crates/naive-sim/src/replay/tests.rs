use std::path::PathBuf;

use super::*;
use crate::input::InputEvent;
use crate::test_runner::TestRunner;

/// A throwaway project: a ball that falls onto the ground and jumps on
/// Space, and a script whose state depends on `math.random`, `pairs()` over
/// table and string keys, and event payloads.
struct Project(PathBuf);

const SCENE: &str = r#"name: Replay
entities:
  - id: ground
    components:
      transform: { position: [0, -0.5, 0] }
      rigid_body: { body_type: static }
      collider: { shape: box, half_extents: [10, 0.5, 10] }
  - id: ball
    components:
      transform: { position: [0, 3, 0] }
      rigid_body: { body_type: dynamic }
      collider: { shape: sphere, radius: 0.5, restitution: 0.4 }
  - id: brain
    components:
      transform: {}
      script: { source: logic/brain.lua }
"#;

const BRAIN: &str = r#"
function init()
    game.jumps = 0
    game.trail = ""
    game.rolls = {}
    self.objects = {}
    for i = 1, 8 do self.objects[{ n = i }] = true end
    events.on("hop", function(e)
        local keys = {}
        for k in pairs(e.data) do keys[#keys + 1] = k end
        game.trail = game.trail .. table.concat(keys, "")
    end)
end

function update(dt)
    if input.just_pressed("jump") then
        game.jumps = game.jumps + 1
        physics.apply_impulse("ball", (math.random() - 0.5) * 2, 4, 0)
        local order = ""
        for o in pairs(self.objects) do order = order .. o.n end
        game.rolls[#game.rolls + 1] = order .. ":" .. math.random(1000)
        events.emit("hop", { a = 1, b = 2, c = 3, d = 4, e = 5, f = 6 })
    end
    local mx = input.mouse_delta()
    game.look = (game.look or 0) + mx * dt
end
"#;

impl Project {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("naive-replay-{}-{id}", std::process::id()));
        std::fs::create_dir_all(root.join("logic")).unwrap();
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        let project = Self(root);
        project.write("scenes/main.yaml", SCENE);
        project.write("logic/brain.lua", BRAIN);
        project
    }

    fn write(&self, path: &str, source: &str) {
        std::fs::write(self.0.join(path), source).unwrap();
    }

    fn runner(&self) -> TestRunner {
        let mut runner = TestRunner::new(&self.0);
        runner
            .load_scene("scenes/main.yaml")
            .expect("the scene loads");
        runner
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Press Space every 40 frames for a frame or two, move the mouse and the
/// cursor, and vary the time step as a window would.
fn play(runner: &mut TestRunner, frames: u64) {
    for frame in 0..frames {
        {
            let mut input = runner.input_state.borrow_mut();
            match frame % 40 {
                3 => input.inject_key_press("Space"),
                5 => input.inject_key_release("Space"),
                _ => {}
            }
            input.handle_event(InputEvent::CursorMoved(Vec2::new(frame as f32, 10.0)));
        }
        runner.delta_time = 1.0 / 60.0 + 0.003 * ((frame as f32) * 0.7).sin();
        runner.step_frame();
        runner
            .input_state
            .borrow_mut()
            .inject_mouse_motion((frame % 5) as f32 - 2.0, 1.0);
    }
}

fn record(project: &Project, frames: u64) -> Recording {
    let mut runner = project.runner();
    runner.start_recording().unwrap();
    play(&mut runner, frames);
    let recording = runner.stop_recording().unwrap();
    assert!(runner.take_errors().is_empty());
    recording
}

#[test]
fn a_recorded_run_replays_to_the_same_state_every_frame() {
    let project = Project::new();
    let recording = record(&project, 300);
    assert_eq!(recording.frames.len(), 300);
    assert!(recording.frames.iter().all(|f| f.h.is_some()));
    assert!(recording.frames[0].snapshot.is_some());
    assert!(
        recording.frames.iter().any(|f| f.down == ["Space"]),
        "the jumps were recorded"
    );

    let mut first = TestRunner::new(&project.0);
    let report = first.run_replay(recording.clone(), None).unwrap();
    assert_eq!(report.frames_run, 300, "{}", report.summary());
    assert_eq!(report.diverged_at, None, "{}", report.summary());
    assert!(report.same_engine);
    assert!(
        report.changed_files.is_empty(),
        "{:?}",
        report.changed_files
    );
    let jumps: i64 = first
        .script_runtime
        .lua
        .globals()
        .get::<mlua::Table>("game")
        .unwrap()
        .get("jumps")
        .unwrap();
    assert_eq!(jumps, 8);

    // Through the file format, in a runner that has run something else.
    let text = recording.to_jsonl();
    let parsed = Recording::from_jsonl(&text).unwrap();
    assert_eq!(parsed, recording);
    let mut second = project.runner();
    play(&mut second, 17);
    let again = second.run_replay(parsed, None).unwrap();
    assert_eq!(again.diverged_at, None, "{}", again.summary());
    assert_eq!(again.final_state, report.final_state);
}

#[test]
fn live_input_cannot_leak_into_a_replay() {
    let project = Project::new();
    let recording = record(&project, 120);
    let mut runner = TestRunner::new(&project.0);
    runner.start_replay(recording, None).unwrap();
    while runner.tape.borrow().is_replaying() {
        // A stray key press and mouse motion every frame.
        runner.input_state.borrow_mut().inject_key_press("Space");
        runner
            .input_state
            .borrow_mut()
            .inject_mouse_motion(50.0, 50.0);
        runner.step_frame();
        runner.input_state.borrow_mut().inject_key_release("Space");
    }
    let report = runner.tape.borrow().report().cloned().unwrap();
    assert_eq!(report.diverged_at, None, "{}", report.summary());
}

#[test]
fn a_replay_stops_at_the_frame_asked_for() {
    let project = Project::new();
    let recording = record(&project, 100);
    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(recording, Some(41)).unwrap();
    assert_eq!(report.frames_run, 42);
    assert_eq!(runner.frame_count, 42);
}

#[test]
fn a_changed_script_shows_where_and_what_diverged() {
    let project = Project::new();
    let recording = record(&project, 200);
    // The "fix": jumps now count double.
    project.write(
        "logic/brain.lua",
        &BRAIN.replace("game.jumps = game.jumps + 1", "game.jumps = game.jumps + 2"),
    );
    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(recording, None).unwrap();
    assert_eq!(
        report.frames_run, 200,
        "a divergence does not stop the replay"
    );
    assert_eq!(report.changed_files, ["logic/brain.lua"]);
    // The first jump is in frame 3.
    assert_eq!(report.diverged_at, Some(3), "{}", report.summary());
    assert_eq!(report.differences[0], "lua", "{:?}", report.differences);
    assert!(
        report
            .differences
            .iter()
            .any(|d| d.starts_with("frame 120: game.jumps 3 → 6")),
        "{:?}",
        report.differences
    );
}

#[test]
fn editor_commands_replay_and_unreplayable_ones_stop_the_replay() {
    let project = Project::new();
    let mut runner = project.runner();
    runner.start_recording().unwrap();
    play(&mut runner, 30);
    // As the engine does: apply the command, then note it for the tape.
    let code = "game.bonus = math.random(100); physics.apply_impulse('ball', 0, 3, 0)";
    runner.script_runtime.run_editor_code(code).unwrap();
    runner
        .tape
        .borrow_mut()
        .note_command(RecordedCommand::RunLua { code: code.into() });
    play(&mut runner, 30);
    runner
        .tape
        .borrow_mut()
        .note_command(RecordedCommand::Unreplayable {
            command: "spawn_entity".into(),
        });
    play(&mut runner, 10);
    let recording = runner.stop_recording().unwrap();
    assert_eq!(recording.frames[30].commands.len(), 1);

    let mut replay = TestRunner::new(&project.0);
    let report = replay.run_replay(recording, None).unwrap();
    assert_eq!(report.diverged_at, None, "{}", report.summary());
    assert_eq!(report.frames_run, 60);
    assert!(
        report.stopped.as_deref().unwrap().contains("spawn_entity"),
        "{}",
        report.summary()
    );
}

#[test]
fn held_keys_survive_a_release_and_press_inside_one_frame() {
    let previous = InputSnapshot {
        keys_held: vec![Key::W],
        ..InputSnapshot::default()
    };
    // Released and pressed again between two frames: still held.
    let again = InputSnapshot {
        keys_held: vec![Key::W],
        keys_down: vec![Key::W],
        keys_up: vec![Key::W],
        ..InputSnapshot::default()
    };
    // Pressed and released between two frames: a tap, not held.
    let tap = InputSnapshot {
        keys_held: vec![Key::W],
        keys_down: vec![Key::Space],
        keys_up: vec![Key::Space],
        buttons_held: vec![MouseButton::Left],
        buttons_down: vec![MouseButton::Left],
        mouse_delta: Vec2::new(1.5, -2.0),
        cursor: Vec2::new(3.0, 4.0),
        cursor_captured: true,
        ..InputSnapshot::default()
    };
    for now in [again, tap] {
        let mut record = FrameRecord::default();
        encode_input(&mut record, &now, &previous);
        let json = serde_json::to_string(&record).unwrap();
        let back: FrameRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(decode_input(&back, &previous).unwrap(), now, "{json}");
    }
}

#[test]
fn quiet_frames_are_small_and_unknown_keys_are_refused() {
    let quiet = FrameRecord {
        f: 7,
        dt: 1.0 / 60.0,
        ..FrameRecord::default()
    };
    assert_eq!(
        serde_json::to_string(&quiet).unwrap(),
        r#"{"f":7,"dt":0.016666668}"#
    );
    let bad = FrameRecord {
        down: vec!["Hyper".into()],
        ..FrameRecord::default()
    };
    assert!(decode_input(&bad, &InputSnapshot::default()).is_err());
}

#[test]
fn recordings_from_another_format_version_or_with_gaps_are_refused() {
    let project = Project::new();
    let recording = record(&project, 3);
    let text = recording.to_jsonl();
    assert!(Recording::from_jsonl("").is_err());
    let future = text.replacen("\"version\":1", "\"version\":99", 1);
    assert!(Recording::from_jsonl(&future)
        .unwrap_err()
        .contains("version 99"));
    let mut lines: Vec<&str> = text.lines().collect();
    lines.remove(2);
    assert!(Recording::from_jsonl(&lines.join("\n"))
        .unwrap_err()
        .contains("frame 2 where frame 1 was expected"));
}

#[test]
fn the_lua_helpers_record_and_replay_a_test_run() {
    let project = Project::new();
    project.write(
        "test_replay.lua",
        r#"
function test_record_then_replay()
    scene.load("scenes/main.yaml")
    record()
    for i = 1, 3 do
        input.inject("jump", "press")
        wait_frames(2)
        input.inject("jump", "release")
        wait_frames(30)
    end
    assert(stop_recording("recordings/three.nrec") == 96)
    local jumps = get_game_value("jumps")
    local report = replay("recordings/three.nrec")
    assert(report.frames_run == 96, "frames_run " .. tostring(report.frames_run))
    assert(report.diverged_at == nil, "diverged at " .. tostring(report.diverged_at))
    assert(get_game_value("jumps") == jumps, "the replay jumps as often")
    local partial = replay(nil, { to = 9 })
    assert(partial.frames_run == 10)
    local frames = input_trace(0, 3, "jump")
    assert(#frames == 2, "pressed in frame 0, released in frame 2: " .. #frames)
    assert(frames[1].frame == 0 and frames[2].frame == 2)
    assert(frames[1].actions[1].action == "jump")
end
"#,
    );
    let results = crate::test_runner::run_test_file(&project.0, &project.0.join("test_replay.lua"));
    assert_eq!(results.len(), 1);
    assert!(results[0].passed, "{:?}", results[0].error);
    assert!(project.0.join("recordings/three.nrec").is_file());
}

/// Lua's own sources of run-to-run differences are pinned (the patches in
/// `third_party/lua-src`): `pairs()` order over string and table keys,
/// `math.random`, and `table.sort` on equal elements.
#[test]
fn two_vms_agree_on_pairs_order_random_numbers_and_sorting() {
    let probe = r#"
        local t = {}
        for _, k in ipairs({"apple","pear","plum","fig","kiwi","lime","date","yuzu"}) do t[k] = true end
        local s = {}
        for k in pairs(t) do s[#s + 1] = k end
        local objects, names = {}, {}
        for i = 1, 12 do objects[{ n = i }] = true end
        for o in pairs(objects) do names[#names + 1] = o.n end
        local big = {}
        for i = 1, 300 do big[i] = { key = i % 7, n = i } end
        table.sort(big, function(a, b) return a.key < b.key end)
        local sorted = {}
        for i = 1, 300, 37 do sorted[#sorted + 1] = big[i].n end
        math.randomseed()
        return table.concat(s, ",") .. "|" .. table.concat(names, ",") .. "|"
            .. math.random(1000000) .. "|" .. table.concat(sorted, ",")
    "#;
    let run = |seed: u32| {
        let runtime = crate::scripting::ScriptRuntime::new();
        runtime.seed_random(seed).unwrap();
        runtime.restart_object_numbering();
        runtime.lua.load(probe).eval::<String>().unwrap()
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7), run(8), "the seed reaches math.random");
}

/// The test VM's `swarm` table and other closures hold the runner's shared
/// handles, so a restart must refill them rather than replace them.
#[test]
fn restarting_keeps_the_handles_test_closures_hold() {
    let project = Project::new();
    let mut runner = project.runner();
    play(&mut runner, 20);
    let scene_world = runner.scene_world.clone();
    let swarm_bus = runner.swarm_bus.clone();
    let input = runner.input_state.clone();
    runner.restart("scenes/main.yaml", 5, [640, 480]).unwrap();
    assert!(Rc::ptr_eq(&scene_world, &runner.scene_world));
    assert!(Rc::ptr_eq(&swarm_bus, &runner.swarm_bus));
    assert!(Rc::ptr_eq(&input, &runner.input_state));
    assert_eq!(runner.frame_count, 0);
    assert_eq!(runner.script_runtime.random_seed(), 5);
    assert_eq!(runner.viewport.borrow().width, 640);
    assert!(scene_world.borrow().entity_registry.contains_key("ball"));
}

/// Events a host logs before the first frame (the headless runner's
/// `lifecycle.scene_loaded` marker, which the engine doesn't log) are not
/// part of frame 0, so a run recorded in one host replays in the other.
#[test]
fn events_logged_before_the_first_frame_do_not_count() {
    let project = Project::new();
    let recording = record(&project, 60);
    let mut runner = TestRunner::new(&project.0);
    runner.start_replay(recording, None).unwrap();
    runner
        .event_bus
        .borrow_mut()
        .record("host.only_marker", std::collections::HashMap::new());
    while runner.tape.borrow().is_replaying() {
        runner.step_frame();
    }
    let report = runner.tape.borrow().report().cloned().unwrap();
    assert_eq!(report.frames_run, 60);
    assert_eq!(report.diverged_at, None, "{}", report.summary());
}

/// A replay with nothing to run, or whose input stops making sense, ends
/// before running a frame on live input.
#[test]
fn empty_and_unreadable_recordings_run_no_live_frames() {
    let project = Project::new();
    let mut recording = record(&project, 40);

    let empty = Recording {
        header: recording.header.clone(),
        frames: Vec::new(),
    };
    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(empty, None).unwrap();
    assert_eq!((report.frames_run, runner.frame_count), (0, 0));

    recording.frames[25].down = vec!["Hyper".into()];
    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(recording, None).unwrap();
    assert_eq!((report.frames_run, runner.frame_count), (25, 25));
    assert!(
        report.stopped.as_deref().unwrap().contains("unknown key"),
        "{}",
        report.summary()
    );
}
