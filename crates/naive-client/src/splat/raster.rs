//! Splats drawn in compute, a screen tile at a time, as in 3D Gaussian
//! Splatting, instead of as one quad each.
//!
//! When the sort runs (`sort`), three more passes bin its splats in view
//! into [`TILE_SIZE`]-pixel screen tiles. The count pass projects each
//! splat, nearest first, and records the tiles its ellipse's bounding box
//! covers; the scan pass sums them; the write pass emits a (tile, splat)
//! pair per tile. The sort's radix passes then order the pairs by tile.
//! Every radix pass is stable and the pairs were written nearest first, so
//! each tile's splats come out nearest first. A last pass finds where each
//! tile's run of pairs starts and ends.
//!
//! Every frame, one workgroup per tile walks its run, a batch of
//! [`BATCH`] splats at a time loaded into workgroup memory, and each of its
//! invocations blends one pixel front to back, stopping once the pixel is
//! all but opaque. The resolve draw then writes the pixels to the splat
//! pass's colour and depth targets, as if the quads had been drawn.
//!
//! Each splat's ellipse, colour and depth are the engine's splat shader's
//! (`shader::get_splat_render_wgsl`), so the image matches the quads' up to
//! rounding: blending happens in `f32` and is rounded to the target once,
//! and a pixel stops once less than [`MIN_TRANSMITTANCE`] of the light
//! behind it would show.
//!
//! The pairs buffers start with room for [`PAIRS_PER_SPLAT`] pairs per
//! splat of the cloud. A view that makes more (splats close enough to cover
//! many tiles) draws the quads instead, decided on the GPU: the scan pass
//! writes the indirect arguments of the raster dispatch, the resolve draw
//! and the quad draw so that only one of them does anything. It also leaves
//! the pairs it wanted, which are read back without waiting; once they are
//! in, the next sort makes room for them (`SplatSorter::bin_tiles`).

/// Pixels along each side of a screen tile; a raster workgroup is one tile.
pub const TILE_SIZE: u32 = 16;
/// Splats one raster workgroup loads at a time.
pub const BATCH: u32 = 128;
/// The (tile, splat) pairs the binning makes room for, per splat of the
/// cloud.
pub const PAIRS_PER_SPLAT: u32 = 3;
/// A pixel stops blending once less light than this gets through.
pub const MIN_TRANSMITTANCE: f32 = 1e-4;
/// Raster invocations per tile: each blends a column of four pixels.
pub const RASTER_THREADS: u32 = 64;
const _: () = assert!(
    4 * RASTER_THREADS == TILE_SIZE * TILE_SIZE,
    "four pixels each"
);
const _: () = assert!(BATCH.is_multiple_of(RASTER_THREADS), "whole loads");

/// The screen tiles a `viewport` of pixels makes, across and down.
pub fn screen_tiles(viewport: [f32; 2]) -> [u32; 2] {
    viewport.map(|size| (size.max(1.0) as u32).div_ceil(TILE_SIZE))
}

/// Radix digits a tile number needs: an even number, so the pairs end in
/// the buffers they started in.
pub fn tile_digits(tiles: u32) -> u32 {
    if tiles <= 1 << 16 {
        2
    } else {
        4
    }
}

/// The pairs the binning makes room for with `count` splats when a view
/// has asked for `wanted`: [`PAIRS_PER_SPLAT`] each, or a quarter more
/// than wanted; but no more than one buffer of `u32`s holds, nor more tiles
/// of pairs than a dispatch has workgroups.
pub fn pair_capacity(count: u32, wanted: u32, largest_buffer: u64) -> u32 {
    let tiles_dispatchable = 65_535 * u64::from(super::sort::TILE);
    let wanted = u64::from(wanted);
    (u64::from(count.max(1)) * u64::from(PAIRS_PER_SPLAT))
        .max(wanted + wanted / 4)
        .min(largest_buffer / 4)
        .min(tiles_dispatchable) as u32
}

fn layout_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BufferBindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage(read_only: bool) -> wgpu::BufferBindingType {
    wgpu::BufferBindingType::Storage { read_only }
}

/// The binning and raster pipelines, made with the first sort that bins.
pub struct TileRasterizer {
    pub(super) bin_layout: wgpu::BindGroupLayout,
    pub(super) raster_layout: wgpu::BindGroupLayout,
    pub(super) bin_count: wgpu::ComputePipeline,
    pub(super) bin_scan: wgpu::ComputePipeline,
    pub(super) bin_write: wgpu::ComputePipeline,
    pub(super) tile_ranges: wgpu::ComputePipeline,
    pub(super) raster: wgpu::ComputePipeline,
}

impl TileRasterizer {
    pub fn new(device: &wgpu::Device) -> Self {
        let compute = wgpu::ShaderStages::COMPUTE;
        let uniform = wgpu::BufferBindingType::Uniform;
        // At most eight storage buffers each, the default limit.
        let bin_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Splat tile binning"),
            entries: &[
                layout_entry(0, compute, storage(true)),
                layout_entry(1, compute, storage(true)),
                layout_entry(2, compute, uniform),
                layout_entry(3, compute, storage(false)),
                layout_entry(4, compute, storage(false)),
                layout_entry(5, compute, storage(false)),
                layout_entry(6, compute, storage(false)),
                layout_entry(7, compute, storage(false)),
                layout_entry(8, compute, storage(false)),
            ],
        });
        let raster_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Splat tile raster"),
            entries: &[
                layout_entry(0, compute, storage(true)),
                layout_entry(1, compute, storage(true)),
                layout_entry(2, compute, uniform),
                layout_entry(3, compute, storage(true)),
                layout_entry(4, compute, storage(true)),
                layout_entry(5, compute, storage(false)),
                layout_entry(6, compute, storage(false)),
            ],
        });
        let pipeline = |source: &str, layout: &wgpu::BindGroupLayout, entry_point: &str| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(entry_point),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry_point),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            bin_count: pipeline(BIN_WGSL, &bin_layout, "bin_count"),
            bin_scan: pipeline(BIN_WGSL, &bin_layout, "bin_scan"),
            bin_write: pipeline(BIN_WGSL, &bin_layout, "bin_write"),
            tile_ranges: pipeline(BIN_WGSL, &bin_layout, "tile_ranges"),
            raster: pipeline(RASTER_WGSL, &raster_layout, "rasterize"),
            bin_layout,
            raster_layout,
        }
    }
}

/// The raster's output, shared by every splat entity: each pixel's
/// premultiplied colour and depth, a row of the viewport's width at a time.
/// Each entity's raster overwrites it and its resolve draw blends it in.
pub struct TileTarget {
    pub viewport: [u32; 2],
    pub(super) colors: wgpu::Buffer,
    pub(super) depths: wgpu::Buffer,
}

impl TileTarget {
    pub fn new(device: &wgpu::Device, viewport: [u32; 2]) -> Self {
        let pixels = u64::from(viewport[0].max(1)) * u64::from(viewport[1].max(1));
        let buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        Self {
            viewport,
            colors: buffer("Splat tile pixels", pixels * 16),
            depths: buffer("Splat tile depths", pixels * 4),
        }
    }
}

/// The resolve draw's bindings: the raster's pixels and the entity's
/// instance uniforms (for the viewport's width).
pub fn resolve_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let fragment = wgpu::ShaderStages::FRAGMENT;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Splat tile resolve"),
        entries: &[
            layout_entry(0, fragment, storage(true)),
            layout_entry(1, fragment, storage(true)),
            layout_entry(2, fragment, wgpu::BufferBindingType::Uniform),
        ],
    })
}

/// The resolve draw for a splat pass with these targets: a fullscreen
/// triangle that blends the raster's pixels into the colour target as the
/// quads would (premultiplied) and writes their depth.
pub fn create_resolve_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    color_formats: &[wgpu::TextureFormat],
    depth_format: Option<wgpu::TextureFormat>,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Splat tile resolve"),
        source: wgpu::ShaderSource::Wgsl(RESOLVE_WGSL.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Splat tile resolve"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let premultiplied = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    let targets: Vec<_> = color_formats
        .iter()
        .map(|&format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState {
                    color: premultiplied,
                    alpha: premultiplied,
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })
        })
        .collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Splat tile resolve"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &targets,
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        // As the quads do: the nearest splat's depth, for compositing with
        // meshes.
        depth_stencil: depth_format.map(|format| wgpu::DepthStencilState {
            format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The instance uniforms, splat layout and the draw's limits, as the sort
/// and the engine's splat shader have them.
macro_rules! common_wgsl {
    () => {
        r#"
struct InstanceUniforms {
    model: mat4x4<f32>,
    view_model: mat4x4<f32>,
    planes: array<vec4<f32>, 5>,
    camera_local: vec3<f32>,
    sh_degree: u32,
    count: u32,
    tiles: u32,
    pair_tiles: u32,
    pair_capacity: u32,
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
    viewport: vec2<f32>,
    screen_tiles: vec2<u32>,
    near: f32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

struct GaussianSplat {
    position: vec3<f32>,
    opacity: f32,
    scale: vec3<f32>,
    _pad0: f32,
    // 3DGS order: w, x, y, z.
    rotation: vec4<f32>,
    sh_dc: vec3<f32>,
    _pad1: f32,
};

const MIN_ALPHA: f32 = 0.0039215686; // 1 / 255
const MAX_ALPHA: f32 = 0.99;
const LOW_PASS: f32 = 0.3;
const MAX_AXIS: f32 = 4096.0;
const TILE_SIZE: u32 = 16u;
"#
    };
}

/// A splat's ellipse on screen, worked out as the engine's splat shader
/// works out its quad.
macro_rules! projection_wgsl {
    () => {
        r#"
@group(0) @binding(0) var<storage, read> splats: array<GaussianSplat>;
@group(0) @binding(2) var<uniform> instance: InstanceUniforms;

struct Projected {
    // The centre, in pixels from the viewport's bottom-left corner.
    centre: vec2<f32>,
    // For d a pixel centre less the centre, q = (dot(d, u), dot(d, v)) is
    // where it falls on the quad (the shader's offset), and the splat's
    // alpha there is opacity * exp(-dot(q, q)).
    u: vec2<f32>,
    v: vec2<f32>,
    // Half the ellipse's width and height where alpha reaches MIN_ALPHA.
    reach: vec2<f32>,
    // 0 for a splat the draw drops.
    opacity: f32,
    // dot(q, q) where alpha reaches MIN_ALPHA.
    extent2: f32,
    // The centre's depth in the depth target.
    depth: f32,
};

fn quat_to_mat3(q: vec4<f32>) -> mat3x3<f32> {
    let w = q.x; let x = q.y; let y = q.z; let z = q.w;
    let x2 = x + x; let y2 = y + y; let z2 = z + z;
    let xx = x * x2; let xy = x * y2; let xz = x * z2;
    let yy = y * y2; let yz = y * z2; let zz = z * z2;
    let wx = w * x2; let wy = w * y2; let wz = w * z2;
    return mat3x3<f32>(
        vec3<f32>(1.0 - (yy + zz), xy + wz, xz - wy),
        vec3<f32>(xy - wz, 1.0 - (xx + zz), yz + wx),
        vec3<f32>(xz + wy, yz - wx, 1.0 - (xx + yy)),
    );
}

fn project(i: u32) -> Projected {
    var out: Projected;
    out.opacity = 0.0;
    let splat = splats[i];
    let opacity = min(splat.opacity, MAX_ALPHA);
    if opacity < MIN_ALPHA {
        return out;
    }
    let view_position = instance.view * instance.model * vec4<f32>(splat.position, 1.0);
    let depth = -view_position.z;
    if depth <= instance.near {
        return out;
    }
    let clip = instance.projection * view_position;
    let ndc = clip.xy / clip.w;
    if abs(ndc.x) > 1.3 || abs(ndc.y) > 1.3 {
        return out;
    }

    let model3 = mat3x3<f32>(instance.model[0].xyz, instance.model[1].xyz, instance.model[2].xyz);
    let view3 = mat3x3<f32>(instance.view[0].xyz, instance.view[1].xyz, instance.view[2].xyz);
    let m = view3 * model3 * quat_to_mat3(splat.rotation);
    let axes = mat3x3<f32>(m[0] * splat.scale.x, m[1] * splat.scale.y, m[2] * splat.scale.z);

    let focal = vec2<f32>(instance.projection[0][0], instance.projection[1][1]) * instance.viewport * 0.5;
    let limit = 1.3 / vec2<f32>(instance.projection[0][0], instance.projection[1][1]);
    let slope = clamp(view_position.xy / depth, -limit, limit);
    let j0 = vec3<f32>(focal.x / depth, 0.0, focal.x * slope.x / depth);
    let j1 = vec3<f32>(0.0, focal.y / depth, focal.y * slope.y / depth);
    let r0 = vec3<f32>(dot(j0, axes[0]), dot(j0, axes[1]), dot(j0, axes[2]));
    let r1 = vec3<f32>(dot(j1, axes[0]), dot(j1, axes[1]), dot(j1, axes[2]));
    let a = dot(r0, r0) + LOW_PASS;
    let b = dot(r0, r1);
    let c = dot(r1, r1) + LOW_PASS;

    let mid = 0.5 * (a + c);
    let radius = length(vec2<f32>(0.5 * (a - c), b));
    let lambda1 = mid + radius;
    let lambda2 = max(mid - radius, 0.1);
    var direction = vec2<f32>(b, lambda1 - a);
    if dot(direction, direction) < 1e-12 {
        direction = vec2<f32>(1.0, 0.0);
    }
    direction = normalize(direction);
    let major = min(sqrt(2.0 * lambda1), MAX_AXIS) * direction;
    let minor = min(sqrt(2.0 * lambda2), MAX_AXIS) * vec2<f32>(direction.y, -direction.x);

    let extent2 = log(opacity / MIN_ALPHA);
    let extent = sqrt(extent2);
    out.centre = (ndc * 0.5 + 0.5) * instance.viewport;
    out.u = major / dot(major, major);
    out.v = minor / dot(minor, minor);
    out.reach = extent * vec2<f32>(length(vec2<f32>(major.x, minor.x)), length(vec2<f32>(major.y, minor.y)));
    out.opacity = opacity;
    out.extent2 = extent2;
    out.depth = clip.z / clip.w;
    return out;
}
"#
    };
}

/// Binning: count each splat's tiles, sum them, write the pairs; and, once
/// the radix passes have sorted them by tile, find each tile's run.
pub const BIN_WGSL: &str = concat!(
    common_wgsl!(),
    projection_wgsl!(),
    r#"
// The sort's CullState.
struct CullState {
    kept: u32,
    sorted_count: u32,
    sorted_tiles: u32,
    _pad: u32,
    draw: array<u32, 4>,
    quads: array<u32, 5>,
    pairs: u32,
    pair_tiles: u32,
    pairs_wanted: u32,
    raster: array<u32, 3>,
    resolve: array<u32, 4>,
    fallback: array<u32, 5>,
};

// The splats in view, farthest first.
@group(0) @binding(1) var<storage, read> sorted_indices: array<u32>;
@group(0) @binding(3) var<storage, read_write> state: CullState;
// Each splat in view's ellipse on screen, nearest splat first: three
// vec2s each (ellipse_of).
@group(0) @binding(4) var<storage, read_write> ellipses: array<vec2<f32>>;
// Each block's pairs, which the scan turns into where they start.
@group(0) @binding(5) var<storage, read_write> block_pairs: array<u32>;
// The (tile, splat) pairs, as two arrays.
@group(0) @binding(6) var<storage, read_write> pair_tiles: array<u32>;
@group(0) @binding(7) var<storage, read_write> pair_splats: array<u32>;
// Each tile's run of sorted pairs: where it starts and ends.
@group(0) @binding(8) var<storage, read_write> ranges: array<vec2<u32>>;

const HALF: u32 = 256u;
// Splats in view a count or write workgroup takes, eight per invocation
// (the sort's TILE).
const BLOCK: u32 = 2048u;
const QUADS_PER_INSTANCE: u32 = 256u;

var<workgroup> scan: array<u32, 256>;
var<workgroup> shared_count: u32;
var<workgroup> shared_base: u32;
// Splats reaching more than BIG tiles, whose rows of tiles bin_write's
// whole workgroup shares out: each one's place among the splats in view
// and where its pairs start; its first row of tiles and where its rows
// start among all theirs; and how many of its pairs are written.
const BIG: u32 = 32u;
const MAX_BIG: u32 = 512u;
var<workgroup> big_splats: array<vec2<u32>, 512>;
var<workgroup> big_rows: array<vec2<u32>, 512>;
var<workgroup> big_written: array<atomic<u32>, 512>;
var<workgroup> big_count: atomic<u32>;
var<workgroup> big_total: u32;

fn workgroup_scan(t: u32, value: u32) -> u32 {
    workgroupBarrier();
    scan[t] = value;
    for (var offset = 1u; offset < HALF; offset = offset << 1u) {
        workgroupBarrier();
        var below = 0u;
        if t >= offset {
            below = scan[t - offset];
        }
        workgroupBarrier();
        scan[t] += below;
    }
    workgroupBarrier();
    return scan[t];
}

// A splat's ellipse in pixels from the viewport's top left: the pixel
// centres p it reaches have dot(d, (a d.x + b d.y, b d.x + c d.y)) <= e
// for d = p - centre. None when e < 0.
struct Ellipse {
    centre: vec2<f32>,
    a: f32,
    b: f32,
    c: f32,
    e: f32,
};

fn ellipse_of(p: Projected) -> Ellipse {
    var out: Ellipse;
    out.e = -1.0;
    if p.opacity == 0.0 {
        return out;
    }
    out.centre = vec2<f32>(p.centre.x, instance.viewport.y - p.centre.y);
    out.a = p.u.x * p.u.x + p.v.x * p.v.x;
    // y runs down here, up in Projected.
    out.b = -(p.u.x * p.u.y + p.v.x * p.v.y);
    out.c = p.u.y * p.u.y + p.v.y * p.v.y;
    // A little more than the raster reaches, for rounding.
    out.e = p.extent2 * 1.0001 + 1e-4;
    return out;
}

fn store_ellipse(n: u32, el: Ellipse) {
    ellipses[3u * n] = el.centre;
    ellipses[3u * n + 1u] = vec2<f32>(el.a, el.b);
    ellipses[3u * n + 2u] = vec2<f32>(el.c, el.e);
}

fn load_ellipse(n: u32) -> Ellipse {
    let ab = ellipses[3u * n + 1u];
    let ce = ellipses[3u * n + 2u];
    return Ellipse(ellipses[3u * n], ab.x, ab.y, ce.x, ce.y);
}

// The first and one past the last of a run of pixels whose centres lie
// in [lo, hi] along an axis of `size` pixels, as tiles; empty when the
// first is not before the end.
fn tile_span(lo: f32, hi: f32, size: f32) -> vec2<u32> {
    let first = max(ceil(lo - 0.5), 0.0);
    let last = min(floor(hi - 0.5), size - 1.0);
    if first > last {
        return vec2<u32>(0u, 0u);
    }
    return vec2<u32>(u32(first) / TILE_SIZE, u32(last) / TILE_SIZE + 1u);
}

// The rows of tiles the ellipse reaches.
fn tile_rows(el: Ellipse) -> vec2<u32> {
    let det = el.a * el.c - el.b * el.b;
    if el.e < 0.0 || !(det > 0.0) {
        return vec2<u32>(0u, 0u);
    }
    let reach = sqrt(el.e * el.a / det);
    return tile_span(el.centre.y - reach, el.centre.y + reach, instance.viewport.y);
}

// The ellipse's leftmost and rightmost x at height dy from its centre.
fn ellipse_width(el: Ellipse, det: f32, dy: f32) -> vec2<f32> {
    let half_width = sqrt(max(el.a * el.e - det * dy * dy, 0.0));
    return vec2<f32>(-el.b * dy - half_width, -el.b * dy + half_width) / el.a;
}

// The tiles of row `row` the ellipse reaches: the extremes of its width
// over the row's pixel centres, which lie at the row's edges or where the
// ellipse is widest.
fn tile_columns(el: Ellipse, row: u32) -> vec2<u32> {
    let det = el.a * el.c - el.b * el.b;
    let reach = vec2<f32>(sqrt(el.e * el.c / det), sqrt(el.e * el.a / det));
    let top = max(f32(row * TILE_SIZE) + 0.5 - el.centre.y, -reach.y);
    let bottom = min(f32(row * TILE_SIZE + TILE_SIZE) - 0.5 - el.centre.y, reach.y);
    if top > bottom {
        return vec2<u32>(0u, 0u);
    }
    let at_top = ellipse_width(el, det, top);
    let at_bottom = ellipse_width(el, det, bottom);
    var lo = min(at_top.x, at_bottom.x);
    var hi = max(at_top.y, at_bottom.y);
    // Heights of the leftmost and rightmost points.
    let widest = el.b * reach.x / el.c;
    if widest >= top && widest <= bottom {
        lo = -reach.x;
    }
    if -widest >= top && -widest <= bottom {
        hi = reach.x;
    }
    return tile_span(el.centre.x + lo, el.centre.x + hi, instance.viewport.x);
}

// The tiles the ellipse reaches.
fn ellipse_tiles(el: Ellipse) -> u32 {
    let rows = tile_rows(el);
    var total = 0u;
    for (var row = rows.x; row < rows.y; row++) {
        let columns = tile_columns(el, row);
        total += columns.y - min(columns.x, columns.y);
    }
    return total;
}

// Splats in view, the same for the whole workgroup.
fn kept_count(t: u32) -> u32 {
    if t == 0u {
        shared_count = state.sorted_count;
    }
    return workgroupUniformLoad(&shared_count);
}

// One workgroup per block of BLOCK splats in view, nearest first: each
// one's tiles, and the block's total.
@compute @workgroup_size(256)
fn bin_count(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) t: u32,
) {
    let kept = kept_count(t);
    let first = group.x * BLOCK;
    if first >= kept {
        return;
    }
    var sum = 0u;
    for (var m = 0u; m < 8u; m++) {
        let n = first + 8u * t + m;
        if n < kept {
            let el = ellipse_of(project(sorted_indices[kept - 1u - n]));
            store_ellipse(n, el);
            sum += ellipse_tiles(el);
        }
    }
    let total = workgroup_scan(t, sum);
    if t == HALF - 1u {
        block_pairs[group.x] = total;
    }
}

// One workgroup: where each block's pairs start, the total, and the
// arguments of whichever draw it calls for.
@compute @workgroup_size(256)
fn bin_scan(@builtin(local_invocation_index) t: u32) {
    let blocks = (kept_count(t) + BLOCK - 1u) / BLOCK;
    var carry = 0u;
    for (var base = 0u; base < blocks; base += 4u * HALF) {
        var counts = array<u32, 4>(0u, 0u, 0u, 0u);
        var sum = 0u;
        for (var m = 0u; m < 4u; m++) {
            let n = base + 4u * t + m;
            if n < blocks {
                counts[m] = block_pairs[n];
            }
            sum += counts[m];
        }
        var running = carry + workgroup_scan(t, sum) - sum;
        for (var m = 0u; m < 4u; m++) {
            let n = base + 4u * t + m;
            if n < blocks {
                block_pairs[n] = running;
            }
            running += counts[m];
        }
        carry += scan[HALF - 1u];
    }
    if t != 0u {
        return;
    }
    let fits = carry <= instance.pair_capacity;
    let pairs = select(0u, carry, fits);
    state.pairs_wanted = carry;
    state.pairs = pairs;
    state.pair_tiles = (pairs + BLOCK - 1u) / BLOCK;
    let raster = u32(pairs > 0u);
    state.raster[0] = instance.screen_tiles.x * raster;
    state.raster[1] = instance.screen_tiles.y;
    state.raster[2] = 1u;
    state.resolve[0] = 3u;
    state.resolve[1] = raster;
    state.resolve[2] = 0u;
    state.resolve[3] = 0u;
    // Too many pairs: draw the quads instead.
    state.fallback[0] = 6u * QUADS_PER_INSTANCE;
    state.fallback[1] = select(state.quads[1], 0u, fits);
    state.fallback[2] = 0u;
    state.fallback[3] = 0u;
    state.fallback[4] = 0u;
}

// One workgroup per block, as bin_count: each splat's pairs, in order.
@compute @workgroup_size(256)
fn bin_write(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) t: u32,
) {
    let kept = kept_count(t);
    if t == 0u {
        shared_base = state.pairs;
    }
    let first = group.x * BLOCK;
    // No pairs: none fit, or none to write.
    if workgroupUniformLoad(&shared_base) == 0u || first >= kept {
        return;
    }
    if t == 0u {
        atomicStore(&big_count, 0u);
    }
    var tiles = array<u32, 8>(0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u);
    var sum = 0u;
    for (var m = 0u; m < 8u; m++) {
        let n = first + 8u * t + m;
        if n < kept {
            tiles[m] = ellipse_tiles(load_ellipse(n));
        }
        sum += tiles[m];
    }
    var at = block_pairs[group.x] + workgroup_scan(t, sum) - sum;
    for (var m = 0u; m < 8u; m++) {
        let n = first + 8u * t + m;
        if tiles[m] == 0u {
            continue;
        }
        if tiles[m] > BIG {
            let slot = atomicAdd(&big_count, 1u);
            if slot < MAX_BIG {
                big_splats[slot] = vec2<u32>(n, at);
                at += tiles[m];
                continue;
            }
        }
        let el = load_ellipse(n);
        let rows = tile_rows(el);
        let splat = sorted_indices[kept - 1u - n];
        for (var row = rows.x; row < rows.y; row++) {
            let columns = tile_columns(el, row);
            for (var column = columns.x; column < columns.y; column++) {
                pair_tiles[at] = row * instance.screen_tiles.x + column;
                pair_splats[at] = splat;
                at += 1u;
            }
        }
    }

    // The big splats' rows of tiles, one per invocation at a time. A
    // splat's pairs may come in any order: they are for different tiles.
    workgroupBarrier();
    if t == 0u {
        big_total = min(atomicLoad(&big_count), MAX_BIG);
    }
    let bigs = workgroupUniformLoad(&big_total);
    if bigs == 0u {
        return;
    }
    var rows_here = array<vec2<u32>, 2>(vec2<u32>(0u, 0u), vec2<u32>(0u, 0u));
    for (var j = 0u; j < 2u; j++) {
        let b = 2u * t + j;
        if b < bigs {
            rows_here[j] = tile_rows(load_ellipse(big_splats[b].x));
            atomicStore(&big_written[b], 0u);
        }
    }
    let row_counts = vec2<u32>(rows_here[0].y - rows_here[0].x, rows_here[1].y - rows_here[1].x);
    let pair_rows = row_counts.x + row_counts.y;
    let rows_before = workgroup_scan(t, pair_rows) - pair_rows;
    let total_rows = scan[HALF - 1u];
    for (var j = 0u; j < 2u; j++) {
        let b = 2u * t + j;
        if b < bigs {
            big_rows[b] = vec2<u32>(rows_here[j].x, rows_before + select(0u, row_counts.x, j == 1u));
        }
    }
    workgroupBarrier();
    for (var item = t; item < total_rows; item += HALF) {
        // The last big splat whose rows start at or before the item.
        var lo = 0u;
        var hi = bigs - 1u;
        while lo < hi {
            let mid = (lo + hi + 1u) / 2u;
            if big_rows[mid].y <= item {
                lo = mid;
            } else {
                hi = mid - 1u;
            }
        }
        let big = big_splats[lo];
        let el = load_ellipse(big.x);
        let row = big_rows[lo].x + item - big_rows[lo].y;
        let columns = tile_columns(el, row);
        if columns.x >= columns.y {
            continue;
        }
        let splat = sorted_indices[kept - 1u - big.x];
        var place = big.y + atomicAdd(&big_written[lo], columns.y - columns.x);
        for (var column = columns.x; column < columns.y; column++) {
            pair_tiles[place] = row * instance.screen_tiles.x + column;
            pair_splats[place] = splat;
            place += 1u;
        }
    }
}

// The first sorted pair whose tile is at least `tile`.
fn first_pair(tile: u32, pairs: u32) -> u32 {
    var lo = 0u;
    var hi = pairs;
    while lo < hi {
        let mid = (lo + hi) / 2u;
        if pair_tiles[mid] < tile {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

// One invocation per screen tile: its run of the sorted pairs.
@compute @workgroup_size(256)
fn tile_ranges(@builtin(global_invocation_id) id: vec3<u32>) {
    let tile = id.x;
    if tile >= instance.screen_tiles.x * instance.screen_tiles.y {
        return;
    }
    let pairs = state.pairs;
    ranges[tile] = vec2<u32>(first_pair(tile, pairs), first_pair(tile + 1u, pairs));
}
"#
);

/// The raster: one workgroup per screen tile, each invocation a column of
/// four of its pixels.
pub const RASTER_WGSL: &str = concat!(
    common_wgsl!(),
    projection_wgsl!(),
    r#"
// The sorted pairs' splats, each tile's run nearest first.
@group(0) @binding(1) var<storage, read> tile_splats: array<u32>;
@group(0) @binding(3) var<storage, read> ranges: array<vec2<u32>>;
// Each splat's colour for this view, written by the sort: sRGB, in [0, 1].
@group(0) @binding(4) var<storage, read> colors: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> pixel_colors: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> pixel_depths: array<f32>;

const BATCH: u32 = 128u;
const THREADS: u32 = 64u;
const MIN_TRANSMITTANCE: f32 = 1e-4;

// A batch of projected splats: centre and (depth, extent2); the axes'
// u and v; linear colour and opacity.
var<workgroup> batch_centres: array<vec4<f32>, 128>;
var<workgroup> batch_axes: array<vec4<f32>, 128>;
var<workgroup> batch_colors: array<vec4<f32>, 128>;
var<workgroup> run: vec2<u32>;
var<workgroup> finished: atomic<u32>;
var<workgroup> all_finished: u32;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// Each invocation blends four pixels, a column of four rows, so that each
// splat read from workgroup memory serves four pixels; 32 invocations in a
// row blend a 16 x 8 half of the tile.
@compute @workgroup_size(64)
fn rasterize(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) t: u32,
) {
    let size = vec2<u32>(instance.viewport);
    let first = group.xy * TILE_SIZE + vec2<u32>(t & 15u, 4u * (t >> 4u));
    let rows = vec4<u32>(0u, 1u, 2u, 3u);
    let inside = vec4<bool>(first.x < size.x) & (vec4<u32>(first.y) + rows < vec4<u32>(size.y));
    if t == 0u {
        run = ranges[group.y * instance.screen_tiles.x + group.x];
        atomicStore(&finished, 0u);
    }
    let range = workgroupUniformLoad(&run);
    // The first pixel's centre, in pixels from the bottom left as the
    // centres are; the others are the next three below it.
    let p = vec2<f32>(f32(first.x) + 0.5, instance.viewport.y - (f32(first.y) + 0.5));
    let below = vec4<f32>(rows);

    var transmittance = vec4<f32>(1.0);
    var red = vec4<f32>(0.0);
    var green = vec4<f32>(0.0);
    var blue = vec4<f32>(0.0);
    var depth = vec4<f32>(1.0);
    var hit = vec4<bool>(false);
    var done = !inside;
    var finished_here = all(done);
    if finished_here {
        atomicAdd(&finished, 1u);
    }
    for (var base = range.x; base < range.y; base += BATCH) {
        if t == 0u {
            all_finished = atomicLoad(&finished);
        }
        if workgroupUniformLoad(&all_finished) == THREADS {
            break;
        }
        for (var j = 0u; j < BATCH / THREADS; j++) {
            let slot = j * THREADS + t;
            let n = base + slot;
            if n < range.y {
                let i = tile_splats[n];
                let s = project(i);
                batch_centres[slot] = vec4<f32>(s.centre, s.depth, s.extent2);
                batch_axes[slot] = vec4<f32>(s.u, s.v);
                batch_colors[slot] = vec4<f32>(srgb_to_linear(colors[i].rgb), s.opacity);
            }
        }
        workgroupBarrier();
        if !finished_here {
            let count = min(BATCH, range.y - base);
            for (var k = 0u; k < count; k++) {
                let centre = batch_centres[k];
                let axes = batch_axes[k];
                let d = p - centre.xy;
                // Where each pixel falls on the quad.
                let qx = vec4<f32>(dot(d, axes.xy)) - below * axes.y;
                let qy = vec4<f32>(dot(d, axes.zw)) - below * axes.w;
                let r2 = qx * qx + qy * qy;
                let reached = (r2 <= vec4<f32>(centre.w)) & !done;
                if !any(reached) {
                    continue;
                }
                let c = batch_colors[k];
                let alpha = c.w * exp(-r2);
                let blend = reached & (alpha >= vec4<f32>(MIN_ALPHA));
                let a = select(vec4<f32>(0.0), alpha, blend);
                depth = select(depth, vec4<f32>(centre.z), blend & !hit);
                hit = hit | blend;
                let weight = transmittance * a;
                red += weight * c.r;
                green += weight * c.g;
                blue += weight * c.b;
                transmittance *= 1.0 - a;
                done = done | (transmittance < vec4<f32>(MIN_TRANSMITTANCE));
                if all(done) {
                    finished_here = true;
                    atomicAdd(&finished, 1u);
                    break;
                }
            }
        }
        workgroupBarrier();
    }
    for (var m = 0u; m < 4u; m++) {
        if inside[m] {
            let at = (first.y + rows[m]) * size.x + first.x;
            pixel_colors[at] = vec4<f32>(red[m], green[m], blue[m], 1.0 - transmittance[m]);
            pixel_depths[at] = depth[m];
        }
    }
}
"#
);

/// The resolve draw: a fullscreen triangle that hands each pixel the
/// raster's colour (premultiplied) and depth.
pub const RESOLVE_WGSL: &str = concat!(
    common_wgsl!(),
    r#"
@group(0) @binding(0) var<storage, read> pixel_colors: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> pixel_depths: array<f32>;
@group(0) @binding(2) var<uniform> instance: InstanceUniforms;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

struct Resolved {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> Resolved {
    let size = vec2<u32>(instance.viewport);
    let pixel = vec2<u32>(position.xy);
    if any(pixel >= size) {
        discard;
    }
    let at = pixel.y * size.x + pixel.x;
    let color = pixel_colors[at];
    // No splat reached the pixel: the quads would have left it alone.
    if color.a == 0.0 {
        discard;
    }
    return Resolved(color, pixel_depths[at]);
}
"#
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_tiles_cover_the_viewport() {
        assert_eq!(screen_tiles([2560.0, 1440.0]), [160, 90]);
        assert_eq!(screen_tiles([2561.0, 1.0]), [161, 1]);
        assert_eq!(screen_tiles([0.0, 0.0]), [1, 1]);
        assert_eq!((tile_digits(1 << 16), tile_digits((1 << 16) + 1)), (2, 4));
    }

    #[test]
    fn pair_capacity_fits_buffers_and_dispatches() {
        assert_eq!(pair_capacity(1000, 0, u64::MAX), 1000 * PAIRS_PER_SPLAT);
        assert_eq!(pair_capacity(1000, 8000, u64::MAX), 10_000);
        assert_eq!(pair_capacity(1000, 0, 400), 100);
        let most = 65_535 * super::super::sort::TILE;
        assert_eq!(pair_capacity(u32::MAX, 0, u64::MAX), most);
        assert_eq!(pair_capacity(1, u32::MAX, u64::MAX), most);
    }

    /// The constants the shaders share with the code.
    #[test]
    fn shader_constants_match() {
        let tile = format!("const TILE_SIZE: u32 = {TILE_SIZE}u;");
        for source in [BIN_WGSL, RASTER_WGSL, RESOLVE_WGSL] {
            assert!(source.contains(&tile));
        }
        assert!(BIN_WGSL.contains(&format!(
            "const BLOCK: u32 = {}u;",
            super::super::sort::TILE
        )));
        assert!(BIN_WGSL.contains(&format!(
            "const QUADS_PER_INSTANCE: u32 = {}u;",
            super::super::sort::QUADS_PER_INSTANCE
        )));
        assert!(RASTER_WGSL.contains(&format!("const BATCH: u32 = {BATCH}u;")));
        assert!(RASTER_WGSL.contains(&format!("const THREADS: u32 = {RASTER_THREADS}u;")));
        assert!(RASTER_WGSL.contains(&format!("@workgroup_size({RASTER_THREADS})")));
        assert!(RASTER_WGSL.contains(&format!(
            "const MIN_TRANSMITTANCE: f32 = {MIN_TRANSMITTANCE:e};"
        )));
    }
}
