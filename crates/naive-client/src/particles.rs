//! GPU adapter for the shared CPU particle simulation.
use glam::Vec3;

#[derive(Default)]
pub struct ParticleSystem(naive_sim::particles::ParticleSystem);
impl ParticleSystem {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn collect_billboard_data(&self, right: Vec3, up: Vec3) -> Vec<ParticleBillboardVertex> {
        self.0
            .collect_billboard_data(right, up)
            .into_iter()
            .map(|v| ParticleBillboardVertex {
                position: v.position,
                color: v.color,
            })
            .collect()
    }
}
impl std::ops::Deref for ParticleSystem {
    type Target = naive_sim::particles::ParticleSystem;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for ParticleSystem {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Vertex data for a particle billboard quad.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ParticleBillboardVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

impl ParticleBillboardVertex {
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBS: [wgpu::VertexAttribute; 2] =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ParticleBillboardVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBS,
        }
    }
}

impl AsMut<naive_sim::particles::ParticleSystem> for ParticleSystem {
    fn as_mut(&mut self) -> &mut naive_sim::particles::ParticleSystem {
        &mut self.0
    }
}

/// Camera-facing directions (right, up) in world space from a view matrix,
/// for building billboards that face the camera.
pub fn billboard_basis(view: &[[f32; 4]; 4]) -> (Vec3, Vec3) {
    let view = glam::Mat4::from_cols_array_2d(view);
    (view.row(0).truncate(), view.row(1).truncate())
}

/// Soft round sprites: each particle is a camera-facing quad (six vertices,
/// in the order `collect_billboard_data` writes them), shaded with a disc
/// that fades to its edge, in premultiplied alpha.
pub const PARTICLE_SHADER: &str = r#"
struct Camera {
    view_projection: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @builtin(vertex_index) index: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) corner: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    var out: VertexOut;
    out.clip = camera.view_projection * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    out.corner = corners[in.index % 6u];
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let distance = length(in.corner);
    if (distance > 1.0) {
        discard;
    }
    let alpha = in.color.a * (1.0 - smoothstep(0.2, 1.0, distance));
    return vec4<f32>(in.color.rgb * alpha, alpha);
}
"#;

/// Bytes per billboard vertex: position (3 floats) and colour (4 floats).
const VERTEX_SIZE: u64 = std::mem::size_of::<ParticleBillboardVertex>() as u64;

/// Draws the CPU-simulated particles. [`ParticleRenderer::prepare`] uploads
/// the frame's billboards once; [`ParticleRenderer::draw`] then draws them
/// into whatever colour target the frame's pipeline lights the scene into,
/// depth-tested (without writing depth) against the scene's depth.
pub struct ParticleRenderer {
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    camera_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vertex_buffer: wgpu::Buffer,
    /// Vertices the buffer holds.
    capacity: u64,
    vertex_count: u32,
    /// One pipeline per (colour format, depth format) it has drawn into.
    pipelines: std::cell::RefCell<Vec<PipelineKey>>,
}

type PipelineKey = (
    (wgpu::TextureFormat, Option<wgpu::TextureFormat>),
    wgpu::RenderPipeline,
);

impl ParticleRenderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Particle Shader"),
            source: wgpu::ShaderSource::Wgsl(PARTICLE_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Particle Camera Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Particle Pipeline Layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Particle Camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Particle Camera Bind Group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let capacity = 6 * 256;
        Self {
            shader,
            pipeline_layout,
            camera_buffer,
            bind_group,
            vertex_buffer: Self::create_vertex_buffer(device, capacity),
            capacity,
            vertex_count: 0,
            pipelines: std::cell::RefCell::new(Vec::new()),
        }
    }

    fn create_vertex_buffer(device: &wgpu::Device, vertices: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Particle Vertices"),
            size: vertices * VERTEX_SIZE,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Vertices uploaded by the last [`ParticleRenderer::prepare`] (six per particle).
    pub fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    /// Build this frame's camera-facing quads and upload them with the
    /// camera. Call once per frame after the simulation, before drawing.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        particles: &ParticleSystem,
        camera: &crate::camera::CameraUniform,
    ) {
        let (right, up) = billboard_basis(&camera.view);
        let vertices = particles.collect_billboard_data(right, up);
        self.vertex_count = vertices.len() as u32;
        if vertices.is_empty() {
            return;
        }
        let needed = vertices.len() as u64;
        if needed > self.capacity {
            self.capacity = needed.next_power_of_two();
            self.vertex_buffer = Self::create_vertex_buffer(device, self.capacity);
        }
        queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::cast_slice(&camera.view_projection),
        );
    }

    fn pipeline_for(
        &self,
        device: &wgpu::Device,
        color: wgpu::TextureFormat,
        depth: Option<wgpu::TextureFormat>,
    ) -> wgpu::RenderPipeline {
        let key = (color, depth);
        if let Some((_, pipeline)) = self.pipelines.borrow().iter().find(|(k, _)| *k == key) {
            return pipeline.clone();
        }
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Particle Pipeline"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_SIZE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: depth.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.borrow_mut().push((key, pipeline.clone()));
        pipeline
    }

    /// Draw the prepared particles over `color` (its contents are kept),
    /// tested against `depth` without writing it. Does nothing when there
    /// are no particles.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        color: (&wgpu::TextureView, wgpu::TextureFormat),
        depth: Option<(&wgpu::TextureView, wgpu::TextureFormat)>,
        timer: Option<&crate::gpu_timer::GpuTimer>,
    ) {
        if self.vertex_count == 0 {
            return;
        }
        let pipeline = self.pipeline_for(device, color.1, depth.map(|(_, format)| format));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("particles"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color.0,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: depth.map(|(view, _)| {
                wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }
            }),
            timestamp_writes: timer.and_then(|t| t.render_pass("particles")),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(
            0,
            self.vertex_buffer
                .slice(..u64::from(self.vertex_count) * VERTEX_SIZE),
        );
        pass.draw(0..self.vertex_count, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_particle_shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(PARTICLE_SHADER).expect("parse");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("validate");
    }

    #[test]
    fn billboards_face_the_camera() {
        // A camera turned 90 degrees about Y, so it looks toward -X: its
        // right is -Z and its up is +Y. The view matrix is its inverse.
        let view = glam::Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2).inverse();
        let (right, up) = billboard_basis(&view.to_cols_array_2d());
        assert!(right.distance(-glam::Vec3::Z) < 1e-5, "right {right}");
        assert!(up.distance(glam::Vec3::Y) < 1e-5, "up {up}");
        // The quads' corners straddle the particle in the camera's plane.
        let mut system = ParticleSystem::new();
        system.spawn_burst(
            glam::Vec3::new(0.0, 1.0, 0.0),
            1,
            &naive_sim::components::ParticleConfig {
                max_particles: 2,
                lifetime: [1.0, 1.0],
                initial_speed: [0.0, 0.0],
                size: [0.5, 0.5],
                ..Default::default()
            },
        );
        let quad = system.collect_billboard_data(right, up);
        assert_eq!(quad.len(), 6, "one particle, one quad");
        for v in &quad {
            assert!(
                (v.position[0]).abs() < 1e-5,
                "corners stay in the camera's plane: {v:?}"
            );
        }
    }
}
