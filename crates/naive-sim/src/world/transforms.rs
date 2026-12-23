//! Apply Lua transform writes, including those queued against a spawn.

use glam::Vec3;

use super::{SceneWorld, TransformUpdate};
use crate::components::Transform;
use crate::physics::{PhysicsBodyType, PhysicsWorld, RigidBody};

/// Move `id` to `position`, including its physics body when it has one.
pub fn apply_position(
    scene: &mut SceneWorld,
    physics: Option<&mut PhysicsWorld>,
    id: &str,
    position: Vec3,
) {
    let Some(&entity) = scene.entity_registry.get(id) else {
        return;
    };
    if let Ok(mut transform) = scene.world.get::<&mut Transform>(entity) {
        transform.position = position;
        transform.dirty = true;
    }
    let Some(physics) = physics else {
        return;
    };
    if let Ok(rb) = scene.world.get::<&RigidBody>(entity) {
        let rb_handle = rb.handle;
        let kinematic = rb.body_type == PhysicsBodyType::Kinematic;
        drop(rb);
        if let Some(body) = physics.rigid_body_set.get_mut(rb_handle) {
            let translation = crate::physics::to_rapier_vec(position);
            if kinematic {
                // Keep any rotation set_rotation queued this frame.
                let pose =
                    rapier3d::math::Pose::from_parts(translation, body.next_position().rotation);
                body.set_next_kinematic_position(pose);
            } else {
                body.set_translation(translation, true);
            }
        }
    }
}

/// Rotate `id` by Euler degrees `[pitch, yaw, roll]`.
pub fn apply_rotation(
    scene: &mut SceneWorld,
    physics: Option<&mut PhysicsWorld>,
    id: &str,
    euler_degrees: [f32; 3],
) {
    let Some(&entity) = scene.entity_registry.get(id) else {
        return;
    };
    let new_rot = crate::world::euler_degrees_to_quat(euler_degrees);
    if let Ok(mut transform) = scene.world.get::<&mut Transform>(entity) {
        transform.rotation = new_rot;
        transform.dirty = true;
    }
    let Some(physics) = physics else {
        return;
    };
    if let Ok(rb) = scene.world.get::<&RigidBody>(entity) {
        if rb.body_type == PhysicsBodyType::Kinematic {
            let rb_handle = rb.handle;
            drop(rb);
            if let Some(body) = physics.rigid_body_set.get_mut(rb_handle) {
                // Keep any position set_position queued this frame.
                let pose = rapier3d::math::Pose::from_parts(
                    body.next_position().translation,
                    crate::physics::to_rapier_rot(new_rot.normalize()),
                );
                body.set_next_kinematic_position(pose);
            }
        }
    }
}

/// Scale `id`. Physics colliders keep the size they spawned with.
pub fn apply_scale(scene: &mut SceneWorld, id: &str, scale: Vec3) {
    let Some(&entity) = scene.entity_registry.get(id) else {
        return;
    };
    if let Ok(mut transform) = scene.world.get::<&mut Transform>(entity) {
        transform.scale = scale;
        transform.dirty = true;
    }
}

/// Apply one queued transform if the entity is now in the world.
pub fn apply_transform_update(
    scene: &mut SceneWorld,
    physics: Option<&mut PhysicsWorld>,
    update: &TransformUpdate,
) {
    match update {
        TransformUpdate::Position { id, position } => {
            apply_position(scene, physics, id, Vec3::from(*position));
        }
        TransformUpdate::Rotation { id, euler_degrees } => {
            apply_rotation(scene, physics, id, *euler_degrees);
        }
        TransformUpdate::Scale { id, scale } => {
            apply_scale(scene, id, Vec3::from(*scale));
        }
    }
}

/// Apply transforms queued against entities that spawn later in the same frame.
pub fn apply_queued_transforms(
    scene: &mut SceneWorld,
    mut physics: Option<&mut PhysicsWorld>,
    updates: Vec<TransformUpdate>,
) {
    for update in updates {
        apply_transform_update(scene, physics.as_deref_mut(), &update);
    }
}
