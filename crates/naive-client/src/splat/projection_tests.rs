//! The splat pass's projection on a real GPU, against an independent CPU
//! version of 3D Gaussian Splatting's.
//!
//! Splats go through the engine's own upload, sort, pipeline
//! (`create_splat_pipeline`) and bind group, are drawn offscreen, and every
//! pixel is compared with the reference. The reference works in f64 and
//! shares no code with the shader: the projection's Jacobian is taken by
//! finite differences of the camera's own matrices, the rotation comes from
//! glam's quaternion, and each pixel's alpha is opacity · exp(-½ dᵀ Σ⁻¹ d)
//! at its centre, with Σ the splat's covariance carried to the screen plus
//! 0.3 px² of low-pass, as in 3DGS. Splats are composited farthest first,
//! their sRGB colours converted to linear light.
//!
//! `cargo test -p naive-client --lib -- --ignored gpu_splat_projection`

use std::collections::HashMap;

use glam::{DMat2, DMat3, DMat4, DQuat, DVec2, DVec3, Mat4, Quat, Vec3};
use naive_sim::assets::{SplatData, SplatPoint};

use super::sort::{SplatCamera, SplatSorter};
use crate::camera::{CameraState, CameraUniform};
use crate::components::{Camera, SplatHandle, Transform};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 144;
// The draw's limits.
const MIN_ALPHA: f64 = 1.0 / 255.0;
const MAX_ALPHA: f64 = 0.99;
const LOW_PASS: f64 = 0.3;
const NDC_LIMIT: f64 = 1.3;

/// Premultiplied RGBA per pixel, rows from the top.
type Image = Vec<[f64; 4]>;

fn f64_matrix(m: [[f32; 4]; 4]) -> DMat4 {
    DMat4::from_cols_array_2d(&m.map(|column| column.map(f64::from)))
}

fn f64_vector(v: [f32; 3]) -> DVec3 {
    DVec3::from(v.map(f64::from))
}

/// What the draw should leave over a transparent black background.
fn reference(splats: &[SplatPoint], model: Mat4, camera: &CameraUniform) -> Image {
    reference_sized(splats, model, camera, [WIDTH, HEIGHT])
}

/// [`reference`] for a target of `size` pixels.
fn reference_sized(
    splats: &[SplatPoint],
    model: Mat4,
    camera: &CameraUniform,
    [width, height]: [u32; 2],
) -> Image {
    let view = f64_matrix(camera.view);
    let projection = f64_matrix(camera.projection);
    let model = f64_matrix(model.to_cols_array_2d());
    let size = DVec2::new(f64::from(width), f64::from(height));
    // A view-space point's position in pixels, x right and y down.
    let pixel = |p: DVec3| {
        let clip = projection * p.extend(1.0);
        let ndc = clip.truncate().truncate() / clip.w;
        DVec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y)
    };
    let centre =
        |splat: &SplatPoint| (view * model * f64_vector(splat.position).extend(1.0)).truncate();

    let mut farthest_first: Vec<&SplatPoint> = splats.iter().collect();
    farthest_first.sort_by(|a, b| centre(a).z.total_cmp(&centre(b).z));

    let mut image = vec![[0.0; 4]; (width * height) as usize];
    for splat in farthest_first {
        let opacity = f64::from(splat.opacity).min(MAX_ALPHA);
        let centre = centre(splat);
        let clip = projection * centre.extend(1.0);
        let ndc = clip.truncate().truncate() / clip.w;
        let in_view = -centre.z > f64::from(camera.near_plane)
            && ndc.x.abs() <= NDC_LIMIT
            && ndc.y.abs() <= NDC_LIMIT;
        if opacity < MIN_ALPHA || !in_view {
            continue;
        }

        // The splat's covariance in view space: (W M R S)(W M R S)ᵀ.
        let [w, x, y, z] = splat.rotation.map(f64::from);
        let rotation = DMat3::from_quat(DQuat::from_xyzw(x, y, z, w).normalize());
        let axes = DMat3::from_mat4(view)
            * DMat3::from_mat4(model)
            * rotation
            * DMat3::from_diagonal(f64_vector(splat.scale));
        let covariance = axes * axes.transpose();

        // The projection's Jacobian at the centre (2 x 3), by central
        // differences, then the covariance on the screen: J Σ Jᵀ.
        let h = 1e-6 * -centre.z;
        let jacobian: [DVec2; 3] = std::array::from_fn(|k| {
            let mut step = DVec3::ZERO;
            step[k] = h;
            (pixel(centre + step) - pixel(centre - step)) / (2.0 * h)
        });
        let mut screen = [[0.0; 2]; 2];
        for (a, row) in screen.iter_mut().enumerate() {
            for (b, value) in row.iter_mut().enumerate() {
                for k in 0..3 {
                    for l in 0..3 {
                        *value += jacobian[k][a] * covariance.col(l)[k] * jacobian[l][b];
                    }
                }
            }
        }
        let blurred = DMat2::from_cols(
            DVec2::new(screen[0][0] + LOW_PASS, screen[1][0]),
            DVec2::new(screen[0][1], screen[1][1] + LOW_PASS),
        );
        let inverse = blurred.inverse();
        // Beyond this box alpha is below 1/255.
        let reach = DVec2::new(blurred.x_axis.x, blurred.y_axis.y)
            .map(|variance| (2.0 * (opacity / MIN_ALPHA).ln() * variance).sqrt() + 1.0);

        let at = pixel(centre);
        // Stored as sRGB; composited as linear light.
        let color = splat.sh_dc.map(|c| {
            let c = f64::from(c).clamp(0.0, 1.0);
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        let first = (at - reach).max(DVec2::ZERO).min(size);
        let last = (at + reach).max(DVec2::ZERO).min(size);
        for row in first.y as u32..last.y.ceil() as u32 {
            for column in first.x as u32..last.x.ceil() as u32 {
                let d = DVec2::new(f64::from(column) + 0.5, f64::from(row) + 0.5) - at;
                let alpha = opacity * (-0.5 * d.dot(inverse * d)).exp();
                if alpha < MIN_ALPHA {
                    continue;
                }
                let out = &mut image[(row * width + column) as usize];
                for c in 0..3 {
                    out[c] = color[c] * alpha + out[c] * (1.0 - alpha);
                }
                out[3] = alpha + out[3] * (1.0 - alpha);
            }
        }
    }
    image
}

fn gpu() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&Default::default())).expect("no GPU adapter");
    pollster::block_on(adapter.request_device(&Default::default())).unwrap()
}

/// Draw `splats` as an entity at `model`, seen by `camera` at `eye`, the way
/// the engine does; and the camera uniform it drew with.
fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    splats: Vec<SplatPoint>,
    model: Mat4,
    camera: &Camera,
    eye: &Transform,
) -> (Image, CameraUniform) {
    let shader = crate::shader::get_splat_render_wgsl();
    render_with(
        device,
        queue,
        splats,
        model,
        camera,
        eye,
        &shader,
        Draw::Batches,
    )
}

/// How the draw runs: the engine's draw for its own shader, or the one a
/// project's splat shader gets.
#[derive(Clone, Copy)]
enum Draw {
    Batches,
    PerSplat,
}

/// [`render`] with `shader`, drawn the `draw` way.
#[allow(clippy::too_many_arguments)]
fn render_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    splats: Vec<SplatPoint>,
    model: Mat4,
    camera: &Camera,
    eye: &Transform,
    shader: &str,
    draw: Draw,
) -> (Image, CameraUniform) {
    let mut camera_state = CameraState::new(device);
    camera_state.update(queue, camera, eye, WIDTH, HEIGHT);
    let (layout, pipeline) = crate::pipeline::compiler::create_splat_pipeline(
        device,
        shader,
        &["splat_color".to_string()],
        None,
        &HashMap::new(),
        &camera_state.bind_group_layout,
    );
    let splat = super::upload_splat(
        device,
        "test",
        SplatData {
            splats,
            sh_degree: 0,
            sh_rest: Vec::new(),
        },
    )
    .unwrap();
    let sorter = SplatSorter::new(device);
    let mut instance = sorter.instance(device, &splat, SplatHandle(0));
    instance.update(queue, model, SplatCamera::from(&camera_state.uniform));

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Splat projection test"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // What the pipeline makes for a target it has no resource for.
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let bytes_per_row = WIDTH * 8;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(bytes_per_row * HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        sorter.encode(&mut pass, &instance);
    }
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &camera_state.bind_group, &[]);
        pass.set_bind_group(1, &instance.draw_bind_group(device, &layout, &splat), &[]);
        match draw {
            Draw::Batches => instance.draw(&mut pass),
            Draw::PerSplat => instance.draw_per_splat(&mut pass),
        }
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU poll");
    let bytes = readback
        .slice(..)
        .get_mapped_range()
        .expect("mapped readback")
        .to_vec();
    let halves: &[u16] = bytemuck::cast_slice(&bytes);
    let image = halves
        .as_chunks::<4>()
        .0
        .iter()
        .map(|texel| texel.map(|bits| f64::from(half::f16::from_bits(bits).to_f32())))
        .collect();
    (image, camera_state.uniform)
}

fn splat(position: [f32; 3], scale: [f32; 3], rotation: Quat) -> SplatPoint {
    SplatPoint {
        position,
        opacity: 0.9,
        scale,
        // 3DGS order: w, x, y, z.
        rotation: [rotation.w, rotation.x, rotation.y, rotation.z],
        sh_dc: [0.2, 0.6, 0.9],
    }
}

struct Case {
    name: &'static str,
    splats: Vec<SplatPoint>,
    model: Mat4,
    eye: Transform,
    /// Pixels the reference covers with alpha above 0.01, at least.
    covers: usize,
}

fn eye(position: Vec3, target: Vec3) -> Transform {
    Transform {
        position,
        rotation: Quat::from_rotation_arc(Vec3::NEG_Z, (target - position).normalize()),
        ..Default::default()
    }
}

fn cases() -> Vec<Case> {
    let front = eye(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
    let tilted = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 1.2);
    // At depth 6, the view's half-width is tan(30°) · 16/9 · 6.
    let half_width = 30f32.to_radians().tan() * 16.0 / 9.0 * 6.0;
    let mut faint = splat([0.0; 3], [0.2; 3], Quat::IDENTITY);
    faint.opacity = 0.003;
    vec![
        Case {
            name: "round splat in the middle",
            splats: vec![splat([0.0; 3], [0.15; 3], Quat::IDENTITY)],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 350,
        },
        Case {
            // The draw caps opacity at 0.99, as 3DGS does.
            name: "fully opaque splat",
            splats: vec![SplatPoint {
                opacity: 1.0,
                ..splat([0.0; 3], [0.15; 3], Quat::IDENTITY)
            }],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 350,
        },
        Case {
            // A w-first quaternion read in the wrong order turns it wrongly.
            name: "long splat turned 35 degrees about the view axis",
            splats: vec![splat(
                [0.0; 3],
                [0.5, 0.06, 0.06],
                Quat::from_rotation_z(35f32.to_radians()),
            )],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 500,
        },
        Case {
            name: "flat splat turned about an oblique axis",
            splats: vec![splat([0.2, -0.1, 0.3], [0.4, 0.15, 0.03], tilted)],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 800,
        },
        Case {
            // Far from the axis the Jacobian's slope terms matter.
            name: "splat near the corner of the view",
            splats: vec![splat(
                [4.5, 2.5, -1.0],
                [0.3, 0.1, 0.2],
                Quat::from_rotation_y(0.35),
            )],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 400,
        },
        Case {
            name: "centre just off screen, footprint reaching in",
            splats: vec![splat(
                [1.15 * half_width, 0.0, -1.0],
                [0.8; 3],
                Quat::IDENTITY,
            )],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 3500,
        },
        Case {
            // The draw drops a centre beyond 1.3 NDC even if its footprint
            // would reach in.
            name: "centre beyond the draw's limit",
            splats: vec![splat(
                [1.4 * half_width, 0.0, -1.0],
                [0.8; 3],
                Quat::IDENTITY,
            )],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 0,
        },
        Case {
            // The 0.3 px² low-pass makes a speck about a pixel wide.
            name: "splat smaller than a pixel",
            splats: vec![splat([0.01, 0.02, 0.0], [0.002; 3], Quat::IDENTITY)],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 6,
        },
        Case {
            name: "entity turned and stretched",
            splats: vec![splat([0.3, 0.2, 0.1], [0.1; 3], Quat::IDENTITY)],
            model: Mat4::from_scale_rotation_translation(
                Vec3::new(2.0, 0.5, 1.0),
                Quat::from_rotation_y(0.5) * Quat::from_rotation_x(0.35),
                Vec3::new(-1.0, 0.5, 0.0),
            ),
            eye: front.clone(),
            covers: 150,
        },
        Case {
            name: "camera above and to the side",
            splats: vec![splat([0.0; 3], [0.3, 0.08, 0.15], tilted)],
            model: Mat4::IDENTITY,
            eye: eye(Vec3::new(3.0, 2.0, 4.0), Vec3::ZERO),
            covers: 350,
        },
        Case {
            // Drawn farthest first, each over the ones behind it.
            name: "overlapping splats at three depths",
            splats: vec![
                splat(
                    [0.0, 0.0, 1.0],
                    [0.25, 0.12, 0.1],
                    Quat::from_rotation_z(0.4),
                ),
                splat([0.3, 0.1, 0.0], [0.3; 3], Quat::IDENTITY),
                SplatPoint {
                    sh_dc: [0.9, 0.3, 0.1],
                    opacity: 0.6,
                    ..splat([0.6, 0.2, -1.0], [0.2, 0.5, 0.2], Quat::IDENTITY)
                },
            ],
            model: Mat4::IDENTITY,
            eye: front.clone(),
            covers: 1700,
        },
        Case {
            name: "too faint, and behind the camera",
            splats: vec![faint, splat([0.0, 0.0, 7.0], [0.5; 3], Quat::IDENTITY)],
            model: Mat4::IDENTITY,
            eye: front,
            covers: 0,
        },
    ]
}

/// Every case's draw matches the reference to within the render target's
/// half-float precision, pixel by pixel.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_projection_matches_the_3dgs_reference() {
    let (device, queue) = gpu();
    let camera = Camera {
        fov_degrees: 60.0,
        ..Default::default()
    };
    for case in cases() {
        let (drawn, uniform) = render(
            &device,
            &queue,
            case.splats.clone(),
            case.model,
            &camera,
            &case.eye,
        );
        let expected = reference(&case.splats, case.model, &uniform);
        let covered = expected.iter().filter(|p| p[3] > 0.01).count();
        assert!(
            covered >= case.covers && (case.covers > 0 || covered == 0),
            "{}: the reference covers {covered} pixels",
            case.name
        );
        let mut worst = (0.0, 0, 0);
        for (i, (got, want)) in drawn.iter().zip(&expected).enumerate() {
            // A pixel this close to the 1/255 cutoff may land either side.
            if got[3] < 2.0 * MIN_ALPHA && want[3] < 2.0 * MIN_ALPHA {
                continue;
            }
            for c in 0..4 {
                let difference = (got[c] - want[c]).abs();
                if difference > worst.0 {
                    worst = (difference, i, c);
                }
            }
        }
        let (difference, i, c) = worst;
        assert!(
            difference < 3e-3,
            "{}: pixel ({}, {}) channel {c} drawn {:.4}, expected {:.4}",
            case.name,
            i as u32 % WIDTH,
            i as u32 / WIDTH,
            drawn[i][c],
            expected[i][c]
        );
    }
}

/// The engine's splat shader written as a project's would be, for one
/// instance per sorted splat of 6 vertices: as it was before it drew splats
/// in batches.
fn per_splat_shader() -> String {
    let batched = crate::shader::get_splat_render_wgsl();
    let edits = [
        (
            "    let slot = instance_index * QUADS_PER_INSTANCE + (vertex_index >> 2u);\n    \
             // The last instance runs past the splats in view.\n    \
             if slot >= sorted.sorted_count {\n        return dropped();\n    }\n",
            "    let slot = instance_index;\n",
        ),
        (
            "array<vec2<f32>, 4>(\n        vec2<f32>(-1.0, -1.0),\n        \
             vec2<f32>( 1.0, -1.0),\n        vec2<f32>( 1.0,  1.0),\n",
            "array<vec2<f32>, 6>(\n        vec2<f32>(-1.0, -1.0),\n        \
             vec2<f32>( 1.0, -1.0),\n        vec2<f32>( 1.0,  1.0),\n        \
             vec2<f32>(-1.0, -1.0),\n        vec2<f32>( 1.0,  1.0),\n",
        ),
        ("corners[vertex_index & 3u]", "corners[vertex_index]"),
    ];
    edits.iter().fold(batched, |shader, (from, to)| {
        assert!(shader.contains(from), "the splat shader has {from:?}");
        shader.replace(from, to)
    })
}

/// A cloud of more splats than one batch holds, some out of view, behind
/// the camera or too faint, draws the same image, bit for bit, in batches as
/// one instance per splat: each batch quad is the same two triangles, and
/// the last batch's quads past the splats in view draw nothing. So a
/// project's own splat shader, drawn one instance per splat, still works.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_batches_draw_like_one_instance_per_splat() {
    let (device, queue) = gpu();
    let camera = Camera {
        fov_degrees: 60.0,
        ..Default::default()
    };
    let mut state = 7u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let count = 3 * super::sort::QUADS_PER_INSTANCE as usize + 77;
    let splats: Vec<SplatPoint> = (0..count)
        .map(|n| SplatPoint {
            position: [next() * 8.0 - 4.0, next() * 6.0 - 3.0, next() * 12.0 - 6.0],
            opacity: if n % 13 == 0 { 0.002 } else { next() },
            scale: [next() * 0.2, next() * 0.2, next() * 0.2],
            rotation: [next(), next() - 0.5, next() - 0.5, next() - 0.5],
            sh_dc: [next(), next(), next()],
        })
        .collect();
    let front = eye(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
    let draw = |shader: &str, draw| {
        render_with(
            &device,
            &queue,
            splats.clone(),
            Mat4::IDENTITY,
            &camera,
            &front,
            shader,
            draw,
        )
        .0
    };
    let batched = draw(&crate::shader::get_splat_render_wgsl(), Draw::Batches);
    let per_splat = draw(&per_splat_shader(), Draw::PerSplat);
    let covered = batched.iter().filter(|p| p[3] > 0.01).count();
    assert!(
        covered > (WIDTH * HEIGHT / 4) as usize,
        "the cloud covers {covered} pixels"
    );
    let differ = batched
        .iter()
        .zip(&per_splat)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differ, 0, "pixels that differ between the draws");
}

/// How the splat pass draws the engine's splat shader.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Raster {
    Quads,
    /// A screen tile at a time in compute (`raster`), with room for this
    /// many (tile, splat) pairs per entity.
    Tiles(u32),
}

/// Room for every pair the tests make.
const ROOM: u32 = 1 << 22;

/// The words of a buffer.
fn read_words(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer) -> Vec<u32> {
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &readback, 0, buffer.size());
    queue.submit(std::iter::once(encoder.finish()));
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU poll");
    let bytes = readback
        .slice(..)
        .get_mapped_range()
        .expect("mapped readback");
    bytemuck::cast_slice(&bytes).to_vec()
}

/// What a splat pass drew.
struct Drawn {
    image: Image,
    depths: Vec<f32>,
    camera: CameraUniform,
    /// Whether the tile raster drew each entity, rather than its quads.
    rasterized: Vec<bool>,
}

fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    bytes_per_texel: u32,
) -> Vec<u8> {
    let (width, height) = (texture.width(), texture.height());
    let row = width * bytes_per_texel;
    let padded =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(padded * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit(std::iter::once(encoder.finish()));
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU poll");
    let bytes = readback
        .slice(..)
        .get_mapped_range()
        .expect("mapped readback")
        .to_vec();
    bytes
        .chunks(padded as usize)
        .flat_map(|line| &line[..row as usize])
        .copied()
        .collect()
}

/// What the splat pass leaves in its colour and depth targets of `size`
/// pixels when it draws `entities` (splats and world matrix each) in order
/// the `raster` way, as `execute_splat_pass` does.
fn render_pass(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    entities: &[(Vec<SplatPoint>, Mat4)],
    camera: &Camera,
    eye: &Transform,
    size: [u32; 2],
    raster: Raster,
) -> Drawn {
    let [width, height] = size;
    let mut camera_state = CameraState::new(device);
    camera_state.update(queue, camera, eye, width, height);
    let texture = |format| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let color = texture(wgpu::TextureFormat::Rgba16Float);
    let depth = texture(wgpu::TextureFormat::Depth32Float);
    let resources: HashMap<_, _> = [("splat_color", &color), ("splat_depth", &depth)]
        .map(|(name, texture)| {
            let resource = crate::pipeline::resource::GpuResource {
                texture: texture.clone(),
                view: texture.create_view(&Default::default()),
                format: texture.format(),
                size: crate::pipeline::resource::ResourceSize::Viewport,
                name: name.to_string(),
            };
            (name.to_string(), resource)
        })
        .into();
    let (layout, pipeline) = crate::pipeline::compiler::create_splat_pipeline(
        device,
        &crate::shader::get_splat_render_wgsl(),
        &["splat_color".to_string()],
        Some("splat_depth"),
        &resources,
        &camera_state.bind_group_layout,
    );
    let resolve_layout = super::raster::resolve_layout(device);
    let resolve = super::raster::create_resolve_pipeline(
        device,
        &resolve_layout,
        &[color.format()],
        Some(depth.format()),
    );
    let target = super::raster::TileTarget::new(device, size);

    let splat_camera = SplatCamera::from(&camera_state.uniform);
    let mut sorter = SplatSorter::new(device);
    let drawn: Vec<_> = entities
        .iter()
        .map(|(splats, model)| {
            let splat = super::upload_splat(
                device,
                "test",
                SplatData {
                    splats: splats.clone(),
                    sh_degree: 0,
                    sh_rest: Vec::new(),
                },
            )
            .unwrap();
            let mut instance = sorter.instance(device, &splat, SplatHandle(0));
            if let Raster::Tiles(capacity) = raster {
                let tiles = super::raster::screen_tiles(splat_camera.viewport);
                sorter.bin_tiles_with(device, &mut instance, &splat, tiles, capacity);
            }
            instance.update(queue, *model, splat_camera);
            (splat, instance)
        })
        .collect();

    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        for (_, instance) in &drawn {
            sorter.encode(&mut pass, instance);
        }
    }
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        for (_, instance) in &drawn {
            sorter.encode_tiles(&mut pass, instance);
        }
    }
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());
    for (n, (splat, instance)) in drawn.iter().enumerate() {
        let raster_bind_group = sorter
            .rasterizer()
            .and_then(|rasterizer| instance.raster_bind_group(device, rasterizer, splat, &target));
        if let Some(bind_group) = &raster_bind_group {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            instance.rasterize(&mut pass, sorter.rasterizer().unwrap(), bind_group);
        }
        let load = |clear| {
            if n == 0 {
                wgpu::LoadOp::Clear(clear)
            } else {
                wgpu::LoadOp::Load
            }
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: if n == 0 {
                        wgpu::LoadOp::Clear(1.0)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if raster_bind_group.is_some() {
            pass.set_pipeline(&resolve);
            pass.set_bind_group(
                0,
                &instance.resolve_bind_group(device, &resolve_layout, &target),
                &[],
            );
            instance.resolve(&mut pass);
        }
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &camera_state.bind_group, &[]);
        pass.set_bind_group(1, &instance.draw_bind_group(device, &layout, splat), &[]);
        if raster_bind_group.is_some() {
            instance.draw_fallback(&mut pass);
        } else {
            instance.draw(&mut pass);
        }
    }
    queue.submit(std::iter::once(encoder.finish()));

    let colors = read_texture(device, queue, &color, 8);
    let image = bytemuck::cast_slice::<u8, u16>(&colors)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|texel| texel.map(|bits| f64::from(half::f16::from_bits(bits).to_f32())))
        .collect();
    let depths = bytemuck::cast_slice(&read_texture(device, queue, &depth, 4)).to_vec();
    // The cull state's raster dispatch (`sort::RASTER_ARGS_OFFSET`): no
    // workgroups when the quads draw instead.
    let rasterized = drawn
        .iter()
        .map(|(_, instance)| {
            instance.is_binned() && read_words(device, queue, instance.state_buffer())[16] > 0
        })
        .collect();
    Drawn {
        image,
        depths,
        camera: camera_state.uniform,
        rasterized,
    }
}

/// The tile raster matches the reference as closely as the quads do, for
/// every case: it blends each pixel in f32 and rounds it to the target once.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_tiles_match_the_3dgs_reference() {
    let (device, queue) = gpu();
    let camera = Camera {
        fov_degrees: 60.0,
        ..Default::default()
    };
    for case in cases() {
        let entities = [(case.splats.clone(), case.model)];
        let size = [WIDTH, HEIGHT];
        let drawn = render_pass(
            &device,
            &queue,
            &entities,
            &camera,
            &case.eye,
            size,
            Raster::Tiles(ROOM),
        );
        let expected = reference(&case.splats, case.model, &drawn.camera);
        let covered = expected.iter().filter(|p| p[3] > 0.01).count();
        assert_eq!(drawn.rasterized, [covered > 0], "{}", case.name);
        let drawn = drawn.image;
        let mut worst = (0.0, 0, 0);
        for (i, (got, want)) in drawn.iter().zip(&expected).enumerate() {
            if got[3] < 2.0 * MIN_ALPHA && want[3] < 2.0 * MIN_ALPHA {
                continue;
            }
            for c in 0..4 {
                let difference = (got[c] - want[c]).abs();
                if difference > worst.0 {
                    worst = (difference, i, c);
                }
            }
        }
        let (difference, i, c) = worst;
        assert!(
            difference < 3e-3,
            "{}: pixel ({}, {}) channel {c} drawn {:.4}, expected {:.4}",
            case.name,
            i as u32 % WIDTH,
            i as u32 / WIDTH,
            drawn[i][c],
            expected[i][c]
        );
    }
}

/// Two overlapping clouds of splats up to `size` across, some off screen,
/// behind the camera or too faint, the second entity drawn over the first.
fn two_clouds(size: f32) -> Vec<(Vec<SplatPoint>, Mat4)> {
    let mut state = 11u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut cloud = |count: usize| -> Vec<SplatPoint> {
        (0..count)
            .map(|n| {
                let turn =
                    Quat::from_xyzw(next() - 0.5, next() - 0.5, next() - 0.5, next()).normalize();
                // Every 17th behind the camera.
                let z = if n % 17 == 0 { 7.0 } else { next() * 9.0 - 6.0 };
                SplatPoint {
                    position: [next() * 8.0 - 4.0, next() * 6.0 - 3.0, z],
                    opacity: if n % 13 == 0 { 0.002 } else { next() },
                    scale: [next() * size, next() * size, next() * size],
                    rotation: [turn.w, turn.x, turn.y, turn.z],
                    sh_dc: [next(), next(), next()],
                }
            })
            .collect()
    };
    vec![
        (cloud(2500), Mat4::IDENTITY),
        (
            cloud(1200),
            Mat4::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::new(0.5, 0.2, 1.0)),
        ),
    ]
}

/// `front` composited over `back`, both premultiplied.
fn over(front: &Image, back: &Image) -> Image {
    front
        .iter()
        .zip(back)
        .map(|(f, b)| std::array::from_fn(|c| f[c] + b[c] * (1.0 - f[3])))
        .collect()
}

/// The tile raster draws two overlapping entities, the second over the
/// first, over a viewport that is not a whole number of tiles, at least as
/// close to the reference as the quads (it rounds to half floats once, the
/// quads at every blend); and each pixel gets the depth of the nearest
/// splat that reaches it.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_tiles_draw_like_the_quads() {
    let (device, queue) = gpu();
    let camera = Camera {
        fov_degrees: 60.0,
        ..Default::default()
    };
    let entities = two_clouds(0.3);
    let front = eye(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
    let size = [250, 141];
    let draw = |raster| render_pass(&device, &queue, &entities, &camera, &front, size, raster);
    let quads = draw(Raster::Quads);
    let tiles = draw(Raster::Tiles(ROOM));
    assert_eq!(tiles.rasterized, [true, true]);
    let expected = entities
        .iter()
        .map(|(splats, model)| reference_sized(splats, *model, &quads.camera, size))
        .reduce(|back, front| over(&front, &back))
        .unwrap();
    let covered = expected.iter().filter(|p| p[3] > 0.01).count();
    assert!(
        covered > (size[0] * size[1]) as usize / 2,
        "the clouds cover {covered} pixels"
    );
    // The largest and the mean difference from the reference.
    let error = |image: &Image| {
        let (mut largest, mut sum) = (0.0f64, 0.0);
        for (got, want) in image.iter().zip(&expected) {
            for c in 0..4 {
                let difference = (got[c] - want[c]).abs();
                largest = largest.max(difference);
                sum += difference;
            }
        }
        (largest, sum / (4 * image.len()) as f64)
    };
    let (quad_largest, quad_mean) = error(&quads.image);
    let (tile_largest, tile_mean) = error(&tiles.image);
    // A splat whose alpha lands either side of 1/255 at a pixel is left out
    // or not, so a pixel may be off by about that much.
    assert!(tile_largest < 3e-3, "tiles off by {tile_largest}");
    assert!(
        tile_largest <= quad_largest && tile_mean <= quad_mean,
        "tiles off by {tile_largest} ({tile_mean:e} on average), quads by {quad_largest} \
         ({quad_mean:e})"
    );
    // The same splat's depth may round differently: the quads' is
    // interpolated, the raster's divided once.
    let depth_differs = quads
        .depths
        .iter()
        .zip(&tiles.depths)
        .filter(|(a, b)| (*a - *b).abs() > 1e-6)
        .count();
    assert!(
        depth_differs * 200 < covered,
        "depth differs at {depth_differs} of {covered} pixels"
    );
}

/// With room for too few pairs, the binning draws the quads instead: the
/// image and depth are the quads', bit for bit.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_tiles_fall_back_to_quads_when_pairs_overflow() {
    let (device, queue) = gpu();
    let camera = Camera {
        fov_degrees: 60.0,
        ..Default::default()
    };
    // Dense enough that blending in half floats rounds differently.
    let entities = two_clouds(1.5);
    let front = eye(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
    let size = [WIDTH, HEIGHT];
    let draw = |raster| render_pass(&device, &queue, &entities, &camera, &front, size, raster);
    let quads = draw(Raster::Quads);
    let tiles = draw(Raster::Tiles(ROOM));
    let overflowing = draw(Raster::Tiles(100));
    assert_eq!(tiles.rasterized, [true, true]);
    assert_eq!(overflowing.rasterized, [false, false]);
    assert!(
        tiles.image != quads.image,
        "the tile raster rounds differently"
    );
    assert!(
        overflowing.image == quads.image,
        "the fallback draws the quads' image"
    );
    assert!(overflowing.depths == quads.depths, "and their depth");
}

/// A view that wants more pairs than the binning has room for draws the
/// quads; once the pairs it wanted come back, the next binning makes room,
/// and the raster draws it from then on.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_tile_room_grows_to_fit_the_view() {
    let (device, queue) = gpu();
    let camera = Camera {
        fov_degrees: 60.0,
        ..Default::default()
    };
    let mut camera_state = CameraState::new(&device);
    let front = eye(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
    camera_state.update(&queue, &camera, &front, WIDTH, HEIGHT);
    let splat_camera = SplatCamera::from(&camera_state.uniform);
    let (splats, model) = two_clouds(1.5).swap_remove(0);
    let count = splats.len() as u32;
    let splat = super::upload_splat(
        &device,
        "test",
        SplatData {
            splats,
            sh_degree: 0,
            sh_rest: Vec::new(),
        },
    )
    .unwrap();
    let mut sorter = SplatSorter::new(&device);
    let mut instance = sorter.instance(&device, &splat, SplatHandle(0));
    // Bin as `SplatCache::sort_splats` does: whether it sorted, whether the
    // raster runs, and the pairs wanted.
    let mut frame = || {
        sorter.bin_tiles(&device, &mut instance, &splat, splat_camera.viewport);
        let sorted = instance.update(&queue, model, splat_camera);
        let mut encoder = device.create_command_encoder(&Default::default());
        if sorted {
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                sorter.encode(&mut pass, &instance);
            }
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                sorter.encode_tiles(&mut pass, &instance);
            }
            instance.copy_pairs_wanted(&mut encoder);
        }
        queue.submit(std::iter::once(encoder.finish()));
        instance.map_pairs_wanted();
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("GPU poll");
        // The raster dispatch and pairs_wanted (`sort::RASTER_ARGS_OFFSET`,
        // `sort::PAIRS_WANTED_OFFSET`).
        let state = read_words(&device, &queue, instance.state_buffer());
        (sorted, state[16] > 0, state[15])
    };
    let (sorted, rasterized, wanted) = frame();
    assert!(sorted && !rasterized, "the first view overflows");
    assert!(wanted > count * super::raster::PAIRS_PER_SPLAT);
    assert_eq!(frame(), (true, true, wanted), "room made, sorted again");
    assert_eq!(frame(), (false, true, wanted), "nothing changed");
}
