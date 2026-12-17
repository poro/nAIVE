//! Every game in `games/` replays a recorded run to the same world, frame
//! by frame (`naive_sim::replay`, `docs/determinism.md`).
//!
//! Each game is played headless for 30 s by input built from its own
//! bindings: every bound key pressed in turn and held for a while, left
//! clicks, mouse motion and a moving cursor, at a frame time that wobbles as
//! a window's does. The recording is replayed twice, in fresh runners, and
//! every frame's state hash must match.
//!
//! `cargo test -p naive-sim --features scripting --test replay_games -- --ignored`
//! rewrites the short example recording each game keeps in `recordings/`.
#![cfg(feature = "scripting")]

use std::path::{Path, PathBuf};

use naive_sim::input::{InputEvent, InputTrigger, Key, MouseButton};
use naive_sim::replay::Recording;
use naive_sim::test_runner::TestRunner;

const GAMES: [&str; 10] = [
    "chime-pond",
    "clockmaker",
    "deep-lens",
    "lamplighter",
    "lantern-lanes",
    "moth-light",
    "peg-orchard",
    "pill-bug-siege",
    "quarry-blast",
    "thermal-glider",
];

fn game_root(game: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../games")
        .join(game)
}

/// The game's first scene, from its `naive.yaml`.
fn default_scene(root: &Path) -> String {
    let config = std::fs::read_to_string(root.join("naive.yaml")).unwrap();
    config
        .lines()
        .find_map(|line| line.trim().strip_prefix("default_scene:"))
        .map(|scene| scene.trim().trim_matches('"').to_string())
        .expect("naive.yaml names a default scene")
}

/// The keys the game binds, sorted; restart and escape keys left out so the
/// run keeps going.
fn bound_keys(runner: &TestRunner) -> Vec<String> {
    let input = runner.input_state.borrow();
    let mut keys: Vec<String> = input
        .bindings()
        .actions
        .iter()
        .filter(|(action, _)| !action.contains("restart") && !action.contains("quit"))
        .flat_map(|(_, triggers)| triggers.iter())
        .filter_map(|trigger| {
            let (InputTrigger::Key(name) | InputTrigger::Mouse(name)) = trigger;
            Key::from_name(name).map(|_| name.clone())
        })
        .filter(|name| name != "Escape")
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Play `frames` frames of the game, recording them.
fn record_game(game: &str, frames: u64) -> Recording {
    let root = game_root(game);
    let mut runner = TestRunner::new(&root);
    runner.load_scene(&default_scene(&root)).unwrap();
    runner.start_recording().unwrap();
    let keys = bound_keys(&runner);
    assert!(!keys.is_empty(), "{game} binds no keys");
    let mut held: Vec<(String, u64)> = Vec::new();
    for frame in 0..frames {
        {
            let mut input = runner.input_state.borrow_mut();
            if frame % 23 == 5 {
                let key = keys[(frame / 23) as usize % keys.len()].clone();
                input.inject_key_press(&key);
                held.push((key, frame + 1 + (frame * 7) % 41));
            }
            held.retain(|(key, until)| {
                let release = *until == frame;
                if release {
                    input.inject_key_release(key);
                }
                !release
            });
            match frame % 90 {
                45 => input.inject_mouse_press(MouseButton::Left),
                47 => input.inject_mouse_release(MouseButton::Left),
                _ => {}
            }
            let t = frame as f32 * 0.05;
            input.handle_event(InputEvent::CursorMoved(glam::Vec2::new(
                640.0 + 300.0 * t.sin(),
                360.0 + 200.0 * (t * 0.7).cos(),
            )));
        }
        runner.delta_time = 1.0 / 60.0 + 0.004 * (frame as f32 * 1.3).sin();
        runner.step_frame();
        if frame % 3 == 0 {
            let (dx, dy) = ((frame % 11) as f32 - 5.0, (frame % 7) as f32 - 3.0);
            runner.input_state.borrow_mut().inject_mouse_motion(dx, dy);
        }
    }
    let recording = runner.stop_recording().unwrap();
    let errors = runner.take_errors();
    assert!(errors.is_empty(), "{game}: {errors:?}");
    recording
}

#[test]
fn every_game_replays_a_recorded_run_to_the_same_state() {
    for game in GAMES {
        let recording = record_game(game, 1800);
        assert!(
            recording
                .frames
                .iter()
                .filter(|f| !f.down.is_empty())
                .count()
                > 50,
            "{game}: the recording holds the key presses"
        );
        let mut finals = Vec::new();
        for _ in 0..2 {
            let mut runner = TestRunner::new(&game_root(game));
            let report = runner.run_replay(recording.clone(), None).unwrap();
            assert_eq!(report.frames_run, 1800, "{game}: {}", report.summary());
            assert_eq!(report.diverged_at, None, "{game}: {}", report.summary());
            let errors = runner.take_errors();
            assert!(errors.is_empty(), "{game}: {errors:?}");
            finals.push(report.final_state);
        }
        assert_eq!(finals[0], finals[1], "{game}");
    }
}

/// Each game's example recording replays to the end without errors, and
/// the same way twice. Its stored hashes come from the machine that wrote
/// it, so matching them is only required there (`same_engine` and no
/// changed files) — another machine's floats may differ.
#[test]
fn every_games_example_recording_replays() {
    for game in GAMES {
        let root = game_root(game);
        let file = root.join("recordings/example.nrec");
        let recording = Recording::read(&file).unwrap();
        let mut finals = Vec::new();
        for _ in 0..2 {
            let mut runner = TestRunner::new(&root);
            let report = runner.run_replay(recording.clone(), None).unwrap();
            assert_eq!(
                report.frames_run,
                report.recorded_frames,
                "{game}: {}",
                report.summary()
            );
            assert!(report.stopped.is_none(), "{game}: {}", report.summary());
            let errors = runner.take_errors();
            assert!(errors.is_empty(), "{game}: {errors:?}");
            finals.push(report.final_state);
        }
        assert_eq!(finals[0], finals[1], "{game}");
    }
}

/// Write each game's `recordings/example.nrec`: 10 s of the same input.
#[test]
#[ignore = "rewrites the example recordings in games/"]
fn write_example_recordings() {
    for game in GAMES {
        let recording = record_game(game, 600);
        let file = game_root(game).join("recordings/example.nrec");
        recording.write(&file).unwrap();
        println!(
            "{game}: {} frames -> {}",
            recording.frames.len(),
            file.display()
        );
    }
}
