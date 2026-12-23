//! A run recorded in the engine replays to the same frames, in the engine
//! and in the headless runner.

use std::cell::RefCell;
use std::rc::Rc;

use naive_sim::input::{InputEvent, Key, MouseButton};
use naive_sim::replay::Recording;
use naive_sim::test_runner::TestRunner;

use super::super::Engine;
use crate::cli::CliArgs;
use crate::command::CommandRequest;
use crate::physics::PhysicsWorld;
use crate::scripting::ScriptRuntime;
use crate::world::SceneWorld;
use naive_core::command::CommandKind;

const SCENE: &str = r#"
name: Replay
settings: {gravity: [0, -9.81, 0]}
entities:
  - id: player
    components:
      transform: {position: [0, 1, 0]}
      character_controller: {move_speed: 4.0, height: 1.8, radius: 0.3}
  - id: floor
    components:
      transform: {position: [0, -0.5, 0]}
      collider: {shape: box, half_extents: [20, 0.5, 20]}
  - id: ball
    components:
      transform: {position: [2, 3, 0]}
      rigid_body: {body_type: dynamic}
      collider: {shape: sphere, radius: 0.5, restitution: 0.5}
  - id: brain
    components:
      transform: {}
      script: {source: logic/brain.lua}
"#;

const BRAIN: &str = r#"
function init()
    game.shots = 0
    game.trail = ""
    self.objects = {}
    for i = 1, 6 do self.objects[{ n = i }] = true end
    events.on("shot", function(e)
        local keys = {}
        for k in pairs(e.data) do keys[#keys + 1] = k end
        game.trail = game.trail .. table.concat(keys, "")
    end)
end

function update(dt)
    if input.just_pressed("attack") then
        game.shots = game.shots + 1
        physics.apply_impulse("ball", (math.random() - 0.5) * 3, 3, 0)
        local order = ""
        for o in pairs(self.objects) do order = order .. o.n end
        game.last = order .. ":" .. math.random(1000)
        events.emit("shot", { a = 1, b = 2, c = 3, d = 4 })
    end
    local mx, my = input.mouse_delta()
    game.look = (game.look or 0) + mx * dt
    ui.text(10, 10, "shots " .. game.shots, 16, 1, 1, 1, 1)
end
"#;

struct Project(std::path::PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("naive-engine-replay-{}-{id}", std::process::id()));
        std::fs::create_dir_all(path.join("scenes")).unwrap();
        std::fs::create_dir_all(path.join("logic")).unwrap();
        std::fs::write(path.join("scenes/main.yaml"), SCENE).unwrap();
        std::fs::write(path.join("logic/brain.lua"), BRAIN).unwrap();
        Self(path)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An engine with no window, its scene built on the CPU.
fn engine(project: &Project, editor_mode: bool) -> Engine {
    let mut engine = Engine::new(CliArgs {
        command: None,
        scene: None,
        pipeline: None,
        project: project.0.to_string_lossy().into_owned(),
        socket: String::new(),
        hud: false,
        editor_mode,
        no_default_sounds: false,
    });
    engine.audio_system = Rc::new(RefCell::new(crate::audio::AudioSystem::silent()));
    let scene_path = project.0.join("scenes/main.yaml").canonicalize().unwrap();
    let scene = crate::scene::load_scene(&scene_path).unwrap();
    let world = Rc::new(RefCell::new(SceneWorld::new()));
    let physics = Rc::new(RefCell::new(PhysicsWorld::new(glam::Vec3::from(
        scene.settings.gravity,
    ))));
    crate::world::spawn_all_entities_headless(
        &mut world.borrow_mut(),
        &scene,
        &mut physics.borrow_mut(),
    );
    engine.scene_world = Some(world);
    engine.physics_world = Some(physics);
    engine.input_state = Some(Rc::new(RefCell::new(crate::input::InputState::new(
        crate::input::load_bindings(&project.0),
    ))));
    let mut runtime = ScriptRuntime::new();
    engine.register_script_apis(&runtime);
    naive_sim::sim::initialize_pending_scripts(
        engine.scene_world.as_ref().unwrap(),
        &mut runtime,
        &project.0,
    )
    .unwrap();
    engine.script_runtime = Some(runtime);
    engine.scene_path = Some(scene_path);
    engine
}

/// One frame as `Engine::run_frame` runs it for the simulation: the
/// window's input arrives before it, and the per-frame part is cleared
/// (and injected input applied) after it.
fn window_frame(engine: &mut Engine, frame: u64) {
    {
        let input = engine.input_state.as_ref().unwrap();
        let mut input = input.borrow_mut();
        input.cursor_captured = frame > 10;
        match frame % 50 {
            5 => input.handle_event(InputEvent::Key {
                key: Key::W,
                pressed: true,
            }),
            30 => input.handle_event(InputEvent::Key {
                key: Key::W,
                pressed: false,
            }),
            12 => input.handle_event(InputEvent::MouseButton {
                button: MouseButton::Left,
                pressed: true,
            }),
            13 => input.handle_event(InputEvent::MouseButton {
                button: MouseButton::Left,
                pressed: false,
            }),
            // A jump tapped within one frame.
            20 => {
                input.handle_event(InputEvent::Key {
                    key: Key::Space,
                    pressed: true,
                });
                input.handle_event(InputEvent::Key {
                    key: Key::Space,
                    pressed: false,
                });
            }
            _ => {}
        }
        input.handle_event(InputEvent::RawMouseMotion(glam::Vec2::new(
            (frame % 7) as f32 - 3.0,
            0.5,
        )));
        input.handle_event(InputEvent::CursorMoved(glam::Vec2::new(
            frame as f32 * 3.0,
            200.0,
        )));
    }
    engine.delta_time = 1.0 / 60.0 + 0.005 * (frame as f32 * 0.9).sin();
    engine.tick_simulation();
    engine
        .input_state
        .as_ref()
        .unwrap()
        .borrow_mut()
        .begin_frame();
}

fn run_lua(engine: &mut Engine, code: &str) {
    let request: CommandRequest =
        serde_json::from_value(serde_json::json!({"cmd": "run_lua", "code": code})).unwrap();
    let mut ran = false;
    let response = engine.handle_run_lua(&request, &mut ran);
    assert_eq!(response.status, "ok", "{:?}", response.message);
    engine.note_for_tape(CommandKind::RunLua, &request, true, ran);
}

fn record(project: &Project, frames: u64) -> Recording {
    let mut engine = engine(project, false);
    // Some play before recording: the recording starts fresh regardless.
    for frame in 0..15 {
        window_frame(&mut engine, frame);
    }
    engine.start_recording().unwrap();
    for frame in 0..frames {
        if frame == 70 {
            run_lua(
                &mut engine,
                "game.bonus = math.random(50); physics.apply_impulse('ball', 1, 2, 0)",
            );
        }
        window_frame(&mut engine, frame);
    }
    let path = engine.stop_recording("recordings/window.nrec").unwrap().0;
    assert!(engine
        .script_runtime
        .as_ref()
        .unwrap()
        .take_errors()
        .is_empty());
    Recording::read(&path).unwrap()
}

#[test]
fn a_window_recording_replays_headless_and_in_the_engine() {
    let project = Project::new();
    let recording = record(&project, 200);
    assert_eq!(recording.header.host, "window");
    assert_eq!(recording.frames.len(), 200);
    assert_eq!(recording.frames[70].commands.len(), 1);
    assert!(recording
        .frames
        .iter()
        .any(|f| f.down.contains(&"Left".to_string())));

    // Headless, as `naive replay` does.
    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(recording.clone(), None).unwrap();
    assert_eq!(report.frames_run, 200, "{}", report.summary());
    assert_eq!(report.diverged_at, None, "headless: {}", report.summary());
    assert!(runner.take_errors().is_empty());

    // In the engine, with live input that must not leak in.
    let mut engine = engine(&project, false);
    engine.start_replay(recording).unwrap();
    let mut frame = 0;
    while engine.tape.borrow().is_replaying() {
        window_frame(&mut engine, frame + 1000);
        frame += 1;
    }
    let report = engine.tape.borrow().report().cloned().unwrap();
    assert_eq!(report.frames_run, 200, "{}", report.summary());
    assert_eq!(report.diverged_at, None, "engine: {}", report.summary());
}

#[test]
fn editor_recordings_keep_the_player_controller_off() {
    let project = Project::new();
    let mut editor = engine(&project, true);
    editor.start_recording().unwrap();
    for frame in 0..60 {
        window_frame(&mut editor, frame);
    }
    let path = editor.stop_recording("recordings/editor.nrec").unwrap().0;
    let recording = Recording::read(&path).unwrap();
    assert!(!recording.header.player_control);

    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(recording, None).unwrap();
    assert_eq!(report.diverged_at, None, "{}", report.summary());
}

#[test]
fn entity_edits_mark_the_recording_and_end_its_replay_there() {
    let project = Project::new();
    let mut engine = engine(&project, false);
    engine.start_recording().unwrap();
    for frame in 0..20 {
        window_frame(&mut engine, frame);
    }
    let request: CommandRequest = serde_json::from_value(serde_json::json!({
        "cmd": "destroy_entity", "entity_id": "ball"
    }))
    .unwrap();
    engine.note_for_tape(CommandKind::DestroyEntity, &request, true, false);
    for frame in 20..30 {
        window_frame(&mut engine, frame);
    }
    let path = engine.stop_recording("recordings/edit.nrec").unwrap().0;
    let recording = Recording::read(&path).unwrap();
    let mut runner = TestRunner::new(&project.0);
    let report = runner.run_replay(recording, None).unwrap();
    assert_eq!(report.frames_run, 20);
    assert!(report.stopped.unwrap().contains("destroy_entity"));
}

#[test]
fn recording_paths_stay_inside_the_project() {
    let project = Project::new();
    let mut engine = engine(&project, false);
    engine.start_recording().unwrap();
    window_frame(&mut engine, 0);
    assert!(engine.stop_recording("../outside.nrec").is_err());
    assert!(engine.stop_recording("recordings/no_extension").is_err());
    // Still recording after a refused path.
    assert!(engine.tape.borrow().is_recording());
}

#[test]
fn the_replay_command_pauses_at_the_frame_asked_for_and_resumes_the_replay() {
    let project = Project::new();
    record(&project, 150);
    let mut engine = engine(&project, false);
    let response = engine.replay_in_window("recordings/window.nrec", Some(99), Vec::new(), false);
    assert_eq!(response.status, "ok", "{:?}", response.message);
    let data = response.data.unwrap();
    assert_eq!(data["frame"], 99);
    assert_eq!(data["paused"], true);
    assert_eq!(data["report"]["frames_run"], 100);
    assert!(data["report"]["diverged_at"].is_null());
    assert!(engine.paused);
    // Only the paused frame's HUD is waiting to be drawn, not the HUD of
    // every fast-forwarded frame.
    let hud = engine.script_ui.borrow().intents.len();
    assert!(hud <= 4, "{hud} HUD draws piled up");

    // Paused frames do not advance the replay; resuming finishes it.
    window_frame(&mut engine, 0);
    assert_eq!(engine.tape.borrow().frame(), 100);
    engine.paused = false;
    while engine.tape.borrow().is_replaying() {
        window_frame(&mut engine, 0);
    }
    let report = engine.tape.borrow().report().cloned().unwrap();
    assert_eq!(report.frames_run, 150);
    assert_eq!(report.diverged_at, None, "{}", report.summary());

    let missing = engine.replay_in_window("recordings/missing.nrec", None, Vec::new(), false);
    assert_eq!(missing.status, "error");
}

#[test]
fn a_scene_that_cannot_load_leaves_the_running_game_alone() {
    let project = Project::new();
    let mut engine = engine(&project, false);
    for frame in 0..5 {
        window_frame(&mut engine, frame);
    }
    std::fs::write(
        project.0.join("logic/brain.lua"),
        "function update(dt) this is not lua end",
    )
    .unwrap();
    assert!(engine.start_recording().is_err());
    assert!(!engine.tape.borrow().is_recording());
    // The old VM still runs the old scripts.
    let before: i64 = engine
        .script_runtime
        .as_ref()
        .unwrap()
        .lua
        .globals()
        .get::<mlua::Table>("game")
        .unwrap()
        .get("shots")
        .unwrap();
    window_frame(&mut engine, 12);
    window_frame(&mut engine, 13);
    let runtime = engine.script_runtime.as_ref().unwrap();
    let game: mlua::Table = runtime.lua.globals().get("game").unwrap();
    assert_eq!(
        game.get::<i64>("shots").unwrap(),
        before + 1,
        "the old scripts still run"
    );
}

#[test]
fn a_replay_to_the_end_reports_its_last_frame_and_unreached_captures() {
    let project = Project::new();
    record(&project, 80);
    let mut engine = engine(&project, false);
    let response = engine.replay_in_window("recordings/window.nrec", None, vec![500], false);
    let data = response.data.unwrap();
    assert_eq!(data["frame"], 79);
    assert_eq!(data["paused"], false);
    assert_eq!(
        data["capture_errors"][0],
        "frame 500: the replay stopped before it"
    );

    // A replay paused partway ends when a recording starts.
    engine.replay_in_window("recordings/window.nrec", Some(20), Vec::new(), false);
    assert!(engine.tape.borrow().is_replaying());
    engine.start_recording().unwrap();
    assert!(engine.tape.borrow().is_recording());
    assert!(!engine.paused);
}
