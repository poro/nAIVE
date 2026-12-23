//! Headless coverage for the spawn, orientation, transform and swarm-damage
//! gaps in #128, #129, #132 and #138.

use super::*;
use crate::components::{Player, Transform};
use crate::physics::RigidBody;

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("naive-engine-gap-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn write(&self, path: &str, contents: &str) {
        std::fs::write(self.0.join(path), contents).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn body_mass_and_ccd(runner: &TestRunner, id: &str) -> (f32, bool) {
    let world = runner.scene_world.borrow();
    let entity = world.entity_registry[id];
    let handle = world.world.get::<&RigidBody>(entity).unwrap().handle;
    drop(world);
    let physics = runner.physics_world.borrow();
    let body = &physics.rigid_body_set[handle];
    let collider = physics
        .collider_set
        .get(body.colliders()[0])
        .expect("spawned body keeps its collider");
    (collider.mass(), body.is_ccd_enabled())
}

#[test]
fn spawn_ex_applies_mass_and_ccd_from_string_or_table_rigid_body() {
    let project = Project::new();
    project.write(
        "scene.yaml",
        "name: Spawn physics\nsettings: {gravity: [0, 0, 0]}\nentities:\n  - id: actor\n    components:\n      script: {source: game.lua}\n",
    );
    project.write(
        "game.lua",
        r#"
function init()
    entity.spawn_ex({
        id = 'table_body',
        mesh = 'procedural:sphere',
        material = 'procedural:default',
        rigid_body = { type = 'dynamic', mass = 25, ccd = true },
        collider = { shape = 'sphere', radius = 0.4 },
    })
    entity.spawn_ex({
        id = 'string_body',
        mesh = 'procedural:sphere',
        material = 'procedural:default',
        rigid_body = 'dynamic',
        collider = { shape = 'sphere', radius = 0.4, mass = 3, ccd = true },
    })
    entity.spawn_ex({
        id = 'legacy',
        mesh = 'procedural:sphere',
        material = 'procedural:default',
        rigid_body = 'dynamic',
        collider = { shape = 'sphere', radius = 0.4 },
    })
end
"#,
    );

    let mut runner = TestRunner::new(&project.0);
    runner.load_scene("scene.yaml").unwrap();
    runner.step_frame();
    assert!(runner.take_errors().is_empty());

    let (mass, ccd) = body_mass_and_ccd(&runner, "table_body");
    assert!(
        (mass - 25.0).abs() < 1e-4,
        "table mass should be 25, got {mass}"
    );
    assert!(ccd, "table ccd should be enabled");

    let (mass, ccd) = body_mass_and_ccd(&runner, "string_body");
    assert!(
        (mass - 3.0).abs() < 1e-4,
        "collider mass with a type string should be 3, got {mass}"
    );
    assert!(ccd, "collider ccd with a type string should be enabled");

    let (mass, ccd) = body_mass_and_ccd(&runner, "legacy");
    assert!(
        (mass - 1.0).abs() < 1e-4,
        "default mass stays 1, got {mass}"
    );
    assert!(!ccd, "default ccd stays off");
}

#[test]
fn player_yaw_survives_physics_sync_and_camera_exposes_forward() {
    let project = Project::new();
    project.write(
        "scene.yaml",
        "name: Look\nsettings: {gravity: [0, 0, 0]}\nentities:\n  - id: player\n    components:\n      transform: {position: [0, 1, 0]}\n      camera: {fov: 70, role: main, mode: first_person}\n      character_controller: {height: 1.8, radius: 0.35}\n  - id: actor\n    components:\n      script: {source: game.lua}\n",
    );
    project.write("game.lua", "function update() end\n");

    let mut runner = TestRunner::new(&project.0);
    runner.load_scene("scene.yaml").unwrap();

    {
        let world = runner.scene_world.borrow();
        let player = world.entity_registry["player"];
        world.world.get::<&mut Player>(player).unwrap().yaw = 0.6;
        world.world.get::<&mut Player>(player).unwrap().pitch = -0.25;
        world.world.get::<&mut Transform>(player).unwrap().rotation =
            glam::Quat::from_rotation_y(0.6);
    }

    runner.step_frames(2);
    assert!(runner.take_errors().is_empty());

    let yaw_deg = {
        let world = runner.scene_world.borrow();
        let player = world.entity_registry["player"];
        let transform = world.world.get::<&Transform>(player).unwrap();
        let (yaw, _, _) = transform.rotation.to_euler(glam::EulerRot::YXZ);
        yaw.to_degrees()
    };
    assert!(
        (yaw_deg - 0.6_f32.to_degrees()).abs() < 0.5,
        "player yaw should stay at the look angle, got {yaw_deg}"
    );

    runner
        .script_runtime
        .lua
        .load(
            r#"
            local pitch, yaw = entity.get_rotation('player')
            assert(math.abs(yaw - 34.377) < 1.0, 'get_rotation yaw '..tostring(yaw))
            local fx, fy, fz = camera.forward()
            local look_pitch, look_yaw = camera.orientation()
            assert(math.abs(fy) > 0.1, 'pitched look should tip forward.y, got '..tostring(fy))
            assert(math.abs(look_yaw - yaw) < 1.0, 'camera yaw '..tostring(look_yaw)..' vs player '..tostring(yaw))
            assert(fx * fx + fy * fy + fz * fz > 0.9, 'forward should be a unit vector')
            "#,
        )
        .exec()
        .unwrap();
}

#[test]
fn transforms_queued_after_spawn_apply_in_the_same_frame() {
    let project = Project::new();
    project.write(
        "scene.yaml",
        "name: Spawn transforms\nentities:\n  - id: actor\n    components:\n      script: {source: game.lua}\n",
    );
    project.write(
        "game.lua",
        r#"
function init()
    entity.spawn('flag', 'procedural:cube', 'procedural:default', 0, 0, 0, 1, 1, 1)
    entity.set_position('flag', 4, 5, 6)
    entity.set_rotation('flag', 10, 90, 0)
    entity.set_scale('flag', 2, 3, 4)
end
"#,
    );

    let mut runner = TestRunner::new(&project.0);
    runner.load_scene("scene.yaml").unwrap();
    runner.step_frames(2);
    assert!(runner.take_errors().is_empty());

    let world = runner.scene_world.borrow();
    let flag = world.entity_registry["flag"];
    let transform = world.world.get::<&Transform>(flag).unwrap();
    assert_eq!(transform.position, glam::Vec3::new(4.0, 5.0, 6.0));
    assert_eq!(transform.scale, glam::Vec3::new(2.0, 3.0, 4.0));
    let (yaw, pitch, _) = transform.rotation.to_euler(glam::EulerRot::YXZ);
    assert!(
        (yaw.to_degrees() - 90.0).abs() < 0.5,
        "queued yaw should apply, got {}",
        yaw.to_degrees()
    );
    assert!(
        (pitch.to_degrees() - 10.0).abs() < 0.5,
        "queued pitch should apply, got {}",
        pitch.to_degrees()
    );
}

#[test]
fn swarm_damage_per_second_is_independent_of_frame_rate() {
    let project = Project::new();
    project.write(
        "scene.yaml",
        r#"
name: Swarm dps
settings: {gravity: [0, 0, 0]}
entities:
  - id: moths
    components:
      transform: {position: [0, 0.5, 0]}
      gpu_swarm:
        count: 20
        initial: 20
        scale: 1.0
        speed: 0.0
        acceleration: 1.0
        spacing: 1.1
        arrive_radius: 2.0
        field_size: 32
        health: 10
        seed: 1
  - id: actor
    components:
      script: {source: game.lua}
"#,
    );
    project.write(
        "game.lua",
        r#"
function update(dt)
    swarm.damage_sphere('moths', 0, 0.5, 0, 40, 10, true)
end
"#,
    );

    let hurt_after = |dt: f32, frames: u64| {
        let mut runner = TestRunner::new(&project.0);
        runner.delta_time = dt;
        runner.load_scene("scene.yaml").unwrap();
        runner.step_frames(frames + 2);
        assert!(runner.take_errors().is_empty());
        runner
    };

    // 10 damage per second for half a second leaves members alive (10 health).
    let slow = hurt_after(1.0 / 30.0, 15);
    let fast = hurt_after(1.0 / 60.0, 30);
    assert_eq!(slow.swarm_bus.borrow().alive("moths", 20, 20), 20);
    assert_eq!(fast.swarm_bus.borrow().alive("moths", 20, 20), 20);

    // The same half second of a lethal 30 dps kills them at either rate.
    project.write(
        "game.lua",
        r#"
function update(dt)
    swarm.damage_sphere('moths', 0, 0.5, 0, 40, 30, true)
end
"#,
    );
    let slow = hurt_after(1.0 / 30.0, 15);
    let fast = hurt_after(1.0 / 60.0, 30);
    assert_eq!(slow.swarm_bus.borrow().alive("moths", 20, 20), 0);
    assert_eq!(fast.swarm_bus.borrow().alive("moths", 20, 20), 0);

    // Flat damage stays a one-shot amount, independent of dt.
    project.write(
        "game.lua",
        r#"
function init()
    swarm.damage_sphere('moths', 0, 0.5, 0, 40, 4)
end
function update() end
"#,
    );
    let mut runner = TestRunner::new(&project.0);
    runner.delta_time = 1.0 / 30.0;
    runner.load_scene("scene.yaml").unwrap();
    runner.step_frames(2);
    assert_eq!(runner.swarm_bus.borrow().alive("moths", 20, 20), 20);
}
