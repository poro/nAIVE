use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug)]
pub enum SceneError {
    IoError(std::io::Error),
    ParseError(serde_norway::Error),
    InheritanceCycle(String),
    MissingParent(String),
    UnsupportedVersion(u32),
}

impl std::fmt::Display for SceneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IoError(e) => write!(f, "IO error: {}", e),
            Self::ParseError(e) => write!(f, "YAML parse error: {}", e),
            Self::InheritanceCycle(id) => {
                write!(f, "Inheritance cycle detected at entity '{}'", id)
            }
            Self::MissingParent(id) => write!(f, "Entity extends missing parent '{}'", id),
            Self::UnsupportedVersion(version) => write!(
                f,
                "Scene format version {} is not supported: this engine reads versions 1 to {}. \
                 Upgrade nAIVE to open it.",
                version, SCENE_FORMAT_VERSION
            ),
        }
    }
}

// --- Serde types matching PRD scene YAML schema ---

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SceneFile {
    /// Scene format version, written first in every saved scene. Files
    /// without one are version 1. See [`SCENE_FORMAT_VERSION`].
    #[serde(default = "default_scene_version")]
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub settings: SceneSettings,
    #[serde(default)]
    pub entities: Vec<EntityDef>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SceneSettings {
    #[serde(default = "default_ambient")]
    pub ambient_light: [f32; 3],
    #[serde(default)]
    pub fog: Option<FogSettings>,
    #[serde(default = "default_gravity")]
    pub gravity: [f32; 3],
    /// Sky behind the scene and the light it casts (image-based lighting).
    /// Without one the background is black and ambient light is minimal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sky: Option<SkyDef>,
}

impl Default for SceneSettings {
    fn default() -> Self {
        Self {
            ambient_light: default_ambient(),
            fog: None,
            gravity: default_gravity(),
            sky: None,
        }
    }
}

/// A sky: a gradient, or an equirectangular image from the project. It is
/// drawn behind the scene and lights it: diffuse light from the whole sky and
/// reflections blurred by each surface's roughness.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SkyDef {
    /// Colour straight up (gradient sky).
    #[serde(default = "default_sky_zenith")]
    pub zenith: [f32; 3],
    /// Colour at the horizon (gradient sky).
    #[serde(default = "default_sky_horizon")]
    pub horizon: [f32; 3],
    /// Colour below the horizon (gradient sky).
    #[serde(default = "default_sky_ground")]
    pub ground: [f32; 3],
    /// Brightness of the sky and of the light it casts.
    #[serde(default = "default_sky_intensity")]
    pub intensity: f32,
    /// An equirectangular (2:1) PNG or JPEG in the project to use instead of
    /// the gradient, e.g. `assets/sky/meadow.jpg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    /// Multiplies the sky colour after the gradient or image is sampled.
    #[serde(default = "default_white", skip_serializing_if = "is_white")]
    pub tint: [f32; 3],
}

impl Default for SkyDef {
    fn default() -> Self {
        Self {
            zenith: default_sky_zenith(),
            horizon: default_sky_horizon(),
            ground: default_sky_ground(),
            intensity: default_sky_intensity(),
            texture: None,
            tint: default_white(),
        }
    }
}

fn is_white(tint: &[f32; 3]) -> bool {
    *tint == [1.0, 1.0, 1.0]
}

fn default_sky_zenith() -> [f32; 3] {
    [0.16, 0.32, 0.62]
}
fn default_sky_horizon() -> [f32; 3] {
    [0.72, 0.78, 0.86]
}
fn default_sky_ground() -> [f32; 3] {
    [0.24, 0.22, 0.2]
}
fn default_sky_intensity() -> f32 {
    1.0
}

/// The scene format this engine reads and writes. Bump it, and teach the
/// loader to read the previous version, whenever a change to the schema would
/// make an older engine misread a newer file.
pub const SCENE_FORMAT_VERSION: u32 = 1;

fn default_scene_version() -> u32 {
    1
}

fn check_version(scene: &SceneFile) -> Result<(), SceneError> {
    if scene.version == 0 || scene.version > SCENE_FORMAT_VERSION {
        return Err(SceneError::UnsupportedVersion(scene.version));
    }
    Ok(())
}

fn default_ambient() -> [f32; 3] {
    [0.1, 0.1, 0.1]
}

fn default_gravity() -> [f32; 3] {
    [0.0, -9.81, 0.0]
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FogSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub color: [f32; 3],
    #[serde(default)]
    pub density: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EntityDef {
    pub id: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub extends: Option<String>,
    #[serde(default)]
    pub components: ComponentMap,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ComponentMap {
    #[serde(default)]
    pub transform: Option<TransformDef>,
    #[serde(default)]
    pub mesh_renderer: Option<MeshRendererDef>,
    #[serde(default)]
    pub camera: Option<CameraDef>,
    #[serde(default)]
    pub point_light: Option<PointLightDef>,
    #[serde(default)]
    pub directional_light: Option<DirectionalLightDef>,
    #[serde(default)]
    pub gaussian_splat: Option<GaussianSplatDef>,
    #[serde(default)]
    pub rigid_body: Option<RigidBodyDef>,
    #[serde(default)]
    pub collider: Option<ColliderDef>,
    #[serde(default)]
    pub character_controller: Option<CharacterControllerDef>,
    #[serde(default)]
    pub script: Option<ScriptDef>,
    #[serde(default)]
    pub health: Option<HealthDef>,
    #[serde(default)]
    pub collision_damage: Option<CollisionDamageDef>,
    #[serde(default)]
    pub particle_emitter: Option<ParticleEmitterDef>,
    #[serde(default)]
    pub animator: Option<AnimatorDef>,
    #[serde(default)]
    pub gpu_swarm: Option<GpuSwarmDef>,
    /// Absorbs unknown component types for forward compatibility.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_norway::Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TransformDef {
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation: [f32; 3],
    #[serde(default = "default_scale")]
    pub scale: [f32; 3],
}

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MeshRendererDef {
    pub mesh: String,
    pub material: String,
    #[serde(default = "default_true")]
    pub cast_shadows: bool,
    #[serde(default = "default_true")]
    pub receive_shadows: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CameraDef {
    #[serde(default = "default_fov")]
    pub fov: f32,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default = "default_camera_mode")]
    pub mode: String,
    #[serde(default = "default_camera_distance")]
    pub distance: f32,
    #[serde(default = "default_camera_height_offset")]
    pub height_offset: f32,
    #[serde(default)]
    pub pitch_limits: Option<[f32; 2]>,
}

fn default_fov() -> f32 {
    75.0
}
fn default_near() -> f32 {
    0.1
}
fn default_far() -> f32 {
    100.0
}
fn default_role() -> String {
    "main".to_string()
}
fn default_camera_mode() -> String {
    "first_person".to_string()
}
fn default_camera_distance() -> f32 {
    4.0
}
fn default_camera_height_offset() -> f32 {
    1.5
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PointLightDef {
    #[serde(default = "default_white")]
    pub color: [f32; 3],
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    #[serde(default = "default_range")]
    pub range: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DirectionalLightDef {
    #[serde(default = "default_dir_direction")]
    pub direction: [f32; 3],
    #[serde(default = "default_white")]
    pub color: [f32; 3],
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    /// Shadows reach twice this far from the camera, and objects up to
    /// twice this far toward the light still cast them. Default 20.
    #[serde(default = "default_shadow_extent")]
    pub shadow_extent: f32,
}

fn default_dir_direction() -> [f32; 3] {
    [0.3, -1.0, 0.5]
}
fn default_shadow_extent() -> f32 {
    20.0
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GaussianSplatDef {
    pub source: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RigidBodyDef {
    #[serde(default = "default_body_type", alias = "type")]
    pub body_type: String,
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default)]
    pub ccd: bool,
}

fn default_body_type() -> String {
    "static".to_string()
}
fn default_mass() -> f32 {
    1.0
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ColliderDef {
    #[serde(default = "default_collider_shape")]
    pub shape: String,
    #[serde(default = "default_half_extents")]
    pub half_extents: Option<[f32; 3]>,
    #[serde(default)]
    pub radius: Option<f32>,
    #[serde(default)]
    pub half_height: Option<f32>,
    #[serde(default)]
    pub is_trigger: bool,
    #[serde(default)]
    pub restitution: f32,
    #[serde(default = "default_friction")]
    pub friction: f32,
}

fn default_friction() -> f32 {
    0.5
}

fn default_collider_shape() -> String {
    "box".to_string()
}
fn default_half_extents() -> Option<[f32; 3]> {
    Some([0.5, 0.5, 0.5])
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CharacterControllerDef {
    #[serde(default = "default_move_speed")]
    pub move_speed: f32,
    #[serde(default = "default_sprint_multiplier")]
    pub sprint_multiplier: f32,
    #[serde(default = "default_jump_impulse")]
    pub jump_impulse: f32,
    #[serde(default = "default_step_height")]
    pub step_height: f32,
    #[serde(default = "default_player_height")]
    pub height: f32,
    #[serde(default = "default_player_radius")]
    pub radius: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HealthDef {
    pub max: f32,
    #[serde(default)]
    pub current: Option<f32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CollisionDamageDef {
    pub damage: f32,
    #[serde(default)]
    pub destroy_on_hit: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ScriptDef {
    pub source: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ParticleEmitterDef {
    #[serde(default = "default_max_particles")]
    pub max_particles: u32,
    #[serde(default = "default_spawn_rate")]
    pub spawn_rate: f32,
    #[serde(default = "default_lifetime")]
    pub lifetime: [f32; 2],
    #[serde(default = "default_initial_speed")]
    pub initial_speed: [f32; 2],
    #[serde(default = "default_emitter_direction")]
    pub direction: [f32; 3],
    #[serde(default = "default_spread")]
    pub spread: f32,
    #[serde(default = "default_particle_size")]
    pub size: [f32; 2],
    #[serde(default = "default_color_white")]
    pub color_start: [f32; 4],
    #[serde(default = "default_color_transparent")]
    pub color_end: [f32; 4],
    #[serde(default)]
    pub gravity_scale: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Animator component: enables skeletal animation on a skinned mesh.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AnimatorDef {
    /// Initial animation state (e.g. "idle", "walk").
    #[serde(default = "default_anim_state")]
    pub state: String,
    /// Playback speed multiplier.
    #[serde(default = "default_anim_speed")]
    pub speed: f32,
    /// Whether to loop the animation.
    #[serde(default = "default_true")]
    pub looping: bool,
}

/// A swarm: many members simulated and drawn on the GPU. The entity carrying
/// it is the swarm; its members exist only in GPU buffers and are not
/// addressable from scripts.
///
/// Members spawn in a disc of `spawn_radius` around the entity and move on
/// the horizontal plane at the entity's height, inside a square of side
/// `field_size` centred where the swarm spawned. They follow a flow field
/// toward the target around static colliders that cross their plane, and
/// push apart from members closer than `spacing`. The target is the entity
/// named by `target_entity`, or the swarm entity itself.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GpuSwarmDef {
    pub count: u32,
    #[serde(default = "default_swarm_mesh")]
    pub mesh: String,
    #[serde(default = "default_swarm_material")]
    pub material: String,
    /// Uniform scale of each member.
    #[serde(default = "default_one")]
    pub scale: f32,
    /// Top speed in metres per second.
    #[serde(default = "default_swarm_speed")]
    pub speed: f32,
    /// How quickly a member's velocity turns toward the one it wants, per second.
    #[serde(default = "default_swarm_acceleration")]
    pub acceleration: f32,
    #[serde(default = "default_swarm_spawn_radius")]
    pub spawn_radius: f32,
    /// Distance members keep from each other.
    #[serde(default = "default_one")]
    pub spacing: f32,
    /// How hard members push apart, relative to their top speed.
    #[serde(default = "default_swarm_separation")]
    pub separation: f32,
    /// Members slow down inside this distance of the target.
    #[serde(default = "default_swarm_arrive_radius")]
    pub arrive_radius: f32,
    /// Side of the square the swarm moves and finds paths in, in metres.
    #[serde(default = "default_swarm_field_size")]
    pub field_size: f32,
    #[serde(default)]
    pub target_entity: Option<String>,
    /// Seed for spawn positions and per-member speed variation.
    #[serde(default)]
    pub seed: u32,
    /// Members alive when the scene starts; the rest of `count` waits for
    /// `swarm.spawn`. Default: all of them.
    #[serde(default)]
    pub initial: Option<u32>,
    /// Health each member spawns with.
    #[serde(default = "default_swarm_health")]
    pub health: f32,
    /// Damage one member's attack deals to the target entity. Zero (the
    /// default) means members never attack.
    #[serde(default)]
    pub attack_damage: f32,
    /// Attacking members hit the target within this horizontal distance,
    /// and stop just short of it instead of walking into it.
    #[serde(default = "default_swarm_attack_range")]
    pub attack_range: f32,
    /// Seconds between one member's attacks.
    #[serde(default = "default_one")]
    pub attack_interval: f32,
}

impl GpuSwarmDef {
    /// Members alive at the start, at most `count`.
    pub fn initial_count(&self) -> u32 {
        self.initial.unwrap_or(self.count).min(self.count)
    }
}

fn default_swarm_mesh() -> String {
    "procedural:cube".to_string()
}
fn default_swarm_material() -> String {
    "procedural:default".to_string()
}
fn default_one() -> f32 {
    1.0
}
fn default_swarm_speed() -> f32 {
    4.0
}
fn default_swarm_acceleration() -> f32 {
    3.0
}
fn default_swarm_spawn_radius() -> f32 {
    20.0
}
fn default_swarm_arrive_radius() -> f32 {
    2.0
}
fn default_swarm_separation() -> f32 {
    3.0
}
fn default_swarm_field_size() -> f32 {
    256.0
}
fn default_swarm_health() -> f32 {
    10.0
}
fn default_swarm_attack_range() -> f32 {
    1.5
}

fn default_anim_state() -> String {
    "idle".to_string()
}
fn default_anim_speed() -> f32 {
    1.0
}

fn default_max_particles() -> u32 {
    100
}
fn default_spawn_rate() -> f32 {
    10.0
}
fn default_lifetime() -> [f32; 2] {
    [0.5, 1.5]
}
fn default_initial_speed() -> [f32; 2] {
    [1.0, 3.0]
}
fn default_emitter_direction() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}
fn default_spread() -> f32 {
    30.0
}
fn default_particle_size() -> [f32; 2] {
    [0.2, 0.05]
}
fn default_color_white() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}
fn default_color_transparent() -> [f32; 4] {
    [1.0, 1.0, 1.0, 0.0]
}

fn default_move_speed() -> f32 {
    5.0
}
fn default_sprint_multiplier() -> f32 {
    1.8
}
fn default_jump_impulse() -> f32 {
    7.0
}
fn default_step_height() -> f32 {
    0.3
}
fn default_player_height() -> f32 {
    1.8
}
fn default_player_radius() -> f32 {
    0.3
}

fn default_white() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_intensity() -> f32 {
    1.0
}
fn default_range() -> f32 {
    10.0
}

/// Load and parse a scene YAML file, resolving entity inheritance.
/// Parse a scene from a YAML string.
pub fn parse_scene(yaml: &str) -> Result<SceneFile, String> {
    let mut scene: SceneFile =
        serde_norway::from_str(yaml).map_err(|e| format!("YAML parse error: {}", e))?;
    check_version(&scene).map_err(|e| e.to_string())?;
    scene.entities = resolve_inheritance(&scene.entities).map_err(|e| format!("{}", e))?;
    Ok(scene)
}

pub fn load_scene(path: &Path) -> Result<SceneFile, SceneError> {
    let contents = crate::files::read_to_string(path).map_err(SceneError::IoError)?;
    let mut scene: SceneFile = serde_norway::from_str(&contents).map_err(SceneError::ParseError)?;
    check_version(&scene)?;
    scene.entities = resolve_inheritance(&scene.entities)?;
    Ok(scene)
}

/// Resolve `extends` references: merge parent components into child.
/// Child fields override parent fields.
fn resolve_inheritance(entities: &[EntityDef]) -> Result<Vec<EntityDef>, SceneError> {
    let entity_map: HashMap<&str, &EntityDef> =
        entities.iter().map(|e| (e.id.as_str(), e)).collect();

    let mut resolved = Vec::with_capacity(entities.len());

    for entity in entities {
        if let Some(parent_id) = &entity.extends {
            let parent = entity_map
                .get(parent_id.as_str())
                .ok_or_else(|| SceneError::MissingParent(parent_id.clone()))?;

            // Detect simple self-reference cycle
            if parent.id == entity.id {
                return Err(SceneError::InheritanceCycle(entity.id.clone()));
            }

            let merged = merge_entity(parent, entity);
            resolved.push(merged);
        } else {
            resolved.push(entity.clone());
        }
    }

    Ok(resolved)
}

/// Merge parent entity components into child. Child fields win.
fn merge_entity(parent: &EntityDef, child: &EntityDef) -> EntityDef {
    let mut merged = child.clone();
    merged.extends = None; // resolved

    // Merge components: if child has a component, use it; otherwise inherit from parent
    if merged.components.transform.is_none() {
        merged.components.transform = parent.components.transform.clone();
    }
    if merged.components.mesh_renderer.is_none() {
        merged.components.mesh_renderer = parent.components.mesh_renderer.clone();
    }
    if merged.components.camera.is_none() {
        merged.components.camera = parent.components.camera.clone();
    }
    if merged.components.point_light.is_none() {
        merged.components.point_light = parent.components.point_light.clone();
    }
    if merged.components.directional_light.is_none() {
        merged.components.directional_light = parent.components.directional_light.clone();
    }
    if merged.components.gaussian_splat.is_none() {
        merged.components.gaussian_splat = parent.components.gaussian_splat.clone();
    }
    if merged.components.rigid_body.is_none() {
        merged.components.rigid_body = parent.components.rigid_body.clone();
    }
    if merged.components.collider.is_none() {
        merged.components.collider = parent.components.collider.clone();
    }
    if merged.components.character_controller.is_none() {
        merged.components.character_controller = parent.components.character_controller.clone();
    }
    if merged.components.script.is_none() {
        merged.components.script = parent.components.script.clone();
    }
    if merged.components.health.is_none() {
        merged.components.health = parent.components.health.clone();
    }
    if merged.components.collision_damage.is_none() {
        merged.components.collision_damage = parent.components.collision_damage.clone();
    }
    if merged.components.particle_emitter.is_none() {
        merged.components.particle_emitter = parent.components.particle_emitter.clone();
    }
    if merged.components.gpu_swarm.is_none() {
        merged.components.gpu_swarm = parent.components.gpu_swarm.clone();
    }

    // Merge extra components from parent that child doesn't have
    for (key, value) in &parent.components.extra {
        merged
            .components
            .extra
            .entry(key.clone())
            .or_insert_with(|| value.clone());
    }

    // Merge tags
    if merged.tags.is_empty() {
        merged.tags = parent.tags.clone();
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_settings_defaults_match_omitted_empty_and_partial_yaml() {
        let defaults = SceneSettings::default();
        for yaml in [
            "name: omitted\n",
            "name: empty\nsettings: {}\n",
            "name: partial\nsettings: {fog: {enabled: true}}\n",
        ] {
            let settings = parse_scene(yaml).unwrap().settings;
            assert_eq!(settings.gravity, defaults.gravity, "{yaml}");
            assert_eq!(settings.ambient_light, defaults.ambient_light, "{yaml}");
            assert_eq!(settings.sky, defaults.sky, "{yaml}");
        }
        assert_eq!(defaults.gravity, [0.0, -9.81, 0.0]);
        assert_eq!(defaults.ambient_light, [0.1; 3]);
        assert!(defaults.fog.is_none());
        let partial = parse_scene(
            "name: explicit\nsettings: {gravity: [1, 2, 3], ambient_light: [0.4, 0.5, 0.6]}\n",
        )
        .unwrap();
        assert_eq!(partial.settings.gravity, [1.0, 2.0, 3.0]);
        assert_eq!(partial.settings.ambient_light, [0.4, 0.5, 0.6]);
    }

    #[test]
    fn scene_files_carry_a_format_version() {
        let unversioned = parse_scene("name: old\n").unwrap();
        assert_eq!(unversioned.version, 1);
        let saved = serde_norway::to_string(&unversioned).unwrap();
        assert!(saved.starts_with("version: 1\n"), "{saved}");
        let newer = format!("version: {}\nname: future\n", SCENE_FORMAT_VERSION + 1);
        let error = parse_scene(&newer).unwrap_err();
        assert!(error.contains("not supported"), "{error}");
        assert!(parse_scene("version: 0\nname: bad\n").is_err());
    }

    #[test]
    fn test_parse_scene() {
        let yaml = r#"
name: "Test Scene"
settings:
  ambient_light: [0.2, 0.2, 0.25]
entities:
  - id: main_camera
    components:
      transform:
        position: [0, 2, -5]
      camera:
        fov: 75
        role: main
  - id: cube_01
    components:
      transform:
        position: [0, 0, 0]
      mesh_renderer:
        mesh: assets/meshes/cube.gltf
        material: assets/materials/default.yaml
  - id: sun_light
    components:
      transform:
        position: [5, 10, -3]
      point_light:
        color: [1.0, 0.95, 0.9]
        intensity: 10.0
        range: 50.0
"#;
        let scene: SceneFile = serde_norway::from_str(yaml).unwrap();
        assert_eq!(scene.name, "Test Scene");
        assert_eq!(scene.entities.len(), 3);
        assert!(scene.entities[0].components.camera.is_some());
        assert!(scene.entities[1].components.mesh_renderer.is_some());
        assert!(scene.entities[2].components.point_light.is_some());
    }

    #[test]
    fn test_inheritance() {
        let yaml = r#"
name: "Inheritance Test"
entities:
  - id: torch_base
    components:
      transform:
        position: [0, 0, 0]
      mesh_renderer:
        mesh: assets/meshes/torch.gltf
        material: assets/materials/default.yaml
      point_light:
        color: [1.0, 0.7, 0.3]
        intensity: 8.0
        range: 6.0
  - id: torch_02
    extends: torch_base
    components:
      transform:
        position: [3, 0, 0]
"#;
        let scene: SceneFile = serde_norway::from_str(yaml).unwrap();
        let resolved = resolve_inheritance(&scene.entities).unwrap();

        assert_eq!(resolved.len(), 2);
        // torch_02 should inherit mesh_renderer and point_light from torch_base
        let torch_02 = &resolved[1];
        assert!(torch_02.components.mesh_renderer.is_some());
        assert!(torch_02.components.point_light.is_some());
        // But have its own position
        assert_eq!(
            torch_02.components.transform.as_ref().unwrap().position,
            [3.0, 0.0, 0.0]
        );
    }

    #[test]
    fn test_unknown_components_ignored() {
        let yaml = r#"
name: "Forward Compat"
entities:
  - id: player
    components:
      transform:
        position: [0, 0, 0]
      rigid_body:
        type: dynamic
        mass: 70.0
      script:
        source: logic/player.lua
"#;
        let scene: SceneFile = serde_norway::from_str(yaml).unwrap();
        assert_eq!(scene.entities.len(), 1);
        assert!(scene.entities[0].components.transform.is_some());
        // rigid_body and script are now recognized components
        assert!(scene.entities[0].components.rigid_body.is_some());
        assert!(scene.entities[0].components.script.is_some());
    }
}
