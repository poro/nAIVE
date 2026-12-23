//! Lua audio API registration.

use super::ScriptRuntime;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Default playback rate: the file as recorded.
pub const DEFAULT_PITCH: f32 = 1.0;
/// Default stereo pan: centre.
pub const DEFAULT_PAN: f32 = 0.0;

/// Playback rate applied to a sound. Non-finite or non-positive values
/// fall back to [`DEFAULT_PITCH`].
pub fn sanitize_pitch(pitch: f32) -> f32 {
    if pitch.is_finite() && pitch > 0.0 {
        pitch
    } else {
        DEFAULT_PITCH
    }
}

/// Stereo pan in `[-1, 1]` (left to right). Non-finite values fall back
/// to [`DEFAULT_PAN`].
pub fn sanitize_pan(pan: f32) -> f32 {
    if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        DEFAULT_PAN
    }
}

/// One sound the headless stub was asked to play, with the pitch and pan
/// the Lua call applied.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayedSfx {
    pub id: String,
    pub path: String,
    pub volume: f32,
    pub pitch: f32,
    pub pan: f32,
}

/// A sound queued to start when game time reaches `at`.
#[derive(Debug, Clone)]
struct ScheduledSfx {
    at: f32,
    id: String,
    path: String,
    volume: f32,
    pitch: f32,
    pan: f32,
}

/// Audio operations used by Lua, independent of an audio device or library.
pub trait AudioBackend {
    fn play_sfx(
        &mut self,
        id: &str,
        project_root: &Path,
        path: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
    ) -> Result<(), String>;
    fn play_music(
        &mut self,
        project_root: &Path,
        path: &str,
        volume: f32,
        fade_in_secs: f32,
    ) -> Result<(), String>;
    fn stop_sound(&mut self, id: &str, fade_out_secs: f32);
    fn stop_music(&mut self, fade_out_secs: f32);
    /// Seconds into the current music track, or `0` when nothing is playing.
    fn music_position(&self) -> f32;
    /// Seconds of game time the audio clock has advanced.
    fn game_time(&self) -> f32;
    /// Queue a sound to start when [`Self::game_time`] reaches `at`.
    /// A time already reached plays immediately.
    #[allow(clippy::too_many_arguments)]
    fn schedule_sfx(
        &mut self,
        id: &str,
        project_root: &Path,
        path: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
        at: f32,
    ) -> Result<(), String>;
    /// Advance game time by `dt` seconds and start any sounds whose time
    /// has come. Headless music position follows this clock.
    fn advance(&mut self, dt: f32);
}

/// Headless audio preserves the Lua interface without device or filesystem IO.
/// Plays, pitch, pan, music position and scheduled starts are recorded so
/// tests can see what a script asked for.
#[derive(Debug, Default)]
pub struct SilentAudio {
    /// Every sound that started, including ones that were scheduled.
    pub plays: Vec<PlayedSfx>,
    game_time: f32,
    music_playing: bool,
    music_position: f32,
    scheduled: Vec<ScheduledSfx>,
}

impl SilentAudio {
    fn start_sfx(&mut self, id: &str, path: &str, volume: f32, pitch: f32, pan: f32) {
        self.plays.push(PlayedSfx {
            id: id.to_string(),
            path: path.to_string(),
            volume,
            pitch,
            pan,
        });
    }

    fn fire_due(&mut self) {
        let now = self.game_time;
        let due: Vec<ScheduledSfx> = self
            .scheduled
            .iter()
            .filter(|sound| sound.at <= now)
            .cloned()
            .collect();
        self.scheduled.retain(|sound| sound.at > now);
        for sound in due {
            self.start_sfx(&sound.id, &sound.path, sound.volume, sound.pitch, sound.pan);
        }
    }
}

impl AudioBackend for SilentAudio {
    fn play_sfx(
        &mut self,
        id: &str,
        _project_root: &Path,
        path: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
    ) -> Result<(), String> {
        self.start_sfx(id, path, volume, pitch, pan);
        Ok(())
    }

    fn play_music(
        &mut self,
        _project_root: &Path,
        _path: &str,
        _volume: f32,
        _fade_in_secs: f32,
    ) -> Result<(), String> {
        self.music_playing = true;
        self.music_position = 0.0;
        Ok(())
    }

    fn stop_sound(&mut self, id: &str, _fade_out_secs: f32) {
        self.scheduled.retain(|sound| sound.id != id);
    }

    fn stop_music(&mut self, _fade_out_secs: f32) {
        self.music_playing = false;
        self.music_position = 0.0;
    }

    fn music_position(&self) -> f32 {
        if self.music_playing {
            self.music_position
        } else {
            0.0
        }
    }

    fn game_time(&self) -> f32 {
        self.game_time
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule_sfx(
        &mut self,
        id: &str,
        project_root: &Path,
        path: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
        at: f32,
    ) -> Result<(), String> {
        if !at.is_finite() || at <= self.game_time {
            return self.play_sfx(id, project_root, path, volume, pitch, pan);
        }
        self.scheduled.push(ScheduledSfx {
            at,
            id: id.to_string(),
            path: path.to_string(),
            volume,
            pitch,
            pan,
        });
        Ok(())
    }

    fn advance(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.game_time += dt;
            if self.music_playing {
                self.music_position += dt;
            }
        }
        self.fire_due();
    }
}

fn lua_pitch_pan(pitch: Option<f32>, pan: Option<f32>) -> (f32, f32) {
    (
        sanitize_pitch(pitch.unwrap_or(DEFAULT_PITCH)),
        sanitize_pan(pan.unwrap_or(DEFAULT_PAN)),
    )
}

impl ScriptRuntime {
    /// Register audio API functions that control the audio system from Lua.
    pub fn register_audio_api<A: AudioBackend + 'static>(
        &self,
        audio_system: Rc<RefCell<A>>,
        project_root: PathBuf,
    ) -> Result<(), String> {
        let globals = self.lua.globals();
        let audio_table = self.lua.create_table().map_err(|e| e.to_string())?;

        // audio.play_sfx(id, path, volume [, pitch [, pan]])
        let root1 = project_root.clone();
        let audio = audio_system.clone();
        let play_sfx_fn = self
            .lua
            .create_function(
                move |_,
                      (id, path, volume, pitch, pan): (
                    String,
                    String,
                    f32,
                    Option<f32>,
                    Option<f32>,
                )| {
                    let (pitch, pan) = lua_pitch_pan(pitch, pan);
                    let mut audio = audio.borrow_mut();
                    if let Err(e) = audio.play_sfx(&id, &root1, &path, volume, pitch, pan) {
                        tracing::error!("[Lua] audio.play_sfx error: {}", e);
                    }
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
        audio_table
            .set("play_sfx", play_sfx_fn)
            .map_err(|e| e.to_string())?;

        // audio.play_music(path, volume, fade_in_secs)
        let root2 = project_root.clone();
        let audio = audio_system.clone();
        let play_music_fn = self
            .lua
            .create_function(move |_, (path, volume, fade_in): (String, f32, f32)| {
                let mut audio = audio.borrow_mut();
                if let Err(e) = audio.play_music(&root2, &path, volume, fade_in) {
                    tracing::error!("[Lua] audio.play_music error: {}", e);
                }
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        audio_table
            .set("play_music", play_music_fn)
            .map_err(|e| e.to_string())?;

        // audio.stop_sound(id, fade_out_secs)
        let audio = audio_system.clone();
        let stop_sound_fn = self
            .lua
            .create_function(move |_, (id, fade_out): (String, f32)| {
                let mut audio = audio.borrow_mut();
                audio.stop_sound(&id, fade_out);
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        audio_table
            .set("stop_sound", stop_sound_fn)
            .map_err(|e| e.to_string())?;

        // audio.stop_music(fade_out_secs)
        let audio = audio_system.clone();
        let stop_music_fn = self
            .lua
            .create_function(move |_, fade_out: f32| {
                let mut audio = audio.borrow_mut();
                audio.stop_music(fade_out);
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        audio_table
            .set("stop_music", stop_music_fn)
            .map_err(|e| e.to_string())?;

        // audio.music_position() -> seconds into the current track
        let audio = audio_system.clone();
        let music_position_fn = self
            .lua
            .create_function(move |_, ()| Ok(audio.borrow().music_position()))
            .map_err(|e| e.to_string())?;
        audio_table
            .set("music_position", music_position_fn)
            .map_err(|e| e.to_string())?;

        // audio.game_time() -> seconds of game time the audio clock has seen
        let audio = audio_system.clone();
        let game_time_fn = self
            .lua
            .create_function(move |_, ()| Ok(audio.borrow().game_time()))
            .map_err(|e| e.to_string())?;
        audio_table
            .set("game_time", game_time_fn)
            .map_err(|e| e.to_string())?;

        // audio.schedule_sfx(id, path, volume, at [, pitch [, pan]])
        // `at` is game time in seconds (see audio.game_time).
        let root3 = project_root;
        let audio = audio_system.clone();
        let schedule_sfx_fn = self
            .lua
            .create_function(
                move |_,
                      (id, path, volume, at, pitch, pan): (
                    String,
                    String,
                    f32,
                    f32,
                    Option<f32>,
                    Option<f32>,
                )| {
                    let (pitch, pan) = lua_pitch_pan(pitch, pan);
                    let mut audio = audio.borrow_mut();
                    if let Err(e) = audio.schedule_sfx(&id, &root3, &path, volume, pitch, pan, at) {
                        tracing::error!("[Lua] audio.schedule_sfx error: {}", e);
                    }
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
        audio_table
            .set("schedule_sfx", schedule_sfx_fn)
            .map_err(|e| e.to_string())?;

        globals
            .set("audio", audio_table)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
