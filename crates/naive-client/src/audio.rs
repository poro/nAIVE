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
    pub fn play_sfx(
        &mut self,
        id: &str,
        project_root: &Path,
        path: &str,
        volume: f32,
    ) -> Result<(), String> {
        if self.fast_forward.is_some() {
            return Ok(());
        }
        let manager = match &mut self.manager {
            Some(m) => m,
            None => return Ok(()), // Audio disabled
        };

        let full_path = crate::project_path::resolve(project_root, path)?;
        let sound_data = load_sound(&full_path)
            .map_err(|e| format!("Failed to load sound {:?}: {}", full_path, e))?;

        let handle = manager
            .play(sound_data.volume(linear_volume(volume * self.master_volume)))
            .map_err(|e| format!("Failed to play sound: {}", e))?;

        self.sounds.insert(id.to_string(), handle);
        Ok(())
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
        let manager = match &mut self.manager {
            Some(m) => m,
            None => return Ok(()),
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
    ) -> Result<(), String> {
        AudioSystem::play_sfx(self, id, project_root, path, volume)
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
        audio.play_sfx("hit", root, "missing.wav", 1.0).unwrap();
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
}
