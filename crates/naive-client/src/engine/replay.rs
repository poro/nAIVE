//! Recording and replaying input in the engine (`naive_sim::replay`,
//! `docs/determinism.md`): the `record` and `replay` commands, `naive run
//! --record` and `--replay`, and the fresh restart every recording and
//! replay begins with.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use naive_sim::replay::{Header, RecordedCommand, Recording};
use serde_json::json;

use super::Engine;
use crate::command::{CommandResponse, PendingCommand};

/// What `naive run --record` or `--replay` asked for: done once the
/// scene has loaded.
#[derive(Debug, Clone)]
pub enum StartupTape {
    /// Record from the first frame and write the file when the window
    /// closes.
    Record(PathBuf),
    /// Replay the file in the window, in real time.
    Replay(PathBuf),
}

/// The run a fresh start begins: its `math.random` seed and, for a
/// replay, the recorded viewport size.
pub(crate) struct FreshStart {
    pub seed: u32,
    pub viewport: Option<[u32; 2]>,
}

/// Where `record stop` writes when no path is given.
pub(super) fn default_recording_path() -> String {
    let now = web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("recordings/run-{now}.nrec")
}

impl Engine {
    /// The running scene as a project-relative path, for recordings.
    pub(super) fn current_scene_relative(&self) -> Option<String> {
        let scene = self.scene_path.as_ref()?;
        let root = self.project_root.canonicalize().ok()?;
        let relative = scene.strip_prefix(&root).ok()?;
        Some(
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
        )
    }

    /// Start `scene` from nothing, as `naive run` does at launch and as the
    /// headless runner's `TestRunner::restart` does: a new Lua VM seeded
    /// with `seed`, new events, particles, tweens, pools, swarms, input,
    /// camera shake and UI, and, with `viewport`, that viewport size.
    /// Every recording and replay starts here.
    pub(crate) fn restart_fresh(
        &mut self,
        scene_rel: &str,
        seed: u32,
        viewport: Option<[u32; 2]>,
    ) -> Result<(), String> {
        let scene_path = crate::project_path::resolve(&self.project_root, scene_rel)?;
        let scene = crate::scene::load_scene(&scene_path)
            .map_err(|e| format!("cannot load {scene_rel}: {e}"))?;
        if self.scene_world.is_none() || self.input_state.is_none() {
            return Err("no scene is running".into());
        }
        // Check the scene's scripts before anything is reset: a scene that
        // cannot load leaves the running game as it was.
        if let Some(runtime) = &self.script_runtime {
            crate::sim::preflight_scripts(&scene, runtime, &self.project_root)?;
        }
        let fresh = FreshStart { seed, viewport };
        if self.gpu.is_some() {
            if !self.replace_scene_with(scene, Some(fresh)) {
                return Err(format!("{scene_rel} could not be loaded (see the log)"));
            }
        } else {
            #[cfg(test)]
            {
                self.reset_for_fresh_start(&fresh)?;
                self.restart_scene_without_gpu(&scene);
            }
            #[cfg(not(test))]
            return Err("the renderer is not running".into());
        }
        self.undo_stack.clear();
        self.scene_path = Some(scene_path);
        Ok(())
    }

    /// Everything but the scene itself, from nothing: a new Lua VM over the
    /// same shared handles, seeded; new events, particles, tweens, pools,
    /// swarms, input, camera shake and UI. `replace_scene_with` calls this
    /// once the new scene has passed its checks.
    pub(crate) fn reset_for_fresh_start(&mut self, fresh: &FreshStart) -> Result<(), String> {
        // The old VM's listeners and registry keys go with it.
        self.lua_event_listeners.borrow_mut().clear();
        self.lua_listener_id_map.borrow_mut().clear();
        *self.next_lua_listener_id.borrow_mut() = 0;
        let runtime = naive_sim::scripting::ScriptRuntime::new();
        self.register_script_apis(&runtime);
        runtime
            .seed_random(fresh.seed)
            .map_err(|e| format!("seeding math.random: {e}"))?;
        self.script_runtime = Some(runtime);

        {
            let mut bus = self.event_bus.borrow_mut();
            *bus = crate::events::EventBus::new(1000);
            bus.load_schema(&self.project_root);
        }
        *self.particle_system.borrow_mut() = crate::particles::ParticleSystem::new();
        *self.camera_shake.borrow_mut() = Default::default();
        *self.script_ui.borrow_mut() = Default::default();
        self.tween_system = crate::tween::TweenSystem::new();
        *self.pool_manager.borrow_mut() = crate::world::EntityPoolManager::new();
        *self.entity_commands.borrow_mut() = crate::world::EntityCommandQueue::new();
        *self.swarm_bus.borrow_mut() = crate::swarm_api::SwarmBus::new();
        if let Some(input) = &self.input_state {
            let bindings = crate::input::load_bindings(&self.project_root);
            *input.borrow_mut() = crate::input::InputState::new(bindings);
        }
        if let Some([width, height]) = fresh.viewport {
            *self.viewport.borrow_mut() = naive_sim::presentation::Viewport::new(width, height);
        }
        Ok(())
    }

    /// The CPU part of [`Engine::replace_scene_with`], for an engine with
    /// no window (tests).
    #[cfg(test)]
    fn restart_scene_without_gpu(&mut self, scene: &crate::scene::SceneFile) {
        let (Some(world), Some(physics)) = (&self.scene_world, &self.physics_world) else {
            return;
        };
        let _ = crate::sim::clear_scene(
            crate::sim::SceneTeardown {
                scene_world: world,
                physics_world: Some(physics),
                script_runtime: self.script_runtime.as_mut(),
                entity_commands: &self.entity_commands,
                event_bus: &self.event_bus,
                pool_manager: &self.pool_manager,
                particle_system: &*self.particle_system,
                lua_event_listeners: &self.lua_event_listeners,
                next_lua_listener_id: &self.next_lua_listener_id,
                lua_listener_id_map: &self.lua_listener_id_map,
                camera_shake: &self.camera_shake,
                ui_frame: &self.script_ui,
                swarm_bus: &self.swarm_bus,
            },
            glam::Vec3::from(scene.settings.gravity),
        );
        crate::world::spawn_all_entities_headless(
            &mut world.borrow_mut(),
            scene,
            &mut physics.borrow_mut(),
        );
        if let Some(runtime) = self.script_runtime.as_mut() {
            runtime.restart_object_numbering();
            if let Err(error) =
                crate::sim::initialize_pending_scripts(world, runtime, &self.project_root)
            {
                tracing::error!("restart: {error}");
            }
        }
    }

    /// Restart the current scene fresh with a new run seed and record from
    /// its first frame.
    pub(crate) fn start_recording(&mut self) -> Result<(), String> {
        // A loaded replay (say, paused partway) ends here.
        self.tape
            .borrow_mut()
            .stop_replay(Some("a recording started".into()));
        let scene = self
            .current_scene_relative()
            .ok_or("no scene file is running to record")?;
        let seed = naive_sim::scripting::clock_seed();
        let viewport = *self.viewport.borrow();
        let size = [viewport.width, viewport.height];
        self.tape.borrow_mut().stop_recording();
        self.restart_fresh(&scene, seed, Some(size))?;
        let header = Header::new(
            "window",
            &scene,
            seed,
            size,
            !self.args.editor_mode,
            &self.project_root,
        );
        self.tape.borrow_mut().start_recording(header);
        self.paused = false;
        tracing::info!("Recording input from a fresh start of {scene}");
        Ok(())
    }

    /// Stop recording and write the file to `relative` (a project path
    /// ending in .nrec). Returns the path written and the frame count.
    pub(crate) fn stop_recording(&mut self, relative: &str) -> Result<(PathBuf, usize), String> {
        let path =
            crate::project_path::resolve_with_extension(&self.project_root, relative, "nrec")?;
        let recording = self
            .tape
            .borrow_mut()
            .stop_recording()
            .ok_or("not recording")?;
        recording.write(&path)?;
        tracing::info!(
            "Recorded {} frames to {}",
            recording.frames.len(),
            path.display()
        );
        Ok((path, recording.frames.len()))
    }

    /// Tell the tape about an editor command that just changed the world,
    /// so a recording can repeat it or stop before it.
    pub(super) fn note_command_for_tape(&self, command: RecordedCommand) {
        self.tape.borrow_mut().note_command(command);
    }

    /// Start replaying `recording` in the window from a fresh start of its
    /// scene, in real time unless the caller fast-forwards.
    pub(crate) fn start_replay(&mut self, recording: Recording) -> Result<(), String> {
        if self.tape.borrow().is_recording() {
            return Err("recording is running; stop it before replaying".into());
        }
        let header = recording.header.clone();
        self.restart_fresh(&header.scene, header.seed, Some(header.viewport))?;
        self.tape
            .borrow_mut()
            .start_replay(recording, None, &self.project_root);
        self.paused = false;
        Ok(())
    }

    /// Replay the recording at `relative` in the window: fast-forward
    /// (simulation only, sound held back) to `to_frame`, capture the
    /// `capture_at` frames, and pause there with the rest still to come.
    pub(super) fn replay_in_window(
        &mut self,
        relative: &str,
        to_frame: Option<u32>,
        mut capture_at: Vec<u32>,
        include_ui: bool,
    ) -> CommandResponse {
        let recording =
            match crate::project_path::resolve_with_extension(&self.project_root, relative, "nrec")
                .and_then(|path| Recording::read(&path))
            {
                Ok(recording) => recording,
                Err(error) => return CommandResponse::error(error),
            };
        let last = recording.frames.len().saturating_sub(1) as u64;
        let target = to_frame.map_or(last, |frame| u64::from(frame).min(last));
        capture_at.sort_unstable();
        capture_at.dedup();
        if let Err(error) = self.start_replay(recording) {
            return CommandResponse::error(error);
        }

        self.audio_system.borrow_mut().set_fast_forward(true);
        let mut captures = Vec::new();
        let mut capture_errors = Vec::new();
        let mut last_run = None;
        loop {
            let frame = {
                let tape = self.tape.borrow();
                if !tape.is_replaying() || tape.frame() > target {
                    break;
                }
                tape.frame()
            };
            // Frames skipped by rendering would pile their HUD up; keep only
            // this frame's, as the headless runner does.
            self.script_ui.borrow_mut().intents.clear();
            self.tick_simulation_running();
            last_run = Some(frame);
            if capture_at.binary_search(&(frame as u32)).is_ok() {
                let relative = format!("captures/replay_{frame}.png");
                match self.capture_current_frame(&relative, include_ui) {
                    Ok(path) => captures.push(json!({ "frame": frame, "path": path })),
                    Err(error) => capture_errors.push(format!("frame {frame}: {error}")),
                }
            }
        }
        self.audio_system.borrow_mut().set_fast_forward(false);
        for frame in capture_at {
            if last_run.is_none_or(|last| u64::from(frame) > last) {
                capture_errors.push(format!("frame {frame}: the replay stopped before it"));
            }
        }

        // Pause on the frame asked for, with the rest of the replay still
        // to come when the engine resumes.
        let tape = self.tape.borrow();
        let remaining = tape.is_replaying();
        drop(tape);
        self.paused = remaining;
        let tape = self.tape.borrow();
        CommandResponse::ok(json!({
            "frame": last_run,
            "paused": self.paused,
            "replaying": remaining,
            "report": tape.report(),
            "captures": captures,
            "capture_errors": capture_errors,
        }))
    }

    /// Render what the simulation holds now into a PNG at `relative`, with
    /// this frame's HUD when `include_ui`. For replays, which advance the
    /// simulation without rendering.
    fn capture_current_frame(
        &mut self,
        relative: &str,
        include_ui: bool,
    ) -> Result<String, String> {
        let path = crate::capture::capture_path(&self.project_root, relative)?;
        self.prepare_render();
        let gpu = self.gpu.as_ref().ok_or("The renderer is not running")?;
        let target = crate::capture::create_capture_target(gpu);
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        self.render_scene_to(gpu, &view, None);
        if include_ui {
            if let (Some(ui), Some(font)) = (&self.ui_renderer, &self.bitmap_font) {
                let mut encoder =
                    gpu.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("Replay capture UI encoder"),
                        });
                ui.borrow_mut().render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &view,
                    &font.borrow(),
                    gpu.config.width,
                    gpu.config.height,
                    0.0,
                );
                gpu.queue.submit(std::iter::once(encoder.finish()));
            }
        }
        crate::capture::save_texture_png(gpu, &target, &path)
            .map(|_| path.display().to_string())
            .map_err(|e| format!("capture failed: {e}"))
    }

    /// `naive run --record/--replay`, once the scene is loaded.
    pub(super) fn begin_startup_tape(&mut self) {
        let Some(startup) = self.startup_tape.take() else {
            return;
        };
        let result = match &startup {
            StartupTape::Record(path) => {
                self.cli_recording = Some(path.clone());
                self.start_recording()
            }
            StartupTape::Replay(path) => {
                Recording::read(path).and_then(|recording| self.start_replay(recording))
            }
        };
        if let Err(error) = result {
            tracing::error!("{startup:?}: {error}");
        }
    }

    /// Write the `naive run --record` recording, when the window closes.
    pub(super) fn finish_cli_recording(&mut self) {
        let Some(path) = self.cli_recording.take() else {
            return;
        };
        let Some(recording) = self.tape.borrow_mut().stop_recording() else {
            return;
        };
        match recording.write(&path) {
            Ok(()) => println!(
                "Recorded {} frames to {}",
                recording.frames.len(),
                path.display()
            ),
            Err(error) => eprintln!("Could not write the recording: {error}"),
        }
    }
}

/// Headless replays the `replay` command runs in a separate `naive replay`
/// process, so the window stays responsive. One at a time.
#[derive(Default)]
pub struct ReplayJobs {
    running: Arc<AtomicBool>,
}

impl ReplayJobs {
    pub(super) fn start(
        &self,
        project_root: PathBuf,
        relative: String,
        to_frame: Option<u32>,
        trace: Option<TraceRequest>,
        timeout_seconds: u32,
        pending: PendingCommand,
    ) {
        let file =
            match crate::project_path::resolve_with_extension(&project_root, &relative, "nrec") {
                Ok(file) => file,
                Err(error) => {
                    let _ = pending.responder.send(CommandResponse::error(error));
                    return;
                }
            };
        if self
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            let _ = pending.responder.send(CommandResponse::error(
                "A headless replay is already running; retry after it finishes",
            ));
            return;
        }
        let running = self.running.clone();
        let reply = Arc::new(Mutex::new(Some(pending.responder)));
        let thread_reply = reply.clone();
        let spawned = std::thread::Builder::new()
            .name("naive-replay".into())
            .spawn(move || {
                /// Frees the slot however the thread ends.
                struct Free(Arc<AtomicBool>);
                impl Drop for Free {
                    fn drop(&mut self) {
                        self.0.store(false, Ordering::Release);
                    }
                }
                let free = Free(running);
                let response = std::panic::catch_unwind(|| {
                    run_headless_replay(&project_root, &file, to_frame, trace, timeout_seconds)
                })
                .unwrap_or_else(|_| CommandResponse::error("The headless replay failed"));
                drop(free);
                if let Some(reply) = thread_reply
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take()
                {
                    let _ = reply.send(response);
                }
            });
        if let Err(error) = spawned {
            self.running.store(false, Ordering::Release);
            if let Some(reply) = reply.lock().unwrap().take() {
                let _ = reply.send(CommandResponse::error(format!(
                    "cannot start the replay: {error}"
                )));
            }
        }
    }
}

/// Run `naive replay --json` on `file` and return its report.
/// What `input_trace` with a recording asks of a headless replay: the
/// frames to trace and, optionally, the action to show.
pub(super) struct TraceRequest {
    pub from: u64,
    pub to: u64,
    pub action: Option<String>,
}

fn run_headless_replay(
    project_root: &Path,
    file: &Path,
    to_frame: Option<u32>,
    trace: Option<TraceRequest>,
    timeout_seconds: u32,
) -> CommandResponse {
    let executable = match std::env::current_exe() {
        Ok(executable) => executable,
        Err(error) => return CommandResponse::error(error.to_string()),
    };
    let mut command = std::process::Command::new(executable);
    command
        .current_dir(project_root)
        .arg("replay")
        .arg(file)
        .arg("--json")
        .arg("--timeout-seconds")
        .arg(timeout_seconds.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(frame) = to_frame {
        command.arg("--to").arg(frame.to_string());
    }
    if let Some(trace) = &trace {
        command
            .arg("--trace")
            .arg(format!("{}:{}", trace.from, trace.to));
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return CommandResponse::error(format!("cannot run naive replay: {error}")),
    };
    // Drain both pipes while waiting, so a long report cannot block the
    // child on a full pipe.
    let drain = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let stdout = drain(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    );
    let stderr = drain(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    );
    // The child gives up at its own deadline; this one is a backstop.
    let deadline =
        web_time::Instant::now() + std::time::Duration::from_secs(u64::from(timeout_seconds) + 3);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if web_time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return CommandResponse::error(format!(
                    "the replay did not finish in {timeout_seconds} s"
                ));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(error) => return CommandResponse::error(error.to_string()),
        }
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr);
        let reason = stderr
            .lines()
            .rev()
            .find(|line| line.starts_with("Error"))
            .unwrap_or("see the log");
        return CommandResponse::error(format!("naive replay failed: {reason}"));
    }
    let mut report = match serde_json::from_slice::<naive_sim::replay::ReplayReport>(&stdout) {
        Ok(report) => report,
        Err(error) => return CommandResponse::error(format!("unreadable replay report: {error}")),
    };
    match trace {
        None => CommandResponse::ok(json!({ "report": report, "headless": true })),
        Some(trace) => {
            let frames: Vec<_> = std::mem::take(&mut report.trace)
                .iter()
                .filter_map(|frame| naive_sim::input_trace::about(frame, trace.action.as_deref()))
                .collect();
            CommandResponse::ok(json!({ "frames": frames, "replay": report }))
        }
    }
}

#[cfg(test)]
mod tests;
