use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::Vec3;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::PlaybackState;
use kira::Tween;
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend};

/// Audio component for entities that emit spatial sound.
#[derive(Debug, Clone)]
pub struct AudioSource {
    pub sound_path: PathBuf,
    pub volume: f32,
    pub looping: bool,
    pub spatial: bool,
    pub max_distance: f32,
}

/// A sound queued to start when game time reaches `at`.
struct ScheduledSfx {
    at: f32,
    id: String,
    project_root: PathBuf,
    path: String,
    volume: f32,
    pitch: f32,
    pan: f32,
}

/// Central audio system wrapping Kira.
pub struct AudioSystem {
    manager: Option<AudioManager>,
    /// Active sound handles keyed by a string identifier.
    sounds: HashMap<String, StaticSoundHandle>,
    /// Music track handle.
    music: Option<StaticSoundHandle>,
    /// Listener position for spatial audio.
    listener_pos: Vec3,
    /// Master volume.
    master_volume: f32,
    /// Set while a replay fast-forwards: sounds are skipped, and the music
    /// the game asked for is held until normal play resumes.
    fast_forward: Option<Option<HeldMusic>>,
    /// Game time used to fire [`Self::schedule_sfx`] starts.
    game_time: f32,
    /// Headless music clock, used when there is no Kira handle.
    silent_music_playing: bool,
    silent_music_position: f32,
    scheduled: Vec<ScheduledSfx>,
    /// Last pitch and pan applied to a started sound, for tests.
    #[cfg(test)]
    last_sfx: Option<(f32, f32)>,
}

/// Music a script started while fast-forwarding, to start when it ends.
struct HeldMusic {
    project_root: std::path::PathBuf,
    path: String,
    volume: f32,
}

impl AudioSystem {
    /// A headless backend with the same Lua interface and no audio-device IO.
    pub fn silent() -> Self {
        Self {
            manager: None,
            sounds: HashMap::new(),
            music: None,
            listener_pos: Vec3::ZERO,
            master_volume: 1.0,
            fast_forward: None,
            game_time: 0.0,
            silent_music_playing: false,
            silent_music_position: 0.0,
            scheduled: Vec::new(),
            #[cfg(test)]
            last_sfx: None,
        }
    }

    pub fn new() -> Self {
        let settings = AudioManagerSettings::<DefaultBackend> {
            main_track_builder: kira::track::MainTrackBuilder::new().sound_capacity(512),
            ..Default::default()
        };
        let manager = AudioManager::<DefaultBackend>::new(settings)
            .map_err(|e| {
                tracing::warn!("Failed to initialize audio: {}. Audio disabled.", e);
                e
            })
            .ok();

        if manager.is_some() {
            tracing::info!("Audio system initialized (Kira)");
        }

        Self {
            manager,
            sounds: HashMap::new(),
            music: None,
            listener_pos: Vec3::ZERO,
            master_volume: 1.0,
            fast_forward: None,
            game_time: 0.0,
            silent_music_playing: false,
            silent_music_position: 0.0,
            scheduled: Vec::new(),
            #[cfg(test)]
            last_sfx: None,
        }
    }

    /// Update the listener position (typically the camera/player position).
    pub fn set_listener_position(&mut self, pos: Vec3) {
        self.listener_pos = pos;
    }

    /// While `on`, a replay is fast-forwarding: sound effects are skipped
    /// and the music scripts ask for is held. Turning it off starts the
    /// music that was playing at the end, if any.
    pub fn set_fast_forward(&mut self, on: bool) {
        if on {
            self.fast_forward.get_or_insert(None);
        } else if let Some(Some(held)) = self.fast_forward.take() {
            if let Err(error) = self.play_music(&held.project_root, &held.path, held.volume, 0.5) {
                tracing::warn!("Could not resume music after the replay: {error}");
            }
        }
    }

    /// Play a one-shot sound effect.
    ///
    /// `pitch` is the playback rate (`1.0` is the recorded speed) and `pan`
    /// is stereo position from `-1.0` (left) to `1.0` (right).
    pub fn play_sfx(
        &mut self,
        id: &str,
        project_root: &Path,
        path: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
    ) -> Result<(), String> {
        if self.fast_forward.is_some() {
            return Ok(());
        }
        let pitch = crate::scripting::sanitize_pitch(pitch);
        let pan = crate::scripting::sanitize_pan(pan);
        #[cfg(test)]
        {
            self.last_sfx = Some((pitch, pan));
        }
        let manager = match &mut self.manager {
            Some(m) => m,
            None => return Ok(()), // Audio disabled
        };

        let full_path = crate::project_path::resolve(project_root, path)?;
        let sound_data = load_sound(&full_path)
            .map_err(|e| format!("Failed to load sound {:?}: {}", full_path, e))?;

        let handle = manager
            .play(
                sound_data
                    .volume(linear_volume(volume * self.master_volume))
                    .playback_rate(f64::from(pitch))
                    .panning(pan),
            )
            .map_err(|e| format!("Failed to play sound: {}", e))?;

        self.sounds.insert(id.to_string(), handle);
        Ok(())
    }

    /// Queue a sound to start when game time reaches `at` seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn schedule_sfx(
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
        if self.fast_forward.is_some() {
            return Ok(());
        }
        self.scheduled.push(ScheduledSfx {
            at,
            id: id.to_string(),
            project_root: project_root.to_path_buf(),
            path: path.to_string(),
            volume,
            pitch,
            pan,
        });
        Ok(())
    }

    /// Seconds into the current music track, or `0` when nothing is playing.
    pub fn music_position(&self) -> f32 {
        if let Some(music) = &self.music {
            return music.position() as f32;
        }
        if self.silent_music_playing {
            self.silent_music_position
        } else {
            0.0
        }
    }

    /// Seconds of game time the audio clock has advanced.
    pub fn game_time(&self) -> f32 {
        self.game_time
    }

    /// Advance game time and start any sounds whose scheduled time has come.
    pub fn advance(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.game_time += dt;
            if self.music.is_none() && self.silent_music_playing {
                self.silent_music_position += dt;
            }
        }
        if self.fast_forward.is_some() {
            let now = self.game_time;
            self.scheduled.retain(|sound| sound.at > now);
            return;
        }
        let now = self.game_time;
        let due: Vec<ScheduledSfx> = self
            .scheduled
            .iter()
            .filter(|sound| sound.at <= now)
            .map(|sound| ScheduledSfx {
                at: sound.at,
                id: sound.id.clone(),
                project_root: sound.project_root.clone(),
                path: sound.path.clone(),
                volume: sound.volume,
                pitch: sound.pitch,
                pan: sound.pan,
            })
            .collect();
        self.scheduled.retain(|sound| sound.at > now);
        for sound in due {
            if let Err(error) = self.play_sfx(
                &sound.id,
                &sound.project_root,
                &sound.path,
                sound.volume,
                sound.pitch,
                sound.pan,
            ) {
                tracing::error!("[audio] scheduled sound '{}' failed: {error}", sound.id);
            }
        }
    }

    /// Play music (replaces any currently playing music).
    pub fn play_music(
        &mut self,
        project_root: &Path,
        path: &str,
        volume: f32,
        fade_in_secs: f32,
    ) -> Result<(), String> {
        if self.fast_forward.is_some() {
            // What was playing stops, as it would; the new track waits.
            if let Some(mut music) = self.music.take() {
                music.stop(Tween::default());
            }
            self.fast_forward = Some(Some(HeldMusic {
                project_root: project_root.to_path_buf(),
                path: path.to_string(),
                volume,
            }));
            return Ok(());
        }
        if self.manager.is_none() {
            self.silent_music_playing = true;
            self.silent_music_position = 0.0;
            return Ok(());
        }
        let Some(manager) = self.manager.as_mut() else {
            return Ok(());
        };

        // Stop current music
        if let Some(mut music) = self.music.take() {
            music.stop(Tween {
                duration: std::time::Duration::from_secs_f32(0.5),
                ..Default::default()
            });
        }

        let full_path = crate::project_path::resolve(project_root, path)?;
        let sound_data = load_sound(&full_path)
            .map_err(|e| format!("Failed to load music {:?}: {}", full_path, e))?;

        self.silent_music_playing = false;
        self.silent_music_position = 0.0;

        let handle = manager
            .play(sound_data.volume(Decibels::SILENCE).loop_region(..))
            .map_err(|e| format!("Failed to play music: {}", e))?;

        // Fade in
        let mut handle = handle;
        handle.set_volume(
            linear_volume(volume * self.master_volume),
            Tween {
                duration: std::time::Duration::from_secs_f32(fade_in_secs),
                ..Default::default()
            },
        );

        self.music = Some(handle);
        Ok(())
    }

    /// Stop a specific sound.
    pub fn stop_sound(&mut self, id: &str, fade_out_secs: f32) {
        self.scheduled.retain(|sound| sound.id != id);
        if let Some(mut handle) = self.sounds.remove(id) {
            handle.stop(Tween {
                duration: std::time::Duration::from_secs_f32(fade_out_secs),
                ..Default::default()
            });
        }
    }

    /// Stop music.
    pub fn stop_music(&mut self, fade_out_secs: f32) {
        if let Some(held) = &mut self.fast_forward {
            *held = None;
        }
        if let Some(mut music) = self.music.take() {
            music.stop(Tween {
                duration: std::time::Duration::from_secs_f32(fade_out_secs),
                ..Default::default()
            });
        }
        self.silent_music_playing = false;
        self.silent_music_position = 0.0;
    }

    /// Set master volume (0.0 to 1.0).
    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = volume.clamp(0.0, 1.0);
    }

    /// Calculate spatial volume based on distance.
    pub fn spatial_volume(&self, source_pos: Vec3, max_distance: f32, base_volume: f32) -> f32 {
        let dist = self.listener_pos.distance(source_pos);
        if dist >= max_distance {
            0.0
        } else {
            let attenuation = 1.0 - (dist / max_distance);
            base_volume * attenuation * attenuation * self.master_volume
        }
    }

    /// Clean up finished sounds.
    pub fn cleanup(&mut self) {
        self.sounds
            .retain(|_, handle| handle.state() != PlaybackState::Stopped);
    }
}

impl Default for AudioSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl crate::scripting::AudioBackend for AudioSystem {
    fn play_sfx(
        &mut self,
        id: &str,
        project_root: &Path,
        path: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
    ) -> Result<(), String> {
        AudioSystem::play_sfx(self, id, project_root, path, volume, pitch, pan)
    }

    fn play_music(
        &mut self,
        project_root: &Path,
        path: &str,
        volume: f32,
        fade_in_secs: f32,
    ) -> Result<(), String> {
        AudioSystem::play_music(self, project_root, path, volume, fade_in_secs)
    }

    fn stop_sound(&mut self, id: &str, fade_out_secs: f32) {
        AudioSystem::stop_sound(self, id, fade_out_secs);
    }

    fn stop_music(&mut self, fade_out_secs: f32) {
        AudioSystem::stop_music(self, fade_out_secs);
    }

    fn music_position(&self) -> f32 {
        AudioSystem::music_position(self)
    }

    fn game_time(&self) -> f32 {
        AudioSystem::game_time(self)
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
        AudioSystem::schedule_sfx(self, id, project_root, path, volume, pitch, pan, at)
    }

    fn advance(&mut self, dt: f32) {
        AudioSystem::advance(self, dt);
    }
}

/// Game scripts specify linear amplitudes; Kira 0.12 expects decibels.
fn linear_volume(amplitude: f32) -> Decibels {
    if !amplitude.is_finite() || amplitude <= 0.0 {
        Decibels::SILENCE
    } else {
        Decibels(20.0 * amplitude.log10())
    }
}

/// Decode a sound file. Reads the bytes first because kira's `from_file`
/// does not exist in the browser build.
fn load_sound(path: &std::path::Path) -> Result<StaticSoundData, String> {
    let bytes = naive_core::files::read(path).map_err(|e| e.to_string())?;
    StaticSoundData::from_cursor(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_upgrade_preserves_linear_amplitude() {
        assert_eq!(linear_volume(0.0), Decibels::SILENCE);
        assert_eq!(linear_volume(1.0), Decibels::IDENTITY);
        assert!((linear_volume(0.5).as_amplitude() - 0.5).abs() < 0.00001);
    }

    #[test]
    fn fast_forward_holds_the_last_music_asked_for() {
        let mut audio = AudioSystem::silent();
        audio.set_fast_forward(true);
        let root = Path::new(".");
        audio
            .play_sfx("hit", root, "missing.wav", 1.0, 1.0, 0.0)
            .unwrap();
        audio.play_music(root, "a.ogg", 0.5, 1.0).unwrap();
        audio.play_music(root, "b.ogg", 0.7, 1.0).unwrap();
        let held = audio.fast_forward.as_ref().unwrap().as_ref().unwrap();
        assert_eq!((held.path.as_str(), held.volume), ("b.ogg", 0.7));
        audio.stop_music(0.0);
        assert!(audio.fast_forward.as_ref().unwrap().is_none());
        audio.play_music(root, "c.ogg", 0.4, 1.0).unwrap();
        // Silent: the held track "starts" without a device; nothing is held.
        audio.set_fast_forward(false);
        assert!(audio.fast_forward.is_none());
    }

    #[test]
    fn test_audio_system_creation() {
        // Audio might fail in test environment (no audio device), that's OK
        let audio = AudioSystem::new();
        assert_eq!(audio.master_volume, 1.0);
    }

    #[test]
    fn test_spatial_volume() {
        let audio = AudioSystem::new();
        // At position, full volume
        let vol = audio.spatial_volume(Vec3::ZERO, 10.0, 1.0);
        assert!((vol - 1.0).abs() < 0.01);

        // At max distance, zero volume
        let vol = audio.spatial_volume(Vec3::new(10.0, 0.0, 0.0), 10.0, 1.0);
        assert!((vol - 0.0).abs() < 0.01);

        // Half distance
        let vol = audio.spatial_volume(Vec3::new(5.0, 0.0, 0.0), 10.0, 1.0);
        assert!(vol > 0.0 && vol < 1.0);
    }

    #[test]
    fn silent_backend_records_pitch_pan_and_advances_music_position() {
        let mut audio = AudioSystem::silent();
        let root = Path::new(".");
        audio
            .play_sfx("hit", root, "missing.wav", 1.0, 1.5, -0.25)
            .unwrap();
        assert_eq!(audio.last_sfx, Some((1.5, -0.25)));
        audio.play_music(root, "missing.ogg", 0.5, 0.0).unwrap();
        assert_eq!(audio.music_position(), 0.0);
        audio.advance(0.25);
        assert!((audio.music_position() - 0.25).abs() < 0.0001);
        audio.stop_music(0.0);
        assert_eq!(audio.music_position(), 0.0);
    }

    #[test]
    fn scheduled_sfx_starts_when_game_time_reaches_its_mark() {
        let mut audio = AudioSystem::silent();
        let root = Path::new(".");
        audio
            .schedule_sfx("later", root, "missing.wav", 0.8, 0.5, 1.0, 0.1)
            .unwrap();
        assert!(audio.last_sfx.is_none());
        audio.advance(0.05);
        assert!(audio.last_sfx.is_none());
        audio.advance(0.05);
        assert_eq!(audio.last_sfx, Some((0.5, 1.0)));
        assert!((audio.game_time() - 0.1).abs() < 0.0001);
    }
}
