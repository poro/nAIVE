use std::sync::Arc;

use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::camera::CameraState;
use crate::components::{Hidden, MeshRenderer, Transform};
use crate::material::MaterialCache;
use crate::mesh::{MeshCache, Vertex3D};
use crate::world::SceneWorld;

// --- Phase 1 triangle types (kept for fallback) ---

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 2],
    pub color: [f32; 3],
}

impl Vertex {
    const ATTRIBS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x3];

    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

pub const TRIANGLE_VERTICES: &[Vertex] = &[
    Vertex {
        position: [0.0, 0.5],
        color: [1.0, 0.0, 0.0],
    },
    Vertex {
        position: [-0.5, -0.5],
        color: [0.0, 1.0, 0.0],
    },
    Vertex {
        position: [0.5, -0.5],
        color: [0.0, 0.0, 1.0],
    },
];

// --- Phase 2: Draw uniform for per-entity data ---

/// Per-entity draw uniform data, padded to 256-byte alignment.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DrawUniforms {
    pub model_matrix: [[f32; 4]; 4],
    pub normal_matrix: [[f32; 4]; 4],
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub metallic: f32,
    pub has_texture: f32,
    pub has_skin: f32,
    pub emission: [f32; 4],
    // Pad to 256 bytes total: 64+64+16+16+16 = 176, need 80 more bytes = 20 floats
    pub _padding: [f32; 20],
}

pub const DRAW_UNIFORM_SIZE: u64 = 256;
// The shaders index an array of these with a 256-byte stride.
const _: () = assert!(std::mem::size_of::<DrawUniforms>() == DRAW_UNIFORM_SIZE as usize);
const INITIAL_CAPACITY: u32 = 256;
const GROWTH_FACTOR: u32 = 2;

/// Per-entity draw data for every visible mesh, one 256-byte `DrawUniforms`
/// per entity. The buffer grows when more entities are needed.
///
/// The same buffer is bound two ways:
/// - `bind_group` is a uniform binding of one entry, selected with a dynamic
///   offset per draw. The forward renderer uses it.
/// - `storage_bind_group` is a read-only storage binding of the whole buffer.
///   The deferred pipeline draws entities that share a mesh and texture in one
///   instanced draw, and its shaders index this array with the instance index.
pub struct DrawUniformPool {
    pub buffer: wgpu::Buffer,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
    pub storage_bind_group_layout: wgpu::BindGroupLayout,
    pub storage_bind_group: wgpu::BindGroup,
    pub capacity: u32,
}

impl DrawUniformPool {
    pub fn new(device: &wgpu::Device) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Draw Bind Group Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(DRAW_UNIFORM_SIZE),
                },
                count: None,
            }],
        });

        let storage_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Draw Storage Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(DRAW_UNIFORM_SIZE),
                    },
                    count: None,
                }],
            });

        let capacity = INITIAL_CAPACITY;
        let buffer = Self::create_buffer(device, capacity);
        let (bind_group, storage_bind_group) = Self::create_bind_groups(
            device,
            &buffer,
            &bind_group_layout,
            &storage_bind_group_layout,
        );

        DrawUniformPool {
            buffer,
            bind_group_layout,
            bind_group,
            storage_bind_group_layout,
            storage_bind_group,
            capacity,
        }
    }

    fn create_buffer(device: &wgpu::Device, capacity: u32) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Draw Uniform Buffer"),
            size: DRAW_UNIFORM_SIZE * capacity as u64,
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn create_bind_groups(
        device: &wgpu::Device,
        buffer: &wgpu::Buffer,
        uniform_layout: &wgpu::BindGroupLayout,
        storage_layout: &wgpu::BindGroupLayout,
    ) -> (wgpu::BindGroup, wgpu::BindGroup) {
        let uniform = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Draw Bind Group"),
            layout: uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(DRAW_UNIFORM_SIZE),
                }),
            }],
        });
        let storage = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Draw Storage Bind Group"),
            layout: storage_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        (uniform, storage)
    }

    /// Ensure the buffer can hold at least `needed` entities.
    /// Returns true if the buffer was rebuilt (bind_group changed).
    pub fn ensure_capacity(&mut self, device: &wgpu::Device, needed: u32) -> bool {
        if needed <= self.capacity {
            return false;
        }

        let mut new_capacity = self.capacity;
        while new_capacity < needed {
            new_capacity *= GROWTH_FACTOR;
        }

        tracing::info!(
            "Growing DrawUniformPool: {} -> {} entities",
            self.capacity,
            new_capacity
        );

        self.buffer = Self::create_buffer(device, new_capacity);
        (self.bind_group, self.storage_bind_group) = Self::create_bind_groups(
            device,
            &self.buffer,
            &self.bind_group_layout,
            &self.storage_bind_group_layout,
        );

        self.capacity = new_capacity;
        true
    }
}

// --- GPU State ---

/// GPU state created after the window is available.
pub struct GpuState {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    pub render_pipeline: Option<wgpu::RenderPipeline>,
    pub vertex_buffer: wgpu::Buffer,
    // Phase 2: depth buffer
    pub depth_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
}

impl GpuState {
    /// The format the engine renders to the surface in: the surface's own
    /// format, or its sRGB view where the surface itself has no sRGB format
    /// (browser canvases). Create surface pipelines and views with this.
    pub fn surface_view_format(&self) -> wgpu::TextureFormat {
        self.config
            .view_formats
            .first()
            .copied()
            .unwrap_or(self.config.format)
    }

    /// A view of a surface texture in [`Self::surface_view_format`].
    pub fn surface_view(&self, output: &wgpu::SurfaceTexture) -> wgpu::TextureView {
        output.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.surface_view_format()),
            ..Default::default()
        })
    }
}

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Create a depth texture for the given dimensions.
pub fn create_depth_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Depth Texture"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// Initialize the wgpu device, surface, and create the initial render pipeline.
pub async fn init_gpu(window: Arc<Window>, initial_wgsl: &str) -> GpuState {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });

    let surface = instance
        .create_surface(Arc::clone(&window))
        .expect("Failed to create surface");

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .expect("Failed to find suitable GPU adapter");

    let adapter_info = adapter.get_info();
    tracing::info!(
        "GPU adapter: {} ({:?})",
        adapter_info.name,
        adapter_info.backend
    );

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("nAIVE Device"),
            // Timestamps for the GPU timer, where the adapter has them.
            required_features: adapter.features() & crate::gpu_timer::FEATURES,
            // Trained splat captures run to millions of splats, more than
            // the default 128 MiB storage binding holds.
            required_limits: large_buffer_limits(&adapter.limits()),
            memory_hints: wgpu::MemoryHints::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            trace: wgpu::Trace::Off,
        })
        .await
        .expect("Failed to create device");

    let size = window.inner_size();
    let surface_caps = surface.get_capabilities(&adapter);
    let surface_format = surface_caps
        .formats
        .iter()
        .find(|f| f.is_srgb())
        .copied()
        .unwrap_or(surface_caps.formats[0]);
    // Browser canvases offer no sRGB format. Render through an sRGB view of
    // the plain one instead, which encodes colours as a native sRGB surface does.
    // Native surfaces keep rendering in the format they were configured with.
    let view_formats = match surface_format.add_srgb_suffix() {
        srgb if cfg!(target_arch = "wasm32") && srgb != surface_format => vec![srgb],
        _ => vec![],
    };
    let render_format = view_formats.first().copied().unwrap_or(surface_format);

    tracing::info!(
        "Surface format: {:?}, rendered as {:?}",
        surface_format,
        render_format
    );

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: surface_format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: surface_caps.alpha_modes[0],
        view_formats,
        desired_maximum_frame_latency: 2,
        color_space: wgpu::SurfaceColorSpace::Auto,
    };
    surface.configure(&device, &config);

    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Triangle Vertex Buffer"),
        contents: bytemuck::cast_slice(TRIANGLE_VERTICES),
        usage: wgpu::BufferUsages::VERTEX,
    });

    let render_pipeline = create_render_pipeline(&device, initial_wgsl, render_format);

    let (depth_texture, depth_view) = create_depth_texture(&device, config.width, config.height);

    GpuState {
        window,
        surface,
        device,
        queue,
        config,
        render_pipeline: Some(render_pipeline),
        vertex_buffer,
        depth_texture,
        depth_view,
    }
}

/// Create the Phase 1 triangle render pipeline from WGSL source.
pub fn create_render_pipeline(
    device: &wgpu::Device,
    wgsl_source: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Triangle Shader"),
        source: wgpu::ShaderSource::Wgsl(wgsl_source.into()),
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Triangle Pipeline Layout"),
        bind_group_layouts: &[],
        immediate_size: 0,
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Triangle Render Pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader_module,
            entry_point: Some("vs_main"),
            buffers: &[Some(Vertex::desc())],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader_module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Create the Phase 2 forward render pipeline for 3D meshes.
pub fn create_forward_pipeline(
    device: &wgpu::Device,
    wgsl_source: &str,
    format: wgpu::TextureFormat,
    camera_bind_group_layout: &wgpu::BindGroupLayout,
    draw_bind_group_layout: &wgpu::BindGroupLayout,
    texture_bind_group_layout: Option<&wgpu::BindGroupLayout>,
) -> wgpu::RenderPipeline {
    let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Forward Shader"),
        source: wgpu::ShaderSource::Wgsl(wgsl_source.into()),
    });

    let layouts: Vec<&wgpu::BindGroupLayout> = if let Some(tex_layout) = texture_bind_group_layout {
        vec![camera_bind_group_layout, draw_bind_group_layout, tex_layout]
    } else {
        vec![camera_bind_group_layout, draw_bind_group_layout]
    };

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Forward Pipeline Layout"),
        bind_group_layouts: &layouts.iter().copied().map(Some).collect::<Vec<_>>(),
        immediate_size: 0,
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Forward Render Pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader_module,
            entry_point: Some("vs_main"),
            buffers: &[Some(Vertex3D::desc())],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader_module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Render one frame with the Phase 1 triangle (fallback when no scene loaded).
pub fn render(gpu: &GpuState) {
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

    let view = gpu.surface_view(&output);

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Triangle Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.1,
                        g: 0.1,
                        b: 0.15,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if let Some(pipeline) = &gpu.render_pipeline {
            render_pass.set_pipeline(pipeline);
            render_pass.set_vertex_buffer(0, gpu.vertex_buffer.slice(..));
            render_pass.draw(0..3, 0..1);
        }
    }

    gpu.queue.submit(std::iter::once(encoder.finish()));
    gpu.queue.present(output);
}

/// Render one frame with 3D scene content.
/// Render the 3D scene to the provided view and encoder (does not acquire/present swapchain).
#[allow(clippy::too_many_arguments)]
pub fn render_scene_to_view(
    gpu: &GpuState,
    scene_world: &SceneWorld,
    camera_state: &CameraState,
    draw_pool: &DrawUniformPool,
    mesh_cache: &MeshCache,
    material_cache: &MaterialCache,
    forward_pipeline: &wgpu::RenderPipeline,
    view: &wgpu::TextureView,
    encoder: &mut wgpu::CommandEncoder,
    texture_resources: Option<&crate::mesh::TextureResources>,
) {
    // Write per-draw uniforms for the entities to draw: not hidden, and in
    // the camera's view.
    let frustum = crate::culling::Frustum::from_view_projection(&glam::Mat4::from_cols_array_2d(
        &camera_state.uniform.view_projection,
    ));
    let mut drawn = Vec::new();
    let mut draw_index = 0u32;
    for (entity, (transform, mesh_renderer)) in scene_world
        .world
        .query::<(hecs::Entity, (&Transform, &MeshRenderer))>()
        .iter()
    {
        if scene_world.world.get::<&Hidden>(entity).is_ok() {
            continue;
        }
        let model_matrix = transform.world_matrix;
        let gpu_mesh = mesh_cache.get(mesh_renderer.mesh_handle);
        if !frustum.sees(&gpu_mesh.bounds, &model_matrix) {
            continue;
        }
        let material = material_cache.get(mesh_renderer.material_handle);
        let normal_matrix = model_matrix.inverse().transpose();
        let has_texture = if gpu_mesh.texture_bind_group.is_some() {
            1.0f32
        } else {
            0.0f32
        };

        let draw_uniform = DrawUniforms {
            model_matrix: model_matrix.to_cols_array_2d(),
            normal_matrix: normal_matrix.to_cols_array_2d(),
            base_color: material.uniform.base_color,
            roughness: material.uniform.roughness,
            metallic: material.uniform.metallic,
            has_texture,
            has_skin: 0.0,
            emission: material.uniform.emission,
            _padding: [0.0; 20],
        };

        gpu.queue.write_buffer(
            &draw_pool.buffer,
            draw_index as u64 * DRAW_UNIFORM_SIZE,
            bytemuck::cast_slice(&[draw_uniform]),
        );
        drawn.push(mesh_renderer.mesh_handle);
        draw_index += 1;
    }

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Forward Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                depth_slice: None,
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.1,
                        g: 0.1,
                        b: 0.15,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &gpu.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(forward_pipeline);
        render_pass.set_bind_group(0, &camera_state.bind_group, &[]);

        for (draw_index, &mesh_handle) in drawn.iter().enumerate() {
            let draw_index = draw_index as u32;
            let gpu_mesh = mesh_cache.get(mesh_handle);
            let dynamic_offset = draw_index * DRAW_UNIFORM_SIZE as u32;

            render_pass.set_bind_group(1, &draw_pool.bind_group, &[dynamic_offset]);

            // Bind texture at group(2): use mesh's texture or fallback to white
            if let Some(tex_res) = texture_resources {
                let tex_bg = gpu_mesh
                    .texture_bind_group
                    .as_ref()
                    .unwrap_or(&tex_res.default_bind_group);
                render_pass.set_bind_group(2, tex_bg, &[]);
            }

            render_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
            render_pass
                .set_index_buffer(gpu_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(0..gpu_mesh.index_count, 0, 0..1);
        }
    }
}

/// The default limits, with buffers and storage bindings as large as the
/// adapter allows.
pub fn large_buffer_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits {
        max_buffer_size: adapter.max_buffer_size,
        max_storage_buffer_binding_size: adapter.max_storage_buffer_binding_size,
        ..wgpu::Limits::default()
    }
}
