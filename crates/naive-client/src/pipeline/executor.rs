use std::collections::HashMap;

use crate::camera::CameraState;
use crate::components::{
    Animator, DirectionalLight, GaussianSplat, Hidden, MaterialOverride, MeshHandle, MeshRenderer,
    PointLight, Transform,
};
use crate::gpu_timer::GpuTimer;
use crate::material::MaterialCache;
use crate::mesh::MeshCache;
use crate::renderer::{DrawUniformPool, DrawUniforms, GpuState, DRAW_UNIFORM_SIZE};
use crate::splat::SplatCache;
use crate::swarm::SwarmDraw;
use crate::texture_cache::TextureHandle;
use crate::world::SceneWorld;

use super::resource::{
    LightingUniforms, PassType, PointLightUniform, ShadowUniforms, MAX_LIGHTS,
    SHADOW_UNIFORM_STRIDE,
};
use super::shader_source::FullscreenRole;
use super::{CompiledPass, CompiledPipeline, RenderDebugState};

// ---------------------------------------------------------------------------
// Pipeline executor
// ---------------------------------------------------------------------------

/// Execute the compiled pipeline for one frame.
#[allow(clippy::too_many_arguments)]
pub fn execute_pipeline(
    gpu: &GpuState,
    compiled: &CompiledPipeline,
    scene_world: &SceneWorld,
    camera_state: &CameraState,
    draw_pool: &DrawUniformPool,
    mesh_cache: &MeshCache,
    material_cache: &MaterialCache,
    splat_cache: &SplatCache,
    debug: &RenderDebugState,
    texture_resources: Option<&crate::mesh::TextureResources>,
    bone_palettes: &HashMap<hecs::Entity, crate::anim_system::BoneMatrixPalette>,
    texture_cache: Option<&crate::texture_cache::TextureCache>,
    swarms: &[SwarmDraw],
    particles: Option<&crate::particles::ParticleRenderer>,
) {
    let output = match gpu.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
        wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
            gpu.surface.configure(&gpu.device, &gpu.config);
            return;
        }
        // Minimized, hidden or slow to present: skip this frame.
        wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return,
        wgpu::CurrentSurfaceTexture::Validation => {
            tracing::error!("Surface validation error while acquiring a frame");
            return;
        }
    };

    let swapchain_view = gpu.surface_view(&output);

    let encoder = execute_pipeline_to_view(
        gpu,
        compiled,
        scene_world,
        camera_state,
        draw_pool,
        mesh_cache,
        material_cache,
        splat_cache,
        &swapchain_view,
        debug,
        texture_resources,
        bone_palettes,
        texture_cache,
        swarms,
        particles,
        None,
    );

    gpu.queue.submit(std::iter::once(encoder.finish()));
    gpu.queue.present(output);
}

/// Execute the compiled multi-pass pipeline, returning the encoder for further passes.
#[allow(clippy::too_many_arguments)]
pub fn execute_pipeline_to_view(
    gpu: &GpuState,
    compiled: &CompiledPipeline,
    scene_world: &SceneWorld,
    camera_state: &CameraState,
    draw_pool: &DrawUniformPool,
    mesh_cache: &MeshCache,
    material_cache: &MaterialCache,
    splat_cache: &SplatCache,
    swapchain_view: &wgpu::TextureView,
    debug: &RenderDebugState,
    texture_resources: Option<&crate::mesh::TextureResources>,
    bone_palettes: &HashMap<hecs::Entity, crate::anim_system::BoneMatrixPalette>,
    texture_cache: Option<&crate::texture_cache::TextureCache>,
    swarms: &[SwarmDraw],
    particles: Option<&crate::particles::ParticleRenderer>,
    timer: Option<&GpuTimer>,
) -> wgpu::CommandEncoder {
    // Per-entity draw data for both mesh passes, uploaded once in batch order.
    let frustum = debug.frustum_culling.then(|| {
        crate::culling::Frustum::from_view_projection(&glam::Mat4::from_cols_array_2d(
            &camera_state.uniform.view_projection,
        ))
    });
    let draws = collect_draws(
        scene_world,
        mesh_cache,
        material_cache,
        debug,
        bone_palettes,
        draw_pool.capacity,
        frustum.as_ref(),
    );
    upload_draws(gpu, draw_pool, &draws);
    upload_skin_palette(gpu, compiled, draws.skin_palette);

    // Upload light uniforms (point lights + directional light)
    let mut light_data = LightingUniforms::default();
    if let Some(scene) = scene_world.current_scene.as_ref() {
        light_data.ambient = scene.settings.ambient_light;
    }
    if debug.point_lights_enabled {
        for (_entity, (transform, light)) in scene_world
            .world
            .query::<(hecs::Entity, (&Transform, &PointLight))>()
            .iter()
        {
            if (light_data.light_count as usize) < MAX_LIGHTS {
                let idx = light_data.light_count as usize;
                let base_intensity = if debug.torch_flicker_enabled {
                    light.intensity
                } else {
                    1.5 // base_intensity, ignoring flicker script
                };
                light_data.lights[idx] = PointLightUniform {
                    position: transform.position.to_array(),
                    range: light.range,
                    color: light.color.to_array(),
                    intensity: base_intensity * debug.light_intensity_mult,
                };
                light_data.light_count += 1;
            }
        }
    }

    // The directional light and its shadow cascades, fitted to this camera.
    let mut cascades = None;
    // Only one directional light is supported, so take the first.
    if let Some((_entity, dir_light)) = scene_world
        .world
        .query::<(hecs::Entity, &DirectionalLight)>()
        .iter()
        .next()
    {
        light_data.has_directional = 1;
        light_data.dir_light_direction = dir_light.direction.to_array();
        light_data.dir_light_intensity = dir_light.intensity;
        light_data.dir_light_color = dir_light.color.to_array();

        let camera = &camera_state.uniform;
        let fitted = crate::shadows::fit_cascades(
            glam::Mat4::from_cols_array_2d(&camera.inv_view_projection),
            camera.near_plane,
            camera.far_plane,
            dir_light.direction,
            dir_light.shadow_extent,
            shadow_tile_resolution(compiled),
        );
        for (slot, vp) in light_data
            .cascade_vp
            .iter_mut()
            .zip(fitted.view_projections)
        {
            *slot = vp.to_cols_array_2d();
        }
        light_data.cascade_splits = fitted.splits;
        light_data.cascade_bias = fitted.depth_biases;
        cascades = Some(fitted);
    }

    // Debug: inject a directional light for ambient override
    if debug.ambient_override > 0.0 && light_data.has_directional == 0 {
        light_data.has_directional = 1;
        light_data.dir_light_direction = [0.0, -1.0, 0.0]; // straight down
        light_data.dir_light_intensity = debug.ambient_override;
        light_data.dir_light_color = [1.0, 1.0, 1.0];
    }

    let environment = &compiled.environment;
    light_data.sky = [
        if environment.enabled() { 1.0 } else { 0.0 },
        environment.intensity,
        environment.max_lod,
        0.0,
    ];
    light_data.sky_irradiance = environment.irradiance;

    gpu.queue.write_buffer(
        &compiled.light_buffer,
        0,
        bytemuck::cast_slice(&[light_data]),
    );

    // Each cascade's shadow camera, in its own slot of the shadow uniforms.
    if let (Some(shadow_buf), Some(cascades)) = (&compiled.shadow_uniform_buffer, &cascades) {
        for (i, vp) in cascades.view_projections.iter().enumerate() {
            let shadow_data = ShadowUniforms {
                light_view_projection: vp.to_cols_array_2d(),
            };
            gpu.queue.write_buffer(
                shadow_buf,
                i as u64 * SHADOW_UNIFORM_STRIDE,
                bytemuck::cast_slice(&[shadow_data]),
            );
        }
    }

    // Create command encoder
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Pipeline Render Encoder"),
        });

    // Execute passes in topological order (skip passes disabled by debug state)
    let mut particles_drawn = false;
    for &pass_idx in &compiled.pass_order {
        let pass = &compiled.passes[pass_idx];

        // Skip passes disabled via debug toggles
        if !debug.bloom_enabled
            && pass.pass_type == PassType::Fullscreen
            && pass.fullscreen_role() == FullscreenRole::Bloom
        {
            // Clear bloom buffer to black so tonemap reads zero bloom
            if let Some(resource) = compiled.resources.get("bloom_buffer") {
                let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom_clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &resource.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                // Drop immediately ends the pass
            }
            continue;
        }
        match pass.pass_type {
            PassType::Rasterize => {
                execute_rasterize_pass(
                    &mut encoder,
                    pass,
                    compiled,
                    camera_state,
                    draw_pool,
                    &draws,
                    swarms,
                    mesh_cache,
                    texture_resources,
                    texture_cache,
                    timer,
                );
            }
            PassType::Fullscreen => {
                execute_fullscreen_pass(
                    &mut encoder,
                    pass,
                    compiled,
                    camera_state,
                    swapchain_view,
                    timer,
                );
            }
            PassType::Splat => {
                execute_splat_pass(
                    &mut encoder,
                    pass,
                    compiled,
                    &gpu.device,
                    scene_world,
                    camera_state,
                    splat_cache,
                    timer,
                );
            }
            PassType::Shadow => {
                execute_shadow_pass(
                    &mut encoder,
                    pass,
                    compiled,
                    draw_pool,
                    &draws,
                    swarms,
                    mesh_cache,
                    timer,
                );
            }
            PassType::Compute => {
                // Not implemented yet
            }
        }

        // Particles go into the lit image right after the lighting pass, so
        // bloom and tonemapping treat them like the rest of the scene.
        if !particles_drawn
            && pass.pass_type == PassType::Fullscreen
            && pass.fullscreen_role() == FullscreenRole::Lighting
        {
            if let (Some(particles), Some(target)) = (particles, pass.color_targets.first()) {
                if let Some((view, format, size)) =
                    color_target(compiled, target, swapchain_view, gpu)
                {
                    let depth = matching_scene_depth(compiled, size);
                    particles.draw(&gpu.device, &mut encoder, (view, format), depth, timer);
                }
            }
            particles_drawn = true;
        }
    }

    // A pipeline with no built-in lighting pass: draw them over the result.
    if !particles_drawn {
        if let Some(particles) = particles {
            let size = (gpu.config.width, gpu.config.height);
            particles.draw(
                &gpu.device,
                &mut encoder,
                (swapchain_view, gpu.surface_view_format()),
                matching_scene_depth(compiled, size),
                timer,
            );
        }
    }

    encoder
}

/// A pass's colour target by name (a pipeline resource, or the swapchain),
/// with its format and size.
fn color_target<'a>(
    compiled: &'a CompiledPipeline,
    name: &str,
    swapchain_view: &'a wgpu::TextureView,
    gpu: &GpuState,
) -> Option<(&'a wgpu::TextureView, wgpu::TextureFormat, (u32, u32))> {
    if name == "swapchain" {
        let size = (gpu.config.width, gpu.config.height);
        return Some((swapchain_view, gpu.surface_view_format(), size));
    }
    compiled.resources.get(name).map(|resource| {
        let size = (resource.texture.width(), resource.texture.height());
        (&resource.view, resource.format, size)
    })
}

/// The scene's depth (the depth target of the first mesh pass that has
/// one), if it is the size of the colour target the particles draw into:
/// a depth attachment must match its colour attachment.
fn matching_scene_depth(
    compiled: &CompiledPipeline,
    size: (u32, u32),
) -> Option<(&wgpu::TextureView, wgpu::TextureFormat)> {
    compiled
        .pass_order
        .iter()
        .map(|&index| &compiled.passes[index])
        .filter(|pass| pass.pass_type == PassType::Rasterize)
        .find_map(|pass| pass.depth_target.as_ref())
        .and_then(|name| compiled.resources.get(name))
        .filter(|resource| (resource.texture.width(), resource.texture.height()) == size)
        .map(|resource| (&resource.view, resource.format))
}

/// The shadow map as a 2 by 2 grid of cascade tiles: (width, height) of the
/// whole map.
fn shadow_map_size(compiled: &CompiledPipeline) -> Option<(u32, u32)> {
    compiled
        .passes
        .iter()
        .filter(|pass| pass.pass_type == PassType::Shadow)
        .find_map(|pass| pass.depth_target.as_ref())
        .and_then(|name| compiled.resources.get(name))
        .map(|resource| (resource.texture.width(), resource.texture.height()))
}

/// Width in texels of one cascade's tile of the shadow map.
fn shadow_tile_resolution(compiled: &CompiledPipeline) -> u32 {
    shadow_map_size(compiled).map_or(1024, |(width, _)| (width / 2).max(1))
}

/// Entities that share a mesh and an albedo texture. Their draw data is
/// contiguous in the draw buffer, so one instanced draw covers them all.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct BatchKey {
    mesh: usize,
    albedo_texture: Option<usize>,
}

struct DrawBatch {
    key: BatchKey,
    /// Index of the batch's first entry in the draw buffer.
    first: u32,
    count: u32,
    /// How many of the batch's entries, from `first`, the camera can see.
    /// Those come first, so the rest of the batch is outside the view.
    visible: u32,
}

impl DrawBatch {
    fn mesh(&self) -> MeshHandle {
        MeshHandle(self.key.mesh)
    }

    /// Every entity in the batch: what the shadow pass draws, since an
    /// entity out of view can cast a shadow into it.
    fn instances(&self) -> std::ops::Range<u32> {
        self.first..self.first + self.count
    }

    /// The entities the camera can see: what the camera passes draw.
    fn visible_instances(&self) -> std::ops::Range<u32> {
        self.first..self.first + self.visible
    }
}

/// Everything the mesh passes draw in one frame.
struct FrameDraws<'a> {
    /// Draw data for each visible entity, in the order the world listed them.
    uniforms: Vec<DrawUniforms>,
    /// Indices into `uniforms` in draw-buffer order: grouped into batches, and
    /// in world order within a batch.
    order: Vec<u32>,
    batches: Vec<DrawBatch>,
    /// Entities outside the camera's view this frame.
    culled: usize,
    /// The bone palette every skinned entity is drawn with this frame.
    skin_palette: Option<&'a crate::anim_system::BoneMatrixPalette>,
}

/// Gather the draw data for every visible mesh entity and group the entities
/// into batches that share a mesh and an albedo texture.
fn collect_draws<'a>(
    scene_world: &SceneWorld,
    mesh_cache: &MeshCache,
    material_cache: &MaterialCache,
    debug: &RenderDebugState,
    bone_palettes: &'a HashMap<hecs::Entity, crate::anim_system::BoneMatrixPalette>,
    capacity: u32,
    frustum: Option<&crate::culling::Frustum>,
) -> FrameDraws<'a> {
    let mut uniforms = Vec::new();
    let mut keys = Vec::new();
    // Per entity: outside the camera's view.
    let mut outside = Vec::new();
    let mut skin_palette = None;

    let mut query = scene_world.world.query::<(
        hecs::Entity,
        (
            &Transform,
            &MeshRenderer,
            Option<&MaterialOverride>,
            Option<&Animator>,
            Option<&Hidden>,
        ),
    )>();
    for (entity, (transform, mesh_renderer, mat_override, animator, hidden)) in query.iter() {
        if hidden.is_some() {
            continue;
        }
        let material = material_cache.get(mesh_renderer.material_handle);
        let model_matrix = transform.world_matrix;
        let normal_matrix = model_matrix.inverse().transpose();

        // Apply runtime material overrides from Lua scripts
        let roughness = mat_override
            .and_then(|o| o.roughness)
            .unwrap_or(material.uniform.roughness);
        let metallic = mat_override
            .and_then(|o| o.metallic)
            .unwrap_or(material.uniform.metallic);
        let emission = if debug.emission_enabled {
            mat_override
                .and_then(|o| o.emission)
                .map(|e| [e[0], e[1], e[2], 0.0])
                .unwrap_or(material.uniform.emission)
        } else {
            [0.0; 4]
        };
        let base_color = mat_override
            .and_then(|o| o.base_color)
            .map(|c| [c[0], c[1], c[2], material.uniform.base_color[3]])
            .unwrap_or(material.uniform.base_color);

        let gpu_mesh = mesh_cache.get(mesh_renderer.mesh_handle);
        let has_texture =
            material.albedo_texture.is_some() || gpu_mesh.texture_bind_group.is_some();

        // Entities with skeletal animation. All of them read the one skin
        // buffer, so they share the palette of the last one found.
        let has_skin = animator.is_some();
        if has_skin {
            skin_palette = bone_palettes.get(&entity);
        }

        uniforms.push(DrawUniforms {
            model_matrix: model_matrix.to_cols_array_2d(),
            normal_matrix: normal_matrix.to_cols_array_2d(),
            base_color,
            roughness,
            metallic,
            has_texture: if has_texture { 1.0 } else { 0.0 },
            has_skin: if has_skin { 1.0 } else { 0.0 },
            emission,
            _padding: [0.0; 20],
        });
        keys.push(BatchKey {
            mesh: mesh_renderer.mesh_handle.0,
            albedo_texture: material.albedo_texture.map(|t| t.0),
        });
        // A skinned pose can reach outside the mesh's rest-pose bounds, so
        // skinned entities are always drawn.
        outside
            .push(!has_skin && frustum.is_some_and(|f| !f.sees(&gpu_mesh.bounds, &model_matrix)));
    }

    // A stable sort keeps world order inside each batch, so overlapping
    // surfaces resolve the same way every frame. Within a batch, entities in
    // view come first, so the camera passes can draw just those.
    let mut order: Vec<u32> = (0..uniforms.len() as u32).collect();
    order.sort_by_key(|&i| (keys[i as usize], outside[i as usize]));

    // The engine grows the draw buffer before rendering. If entities appeared
    // since then (a capture taken in the same frame as a spawn), draw what fits.
    if order.len() > capacity as usize {
        tracing::warn!(
            "{} mesh entities but room for {}; drawing {} this frame",
            order.len(),
            capacity,
            capacity
        );
        order.truncate(capacity as usize);
    }

    let mut batches: Vec<DrawBatch> = Vec::new();
    let mut culled = 0;
    for (slot, &i) in order.iter().enumerate() {
        let key = keys[i as usize];
        let visible = u32::from(!outside[i as usize]);
        culled += 1 - visible as usize;
        match batches.last_mut() {
            Some(batch) if batch.key == key => {
                batch.count += 1;
                batch.visible += visible;
            }
            _ => batches.push(DrawBatch {
                key,
                first: slot as u32,
                count: 1,
                visible,
            }),
        }
    }

    FrameDraws {
        uniforms,
        order,
        batches,
        culled,
        skin_palette,
    }
}

/// Write the frame's draw data into the draw buffer in batch order, in one
/// upload.
fn upload_draws(gpu: &GpuState, draw_pool: &DrawUniformPool, draws: &FrameDraws) {
    let Some(size) = wgpu::BufferSize::new(draws.order.len() as u64 * DRAW_UNIFORM_SIZE) else {
        return;
    };
    let Some(mut staging) = gpu.queue.write_buffer_with(&draw_pool.buffer, 0, size) else {
        return;
    };
    let stride = DRAW_UNIFORM_SIZE as usize;
    for (slot, &i) in draws.order.iter().enumerate() {
        staging
            .slice(slot * stride..(slot + 1) * stride)
            .copy_from_slice(bytemuck::bytes_of(&draws.uniforms[i as usize]));
    }
}

/// Execute a shadow depth pass (renders all geometry from light's perspective).
#[allow(clippy::too_many_arguments)]
fn execute_shadow_pass(
    encoder: &mut wgpu::CommandEncoder,
    pass: &CompiledPass,
    compiled: &CompiledPipeline,
    draw_pool: &DrawUniformPool,
    draws: &FrameDraws,
    swarms: &[SwarmDraw],
    mesh_cache: &MeshCache,
    timer: Option<&GpuTimer>,
) {
    let depth_view = pass
        .depth_target
        .as_ref()
        .and_then(|name| compiled.resources.get(name))
        .map(|r| &r.view)
        .expect("Shadow pass has no depth target");

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&pass.name),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(&pass.pipeline);
        // Group 2: bone matrices.
        if let Some(skin_bg) = &compiled.skin_bind_group {
            render_pass.set_bind_group(2, skin_bg, &[]);
        }
        let Some(shadow_bg) = &compiled.shadow_bind_group else {
            return;
        };
        let (width, height) = shadow_map_size(compiled).unwrap_or((1, 1));
        let (tile_w, tile_h) = ((width / 2).max(1), (height / 2).max(1));

        // Each cascade into its own quarter of the map, with its own camera.
        for cascade in 0..crate::shadows::CASCADES as u32 {
            let (x, y) = ((cascade % 2) * tile_w, (cascade / 2) * tile_h);
            render_pass.set_viewport(x as f32, y as f32, tile_w as f32, tile_h as f32, 0.0, 1.0);
            render_pass.set_scissor_rect(x, y, tile_w, tile_h);
            // Group 0: this cascade's light view-projection.
            let offset = (cascade as u64 * SHADOW_UNIFORM_STRIDE) as u32;
            render_pass.set_bind_group(0, shadow_bg, &[offset]);

            // Group 1: every entity's draw data. Out-of-view entities are
            // drawn too: they can cast shadows into the view.
            render_pass.set_bind_group(1, &draw_pool.storage_bind_group, &[]);
            for batch in &draws.batches {
                let gpu_mesh = mesh_cache.get(batch.mesh());
                render_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
                render_pass
                    .set_index_buffer(gpu_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..gpu_mesh.index_count, 0, batch.instances());
            }

            // Swarms: the same shader, reading each swarm's own draw data.
            for swarm in swarms {
                let gpu_mesh = mesh_cache.get(swarm.mesh);
                render_pass.set_bind_group(1, swarm.draws, &[]);
                render_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
                render_pass
                    .set_index_buffer(gpu_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..gpu_mesh.index_count, 0, 0..swarm.count);
            }
        }
    }
}

/// The albedo texture to bind for a draw: the material's texture, else the
/// mesh's own, else plain white.
fn albedo_bind_group<'a>(
    texture_resources: &'a crate::mesh::TextureResources,
    texture_cache: Option<&'a crate::texture_cache::TextureCache>,
    albedo_texture: Option<TextureHandle>,
    gpu_mesh: &'a crate::mesh::GpuMesh,
) -> &'a wgpu::BindGroup {
    if let (Some(albedo), Some(tc)) = (albedo_texture, texture_cache) {
        tc.get(albedo)
    } else if let Some(mesh_tex) = gpu_mesh.texture_bind_group.as_ref() {
        mesh_tex
    } else {
        &texture_resources.default_bind_group
    }
}

/// Upload the bone matrices for the frame, once.
///
/// Every draw reads the same skin buffer, and buffer writes all land before
/// the passes run, so there is one palette per frame: the one `collect_draws`
/// picked. The shaders only apply it to entities with an animator. With no
/// palette, upload the identity one, which turns skinning off.
fn upload_skin_palette(
    gpu: &GpuState,
    compiled: &CompiledPipeline,
    palette: Option<&crate::anim_system::BoneMatrixPalette>,
) {
    let Some(skin_buffer) = &compiled.skin_buffer else {
        return;
    };
    match palette {
        Some(palette) => gpu
            .queue
            .write_buffer(skin_buffer, 0, bytemuck::bytes_of(palette)),
        None => {
            let identity = crate::anim_system::BoneMatrixPalette::default();
            gpu.queue
                .write_buffer(skin_buffer, 0, bytemuck::bytes_of(&identity));
        }
    }
}

/// Execute a rasterize pass (G-buffer geometry pass).
#[allow(clippy::too_many_arguments)]
fn execute_rasterize_pass(
    encoder: &mut wgpu::CommandEncoder,
    pass: &CompiledPass,
    compiled: &CompiledPipeline,
    camera_state: &CameraState,
    draw_pool: &DrawUniformPool,
    draws: &FrameDraws,
    swarms: &[SwarmDraw],
    mesh_cache: &MeshCache,
    texture_resources: Option<&crate::mesh::TextureResources>,
    texture_cache: Option<&crate::texture_cache::TextureCache>,
    timer: Option<&GpuTimer>,
) {
    // Build color attachments from pass targets
    let color_views: Vec<&wgpu::TextureView> = pass
        .color_targets
        .iter()
        .filter_map(|name| compiled.resources.get(name).map(|r| &r.view))
        .collect();

    let color_attachments: Vec<Option<wgpu::RenderPassColorAttachment>> = color_views
        .iter()
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();

    let depth_view = pass
        .depth_target
        .as_ref()
        .and_then(|name| compiled.resources.get(name))
        .map(|r| &r.view);

    let depth_attachment = depth_view.map(|view| wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(1.0),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    });

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&pass.name),
            color_attachments: &color_attachments,
            depth_stencil_attachment: depth_attachment,
            timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(&pass.pipeline);
        render_pass.set_bind_group(0, &camera_state.bind_group, &[]);
        // Group 1: every entity's draw data; group 3: bone matrices.
        render_pass.set_bind_group(1, &draw_pool.storage_bind_group, &[]);
        if let Some(skin_bg) = &compiled.skin_bind_group {
            render_pass.set_bind_group(3, skin_bg, &[]);
        }

        for batch in draws.batches.iter().filter(|batch| batch.visible > 0) {
            let gpu_mesh = mesh_cache.get(batch.mesh());

            // Bind texture at group(2): material texture > mesh texture > white fallback
            if let Some(tex_res) = texture_resources {
                let albedo = batch.key.albedo_texture.map(TextureHandle);
                let tex_bg = albedo_bind_group(tex_res, texture_cache, albedo, gpu_mesh);
                render_pass.set_bind_group(2, tex_bg, &[]);
            }

            render_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
            render_pass
                .set_index_buffer(gpu_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(0..gpu_mesh.index_count, 0, batch.visible_instances());
        }

        // Swarms: the same shader, reading each swarm's own draw data.
        for swarm in swarms {
            let gpu_mesh = mesh_cache.get(swarm.mesh);
            render_pass.set_bind_group(1, swarm.draws, &[]);
            if let Some(tex_res) = texture_resources {
                let tex_bg =
                    albedo_bind_group(tex_res, texture_cache, swarm.albedo_texture, gpu_mesh);
                render_pass.set_bind_group(2, tex_bg, &[]);
            }
            render_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
            render_pass
                .set_index_buffer(gpu_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(0..gpu_mesh.index_count, 0, 0..swarm.count);
        }

        if draws.order.is_empty() && swarms.is_empty() {
            tracing::warn!("Rasterize pass '{}': ZERO entities drawn!", pass.name);
        } else {
            tracing::debug!(
                "Rasterize pass '{}': {} entities ({} outside the view) in {} draws, {} swarms",
                pass.name,
                draws.order.len(),
                draws.culled,
                draws.batches.len(),
                swarms.len()
            );
        }
    }
}

/// Execute a Gaussian splat rendering pass.
#[allow(clippy::too_many_arguments)]
fn execute_splat_pass(
    encoder: &mut wgpu::CommandEncoder,
    pass: &CompiledPass,
    compiled: &CompiledPipeline,
    device: &wgpu::Device,
    scene_world: &SceneWorld,
    camera_state: &CameraState,
    splat_cache: &SplatCache,
    timer: Option<&GpuTimer>,
) {
    // Build color attachments
    let color_views: Vec<&wgpu::TextureView> = pass
        .color_targets
        .iter()
        .filter_map(|name| compiled.resources.get(name).map(|r| &r.view))
        .collect();

    // The targets start clear: transparent, and as far as depth goes.
    let color_attachments = |clear: bool| -> Vec<Option<wgpu::RenderPassColorAttachment>> {
        color_views
            .iter()
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    depth_slice: None,
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect()
    };

    let depth_view = pass
        .depth_target
        .as_ref()
        .and_then(|name| compiled.resources.get(name))
        .map(|r| &r.view);

    let depth_attachment = |clear: bool| {
        depth_view.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: if clear {
                    wgpu::LoadOp::Clear(1.0)
                } else {
                    wgpu::LoadOp::Load
                },
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        })
    };

    // Get the splat data bind group layout
    let splat_layout = match &compiled.splat_data_bind_group_layout {
        Some(layout) => layout,
        None => return,
    };

    // The raster covers the camera's viewport: a target of another size
    // gets the quads.
    let target_size = pass
        .color_targets
        .iter()
        .chain(&pass.depth_target)
        .find_map(|name| compiled.resources.get(name))
        .map(|r| [r.texture.width(), r.texture.height()]);
    let tile_raster = splat_cache
        .tile_raster()
        .filter(|(_, target)| target_size == Some(target.viewport));
    if let (Some(resolve), Some((rasterizer, target))) = (&pass.tile_resolve, tile_raster) {
        // Each entity in turn: its raster, then a draw that blends the
        // raster's pixels over what earlier entities drew, as their quads
        // would have been. A view with too many pairs draws the quads.
        let mut clear = true;
        for (entity, splat) in scene_world
            .world
            .query::<(hecs::Entity, &GaussianSplat)>()
            .iter()
        {
            let Some(instance) = splat_cache
                .instance(entity)
                .filter(|instance| instance.handle == splat.splat_handle)
            else {
                continue;
            };
            let gpu_splat = splat_cache.get(splat.splat_handle);
            let raster_bind_group =
                instance.raster_bind_group(device, rasterizer, gpu_splat, target);
            if let Some(bind_group) = &raster_bind_group {
                let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(crate::gpu_timer::SPLAT_RASTER),
                    timestamp_writes: timer
                        .and_then(|t| t.compute_pass(crate::gpu_timer::SPLAT_RASTER)),
                });
                instance.rasterize(&mut compute, rasterizer, bind_group);
            }
            let color_attachments = color_attachments(clear);
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(&pass.name),
                color_attachments: &color_attachments,
                depth_stencil_attachment: depth_attachment(clear),
                timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            clear = false;
            let splat_bind_group = instance.draw_bind_group(device, splat_layout, gpu_splat);
            if raster_bind_group.is_some() {
                render_pass.set_pipeline(&resolve.pipeline);
                render_pass.set_bind_group(
                    0,
                    &instance.resolve_bind_group(device, &resolve.layout, target),
                    &[],
                );
                instance.resolve(&mut render_pass);
            }
            render_pass.set_pipeline(&pass.pipeline);
            render_pass.set_bind_group(0, &camera_state.bind_group, &[]);
            render_pass.set_bind_group(1, &splat_bind_group, &[]);
            if raster_bind_group.is_some() {
                instance.draw_fallback(&mut render_pass);
            } else {
                // Not binned yet: draw the quads.
                instance.draw(&mut render_pass);
            }
        }
        if clear {
            // No splats: clear the targets all the same.
            let color_attachments = color_attachments(true);
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(&pass.name),
                color_attachments: &color_attachments,
                depth_stencil_attachment: depth_attachment(true),
                timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        return;
    }

    {
        let color_attachments = color_attachments(true);
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&pass.name),
            color_attachments: &color_attachments,
            depth_stencil_attachment: depth_attachment(true),
            timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(&pass.pipeline);
        render_pass.set_bind_group(0, &camera_state.bind_group, &[]);

        // Each splat entity draws the splats in view in the order this
        // frame's sort gave it (`SplatCache::sort_splats`), with its own world
        // matrix. The sort wrote how many.
        for (entity, splat) in scene_world
            .world
            .query::<(hecs::Entity, &GaussianSplat)>()
            .iter()
        {
            let Some(instance) = splat_cache
                .instance(entity)
                .filter(|instance| instance.handle == splat.splat_handle)
            else {
                continue;
            };
            let gpu_splat = splat_cache.get(splat.splat_handle);

            let splat_bind_group = instance.draw_bind_group(device, splat_layout, gpu_splat);
            render_pass.set_bind_group(1, &splat_bind_group, &[]);
            if pass.draws_splats_in_batches() {
                instance.draw(&mut render_pass);
            } else {
                instance.draw_per_splat(&mut render_pass);
            }
        }
    }
}

/// Execute a fullscreen pass (lighting or tonemap).
fn execute_fullscreen_pass(
    encoder: &mut wgpu::CommandEncoder,
    pass: &CompiledPass,
    compiled: &CompiledPipeline,
    camera_state: &CameraState,
    swapchain_view: &wgpu::TextureView,
    timer: Option<&GpuTimer>,
) {
    let role = pass.fullscreen_role();
    let writes_to_swapchain = pass.color_targets.iter().any(|t| t == "swapchain");

    // Determine the output view
    let output_view = if writes_to_swapchain {
        swapchain_view
    } else {
        pass.color_targets
            .first()
            .and_then(|name| compiled.resources.get(name))
            .map(|r| &r.view)
            .expect("Fullscreen pass has no output target")
    };

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&pass.name),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: timer.and_then(|t| t.render_pass(&pass.name)),
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(&pass.pipeline);

        if role == FullscreenRole::Fxaa {
            // FXAA: group 0 = LDR texture + sampler
            if let Some(bg) = &compiled.fxaa_bind_group {
                render_pass.set_bind_group(0, bg, &[]);
            }
        } else if role == FullscreenRole::Tonemap {
            // Tonemap: group 0 = HDR texture + sampler + bloom texture
            if let Some(bg) = &compiled.tonemap_bind_group {
                render_pass.set_bind_group(0, bg, &[]);
            }
        } else if role == FullscreenRole::Bloom {
            // Bloom: group 0 = HDR texture + sampler
            if let Some(bg) = &compiled.bloom_bind_group {
                render_pass.set_bind_group(0, bg, &[]);
            }
        } else {
            // Lighting: group 0 = camera, group 1 = G-buffer textures, group 2 = lights
            render_pass.set_bind_group(0, &camera_state.bind_group, &[]);
            if let Some(bg) = &compiled.gbuffer_bind_group {
                render_pass.set_bind_group(1, bg, &[]);
            }
            render_pass.set_bind_group(2, &compiled.light_bind_group, &[]);
            // Group 3: splat composite textures (if available)
            if let Some(bg) = &compiled.splat_composite_bind_group {
                render_pass.set_bind_group(3, bg, &[]);
            }
        }

        // Draw fullscreen triangle (3 vertices, no vertex buffer)
        render_pass.draw(0..3, 0..1);
    }
}

/// Rebuild bind groups after resources are resized.
/// Call this after `resize_resources()` to update texture view references.
/// Build the sky for `sky` if it differs from the one the pipeline has, and
/// point the lighting pass at it. Cheap when nothing changed, so it runs every
/// frame.
pub fn sync_environment(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    compiled: &mut CompiledPipeline,
    sky: Option<&crate::scene::SkyDef>,
    project_root: &std::path::Path,
) {
    if compiled.environment.source.as_ref() == sky {
        return;
    }
    compiled.environment = match sky {
        Some(sky) => crate::sky::build(device, queue, sky, project_root),
        None => crate::sky::Environment::none(device),
    };
    rebuild_bind_groups(device, compiled);
}

pub fn rebuild_bind_groups(device: &wgpu::Device, compiled: &mut CompiledPipeline) {
    // Rebuild G-buffer bind group
    if let Some(layout) = &compiled.gbuffer_bind_group_layout {
        let albedo_view = compiled.resources.get("gbuffer_albedo").map(|r| &r.view);
        let normal_view = compiled.resources.get("gbuffer_normal").map(|r| &r.view);
        let depth_view = compiled.resources.get("gbuffer_depth").map(|r| &r.view);
        let emission_view = compiled.resources.get("gbuffer_emission").map(|r| &r.view);

        if let (Some(albedo), Some(normal), Some(depth)) = (albedo_view, normal_view, depth_view) {
            let emission = emission_view.unwrap_or(albedo);
            compiled.gbuffer_bind_group =
                Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("GBuffer Input Bind Group (resized)"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(albedo),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(normal),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(depth),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::Sampler(&compiled.gbuffer_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::TextureView(emission),
                        },
                    ],
                }));
        }
    }

    // Rebuild bloom bind group
    if let Some(layout) = &compiled.bloom_bind_group_layout {
        if let Some(hdr_view) = compiled.resources.get("hdr_buffer").map(|r| &r.view) {
            let hdr_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Bloom HDR Sampler (resized)"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            compiled.bloom_bind_group =
                Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Bloom Input Bind Group (resized)"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(hdr_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&hdr_sampler),
                        },
                    ],
                }));
        }
    }

    // Rebuild tonemap bind group (HDR + bloom)
    if let Some(layout) = &compiled.tonemap_bind_group_layout {
        if let Some(hdr_view) = compiled.resources.get("hdr_buffer").map(|r| &r.view) {
            let hdr_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("HDR Sampler (resized)"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });

            let bloom_view = compiled
                .resources
                .get("bloom_buffer")
                .map(|r| &r.view)
                .unwrap_or(hdr_view);

            compiled.tonemap_bind_group =
                Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Tonemap Input Bind Group (resized)"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(hdr_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&hdr_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(bloom_view),
                        },
                    ],
                }));
        }
    }

    // Rebuild FXAA bind group
    if let Some(layout) = &compiled.fxaa_bind_group_layout {
        if let Some(ldr_view) = compiled.resources.get("ldr_buffer").map(|r| &r.view) {
            let ldr_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("FXAA LDR Sampler (resized)"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            compiled.fxaa_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("FXAA Input Bind Group (resized)"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(ldr_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&ldr_sampler),
                    },
                ],
            }));
        }
    }

    // Rebuild splat composite bind group
    if let Some(layout) = &compiled.splat_composite_bind_group_layout {
        let splat_color = compiled.resources.get("splat_color").map(|r| &r.view);
        let splat_depth = compiled.resources.get("splat_depth").map(|r| &r.view);

        if let (Some(color_view), Some(depth_view)) = (splat_color, splat_depth) {
            compiled.splat_composite_bind_group =
                Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Splat Composite Bind Group (resized)"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(color_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(depth_view),
                        },
                    ],
                }));
        }
    }

    // Rebuild lighting bind group (shadow map may have been resized)
    if let Some(sampler) = &compiled.shadow_sampler {
        // Create dummy shadow map fallback
        let shadow_dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Dummy Shadow Map (resized)"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let shadow_dummy_view = shadow_dummy_tex.create_view(&Default::default());
        let shadow_map_view = compiled
            .resources
            .get("shadow_map")
            .map(|r| &r.view)
            .unwrap_or(&shadow_dummy_view);

        compiled.light_bind_group = super::compiler::lighting_bind_group(
            device,
            &compiled.light_bind_group_layout,
            &compiled.light_buffer,
            shadow_map_view,
            sampler,
            &compiled.environment,
        );
    }
}
