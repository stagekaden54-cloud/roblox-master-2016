//! Studworks desktop client: day/night sky, grass ground, jump/land SFX.
//!
//! Assets (from repo root):
//!   content/sky/null_plainsky512_*.jpg, sun.jpg, moon.jpg
//!   content/textures/Grass_Texture.jpg
//!   content/sounds/action_jump.mp3, action_jump_land.mp3
//!
//! Controls:
//!   Arrow keys  — look around
//!   N / M       — night / midday
//!   [ / ]       — scrub time
//!   Space       — pause auto day cycle
//!   J           — jump SFX
//!   L           — land SFX
//!   Escape      — quit
//!
//! Pass `--headless` for the loopback session demo without a window.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use studworks_engine_core::Transform;
use studworks_net_proto::{ClientMessage, ClientView, Session};
use studworks_player_system::PlayerId;
use winit::{
    dpi::LogicalSize,
    event::{Event, KeyEvent, WindowEvent},
    event_loop::EventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::WindowBuilder,
};

const SKY_WGSL: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    tint: vec4<f32>,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var sky_texture: texture_cube<f32>;
@group(0) @binding(2) var sky_sampler: sampler;
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) direction: vec3<f32>,
};
@vertex
fn vs_main(@location(0) position: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    var clip = uniforms.view_proj * vec4<f32>(position, 1.0);
    out.clip_position = vec4<f32>(clip.xy, clip.w, clip.w);
    out.direction = position;
    return out;
}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let base = textureSample(sky_texture, sky_sampler, normalize(in.direction));
    return vec4<f32>(base.rgb * uniforms.tint.rgb, 1.0);
}
"#;

const GROUND_WGSL: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    tint: vec4<f32>,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var ground_texture: texture_2d<f32>;
@group(0) @binding(2) var ground_sampler: sampler;
struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    return out;
}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let base = textureSample(ground_texture, ground_sampler, in.uv);
    return vec4<f32>(base.rgb * uniforms.tint.rgb, 1.0);
}
"#;

const BILLBOARD_WGSL: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    color_mul: vec4<f32>,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var sprite_texture: texture_2d<f32>;
@group(0) @binding(2) var sprite_sampler: sampler;
struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    var clip = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.clip_position = vec4<f32>(clip.xy, clip.w * 0.999, clip.w);
    out.uv = in.uv;
    return out;
}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let sample = textureSample(sprite_texture, sprite_sampler, in.uv);
    let alpha = max(sample.a, max(sample.r, max(sample.g, sample.b)));
    if (alpha < 0.05) { discard; }
    return vec4<f32>(sample.rgb * uniforms.color_mul.rgb, alpha * uniforms.color_mul.a);
}
"#;

fn skybox_vertices() -> Vec<[f32; 3]> {
    let faces: [[[f32; 3]; 6]; 6] = [
        [
            [1.0, -1.0, -1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
        ],
        [
            [-1.0, -1.0, 1.0],
            [-1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, 1.0, 1.0],
        ],
        [
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ],
        [
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ],
        [
            [1.0, -1.0, 1.0],
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
        ],
        [
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [-1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
        ],
    ];
    faces.into_iter().flatten().collect()
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    position: [f32; 3],
    uv: [f32; 2],
}

fn ground_vertices(half: f32, tiles: f32) -> Vec<MeshVertex> {
    [
        ([-half, 0.0, -half], [0.0, 0.0]),
        ([half, 0.0, -half], [tiles, 0.0]),
        ([half, 0.0, half], [tiles, tiles]),
        ([-half, 0.0, -half], [0.0, 0.0]),
        ([half, 0.0, half], [tiles, tiles]),
        ([-half, 0.0, half], [0.0, tiles]),
    ]
    .into_iter()
    .map(|(position, uv)| MeshVertex { position, uv })
    .collect()
}

fn billboard_quad() -> Vec<MeshVertex> {
    [
        ([-0.5, -0.5, 0.0], [0.0, 1.0]),
        ([0.5, -0.5, 0.0], [1.0, 1.0]),
        ([0.5, 0.5, 0.0], [1.0, 0.0]),
        ([-0.5, -0.5, 0.0], [0.0, 1.0]),
        ([0.5, 0.5, 0.0], [1.0, 0.0]),
        ([-0.5, 0.5, 0.0], [0.0, 0.0]),
    ]
    .into_iter()
    .map(|(position, uv)| MeshVertex { position, uv })
    .collect()
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniforms {
    view_proj: [[f32; 4]; 4],
    tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GroundUniforms {
    view_proj: [[f32; 4]; 4],
    tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BillboardUniforms {
    view_proj: [[f32; 4]; 4],
    color_mul: [f32; 4],
}

fn find_content_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("content"),
        PathBuf::from("../content"),
        PathBuf::from("../../content"),
    ];
    candidates.into_iter().find(|p| p.is_dir())
}

fn load_sky_faces(sky_dir: &Path) -> Result<Vec<image::RgbaImage>, String> {
    let names = [
        "null_plainsky512_rt.jpg",
        "null_plainsky512_lf.jpg",
        "null_plainsky512_up.jpg",
        "null_plainsky512_dn.jpg",
        "null_plainsky512_ft.jpg",
        "null_plainsky512_bk.jpg",
    ];
    let mut faces = Vec::with_capacity(6);
    for name in names {
        let path = sky_dir.join(name);
        let img = image::open(&path)
            .map_err(|e| format!("failed to open {}: {e}", path.display()))?
            .to_rgba8();
        faces.push(img);
    }
    Ok(faces)
}

fn procedural_sky_faces(size: u32) -> Vec<image::RgbaImage> {
    let mut faces = Vec::with_capacity(6);
    for face in 0..6 {
        let mut img = image::RgbaImage::new(size, size);
        for y in 0..size {
            for x in 0..size {
                let u = (x as f32 / (size - 1) as f32) * 2.0 - 1.0;
                let v = (y as f32 / (size - 1) as f32) * 2.0 - 1.0;
                let dir = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                }
                .normalize();
                let t = (dir.y * 0.5 + 0.5).clamp(0.0, 1.0);
                let r = (0.45 + 0.35 * (1.0 - t)) * 255.0;
                let g = (0.60 + 0.25 * (1.0 - t * 0.5)) * 255.0;
                let b = (0.85 + 0.10 * t) * 255.0;
                img.put_pixel(x, y, image::Rgba([r as u8, g as u8, b as u8, 255]));
            }
        }
        faces.push(img);
    }
    faces
}

fn load_rgba_or_color(path: &Path, color: [u8; 4]) -> image::RgbaImage {
    match image::open(path) {
        Ok(img) => img.to_rgba8(),
        Err(_) => {
            let mut img = image::RgbaImage::new(64, 64);
            for p in img.pixels_mut() {
                *p = image::Rgba(color);
            }
            img
        }
    }
}

fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    img: &image::RgbaImage,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let (w, h) = img.dimensions();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        img.as_raw(),
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn sky_tint(time: f32) -> [f32; 4] {
    let t = time.rem_euclid(1.0);
    let day = [1.0, 1.0, 1.0, 1.0];
    let dawn = [1.0, 0.65, 0.45, 1.0];
    let dusk = [1.0, 0.45, 0.35, 1.0];
    let night = [0.08, 0.10, 0.22, 1.0];
    let lerp = |a: [f32; 4], b: [f32; 4], u: f32| -> [f32; 4] {
        [
            a[0] + (b[0] - a[0]) * u,
            a[1] + (b[1] - a[1]) * u,
            a[2] + (b[2] - a[2]) * u,
            1.0,
        ]
    };
    if t < 0.20 {
        lerp(night, dawn, (t / 0.20).clamp(0.0, 1.0))
    } else if t < 0.30 {
        lerp(dawn, day, ((t - 0.20) / 0.10).clamp(0.0, 1.0))
    } else if t < 0.70 {
        day
    } else if t < 0.80 {
        lerp(day, dusk, ((t - 0.70) / 0.10).clamp(0.0, 1.0))
    } else if t < 0.90 {
        lerp(dusk, night, ((t - 0.80) / 0.10).clamp(0.0, 1.0))
    } else {
        night
    }
}

fn sun_direction(time: f32) -> Vec3 {
    let angle = (time.rem_euclid(1.0) - 0.25) * std::f32::consts::TAU;
    Vec3::new(angle.cos(), angle.sin(), 0.15).normalize()
}

struct Sfx {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sounds_dir: Option<PathBuf>,
}

impl Sfx {
    fn new(content: Option<&Path>) -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let sounds_dir = content.map(|c| c.join("sounds")).filter(|p| p.is_dir());
        Some(Self {
            _stream: stream,
            handle,
            sounds_dir,
        })
    }

    fn play(&self, file: &str) {
        let Some(dir) = &self.sounds_dir else {
            log::warn!("no sounds dir; skip {file}");
            return;
        };
        let path = dir.join(file);
        match File::open(&path) {
            Ok(f) => match Decoder::new(BufReader::new(f)) {
                Ok(source) => match Sink::try_new(&self.handle) {
                    Ok(sink) => {
                        sink.append(source);
                        sink.detach();
                    }
                    Err(e) => log::warn!("sink: {e}"),
                },
                Err(e) => log::warn!("decode {}: {e}", path.display()),
            },
            Err(e) => log::warn!("open {}: {e}", path.display()),
        }
    }
}

struct CelestialSprite {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    uniform_buffer: wgpu::Buffer,
}

struct WorldRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: winit::dpi::PhysicalSize<u32>,
    depth_view: wgpu::TextureView,
    sky_pipeline: wgpu::RenderPipeline,
    sky_vertex_buffer: wgpu::Buffer,
    sky_vertex_count: u32,
    sky_uniform_buffer: wgpu::Buffer,
    sky_bind_group: wgpu::BindGroup,
    ground_pipeline: wgpu::RenderPipeline,
    ground_vertex_buffer: wgpu::Buffer,
    ground_vertex_count: u32,
    ground_uniform_buffer: wgpu::Buffer,
    ground_bind_group: wgpu::BindGroup,
    billboard_pipeline: wgpu::RenderPipeline,
    billboard_vertex_buffer: wgpu::Buffer,
    billboard_vertex_count: u32,
    sun: CelestialSprite,
    moon: CelestialSprite,
    yaw: f32,
    pitch: f32,
    time_of_day: f32,
    auto_cycle: bool,
    last_tick: Instant,
    sfx: Option<Sfx>,
}

impl WorldRenderer {
    fn create_depth(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
    ) -> wgpu::TextureView {
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        depth.create_view(&wgpu::TextureViewDescriptor::default())
    }

    async fn new(window: Arc<winit::window::Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });
        let surface = instance
            .create_surface(window.clone())
            .expect("create surface");
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .expect("no suitable GPU adapter");
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("studworks-device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                },
                None,
            )
            .await
            .expect("request device");

        let surface_caps = surface.get_capabilities(&adapter);
        let format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: surface_caps.present_modes[0],
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let depth_view = Self::create_depth(&device, &config);

        let content = find_content_root();
        let sky_dir = content.as_ref().map(|c| c.join("sky"));
        let (faces, source) = match &sky_dir {
            Some(dir) if dir.is_dir() => match load_sky_faces(dir) {
                Ok(f) => {
                    log::info!("loaded skybox from {}", dir.display());
                    (f, "content/sky")
                }
                Err(e) => {
                    log::warn!("sky load failed ({e}); procedural");
                    (procedural_sky_faces(256), "procedural")
                }
            },
            _ => {
                log::warn!("content/sky missing; procedural");
                (procedural_sky_faces(256), "procedural")
            }
        };
        log::info!("sky source: {source}");

        let (face_w, face_h) = faces[0].dimensions();
        let cubemap = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky-cubemap"),
            size: wgpu::Extent3d {
                width: face_w,
                height: face_h,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (layer, face) in faces.iter().enumerate() {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &cubemap,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                face.as_raw(),
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * face_w),
                    rows_per_image: Some(face_h),
                },
                wgpu::Extent3d {
                    width: face_w,
                    height: face_h,
                    depth_or_array_layers: 1,
                },
            );
        }
        let cubemap_view = cubemap.create_view(&wgpu::TextureViewDescriptor {
            label: Some("sky-cubemap-view"),
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clamp-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let repeat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("repeat-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let sky_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-uniforms"),
            size: std::mem::size_of::<SkyUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sky_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky-bg"),
            layout: &sky_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sky_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&cubemap_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&clamp_sampler),
                },
            ],
        });
        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky-shader"),
            source: wgpu::ShaderSource::Wgsl(SKY_WGSL.into()),
        });
        let sky_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky-pl"),
            bind_group_layouts: &[&sky_bgl],
            push_constant_ranges: &[],
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky-pipeline"),
            layout: Some(&sky_pl),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let sky_verts = skybox_vertices();
        let sky_vertex_count = sky_verts.len() as u32;
        let sky_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-vb"),
            size: (sky_verts.len() * 12) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&sky_vertex_buffer, 0, bytemuck::cast_slice(&sky_verts));

        let grass_path = content
            .as_ref()
            .map(|c| c.join("textures/Grass_Texture.jpg"))
            .unwrap_or_else(|| PathBuf::from("Grass_Texture.jpg"));
        let grass_img = load_rgba_or_color(&grass_path, [60, 120, 50, 255]);
        if grass_path.is_file() {
            log::info!("loaded ground texture {}", grass_path.display());
        } else {
            log::warn!("Grass_Texture.jpg missing; solid green ground");
        }
        let (_grass_tex, grass_view) = upload_texture(&device, &queue, &grass_img, "grass");

        let ground_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground-uniforms"),
            size: std::mem::size_of::<GroundUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ground_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ground-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let ground_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground-bg"),
            layout: &ground_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ground_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&grass_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&repeat_sampler),
                },
            ],
        });
        let ground_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ground-shader"),
            source: wgpu::ShaderSource::Wgsl(GROUND_WGSL.into()),
        });
        let ground_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ground-pl"),
            bind_group_layouts: &[&ground_bgl],
            push_constant_ranges: &[],
        });
        let ground_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ground-pipeline"),
            layout: Some(&ground_pl),
            vertex: wgpu::VertexState {
                module: &ground_shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &ground_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let gverts = ground_vertices(40.0, 16.0);
        let ground_vertex_count = gverts.len() as u32;
        let ground_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground-vb"),
            size: (gverts.len() * std::mem::size_of::<MeshVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ground_vertex_buffer, 0, bytemuck::cast_slice(&gverts));

        let billboard_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("billboard-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let billboard_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("billboard-shader"),
            source: wgpu::ShaderSource::Wgsl(BILLBOARD_WGSL.into()),
        });
        let billboard_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("billboard-pl"),
            bind_group_layouts: &[&billboard_bgl],
            push_constant_ranges: &[],
        });
        let billboard_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("billboard-pipeline"),
            layout: Some(&billboard_pl),
            vertex: wgpu::VertexState {
                module: &billboard_shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &billboard_shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let quad = billboard_quad();
        let billboard_vertex_count = quad.len() as u32;
        let billboard_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("billboard-vb"),
            size: (quad.len() * std::mem::size_of::<MeshVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&billboard_vertex_buffer, 0, bytemuck::cast_slice(&quad));

        let make_sprite = |name: &str, filename: &str| -> CelestialSprite {
            let path = sky_dir
                .as_ref()
                .map(|d| d.join(filename))
                .unwrap_or_else(|| PathBuf::from(filename));
            let img = load_rgba_or_color(&path, [255, 255, 255, 255]);
            let (texture, view) = upload_texture(&device, &queue, &img, name);
            let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("{name}-uniforms")),
                size: std::mem::size_of::<BillboardUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("{name}-bg")),
                layout: &billboard_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&clamp_sampler),
                    },
                ],
            });
            CelestialSprite {
                _texture: texture,
                bind_group,
                uniform_buffer,
            }
        };
        let sun = make_sprite("sun", "sun.jpg");
        let moon = make_sprite("moon", "moon.jpg");

        let sfx = Sfx::new(content.as_deref());
        if sfx.is_some() {
            log::info!("audio output ready (J=jump L=land)");
        } else {
            log::warn!("audio unavailable");
        }

        Self {
            surface,
            device,
            queue,
            config,
            size,
            depth_view,
            sky_pipeline,
            sky_vertex_buffer,
            sky_vertex_count,
            sky_uniform_buffer,
            sky_bind_group,
            ground_pipeline,
            ground_vertex_buffer,
            ground_vertex_count,
            ground_uniform_buffer,
            ground_bind_group,
            billboard_pipeline,
            billboard_vertex_buffer,
            billboard_vertex_count,
            sun,
            moon,
            yaw: 0.0,
            pitch: -0.25,
            time_of_day: 0.4,
            auto_cycle: true,
            last_tick: Instant::now(),
            sfx,
        }
    }

    fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.size = new_size;
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);
            self.depth_view = Self::create_depth(&self.device, &self.config);
        }
    }

    fn tick_time(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32();
        self.last_tick = now;
        if self.auto_cycle {
            self.time_of_day = (self.time_of_day + dt / 120.0).rem_euclid(1.0);
        }
    }

    fn play_jump(&self) {
        if let Some(sfx) = &self.sfx {
            sfx.play("action_jump.mp3");
        }
    }

    fn play_land(&self) {
        if let Some(sfx) = &self.sfx {
            sfx.play("action_jump_land.mp3");
        }
    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        self.tick_time();
        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        let proj = Mat4::perspective_rh(55f32.to_radians(), aspect, 0.1, 200.0);

        let eye = Vec3::new(0.0, 1.8, 8.0);
        let orient = Mat4::from_rotation_y(self.yaw) * Mat4::from_rotation_x(self.pitch);
        let forward = orient.transform_vector3(Vec3::new(0.0, 0.0, -1.0));
        let view = Mat4::look_to_rh(eye, forward, Vec3::Y);
        let view_proj = proj * view;

        let sky_view = orient.inverse();
        let sky_vp = proj * sky_view;

        let tint = sky_tint(self.time_of_day);
        self.queue.write_buffer(
            &self.sky_uniform_buffer,
            0,
            bytemuck::bytes_of(&SkyUniforms {
                view_proj: sky_vp.to_cols_array_2d(),
                tint,
            }),
        );
        self.queue.write_buffer(
            &self.ground_uniform_buffer,
            0,
            bytemuck::bytes_of(&GroundUniforms {
                view_proj: view_proj.to_cols_array_2d(),
                tint,
            }),
        );

        let sun_dir = sun_direction(self.time_of_day);
        let moon_dir = -sun_dir;
        let sun_elev = sun_dir.y;
        let moon_elev = moon_dir.y;
        let right = Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x).normalize();
        let up = Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y).normalize();

        let write_sprite =
            |sprite: &CelestialSprite, dir: Vec3, size: f32, color: [f32; 4], visible: bool| {
                if !visible {
                    return;
                }
                let center = eye + dir * 40.0;
                let model = Mat4::from_cols(
                    (right * size).extend(0.0),
                    (up * size).extend(0.0),
                    Vec3::ZERO.extend(0.0),
                    center.extend(1.0),
                );
                let uniforms = BillboardUniforms {
                    view_proj: (view_proj * model).to_cols_array_2d(),
                    color_mul: color,
                };
                self.queue
                    .write_buffer(&sprite.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
            };
        write_sprite(
            &self.sun,
            sun_dir,
            3.0,
            [1.0, 0.95, 0.8, (sun_elev * 2.0).clamp(0.0, 1.0)],
            sun_elev > -0.05,
        );
        write_sprite(
            &self.moon,
            moon_dir,
            2.0,
            [0.85, 0.9, 1.0, (moon_elev * 2.0).clamp(0.0, 1.0)],
            moon_elev > -0.05,
        );

        let clear = wgpu::Color {
            r: (tint[0] * 0.35) as f64,
            g: (tint[1] * 0.45) as f64,
            b: (tint[2] * 0.65) as f64,
            a: 1.0,
        };
        let output = self.surface.get_current_texture()?;
        let frame_view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.sky_bind_group, &[]);
            pass.set_vertex_buffer(0, self.sky_vertex_buffer.slice(..));
            pass.draw(0..self.sky_vertex_count, 0..1);

            pass.set_pipeline(&self.ground_pipeline);
            pass.set_bind_group(0, &self.ground_bind_group, &[]);
            pass.set_vertex_buffer(0, self.ground_vertex_buffer.slice(..));
            pass.draw(0..self.ground_vertex_count, 0..1);

            pass.set_pipeline(&self.billboard_pipeline);
            pass.set_vertex_buffer(0, self.billboard_vertex_buffer.slice(..));
            if sun_elev > -0.05 {
                pass.set_bind_group(0, &self.sun.bind_group, &[]);
                pass.draw(0..self.billboard_vertex_count, 0..1);
            }
            if moon_elev > -0.05 {
                pass.set_bind_group(0, &self.moon.bind_group, &[]);
                pass.draw(0..self.billboard_vertex_count, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        Ok(())
    }
}

fn run_windowed() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let event_loop = EventLoop::new().expect("event loop");
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Studworks — sky + ground")
            .with_inner_size(LogicalSize::new(1280, 720))
            .build(&event_loop)
            .expect("window"),
    );
    let mut renderer = pollster::block_on(WorldRenderer::new(window.clone()));
    log::info!("arrows look | N/M night/day | [ ] time | Space pause | J jump | L land");

    event_loop
        .run(move |event, elwt| match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => elwt.exit(),
                WindowEvent::Resized(size) => renderer.resize(size),
                WindowEvent::KeyboardInput {
                    event:
                        KeyEvent {
                            physical_key: PhysicalKey::Code(code),
                            state: winit::event::ElementState::Pressed,
                            ..
                        },
                    ..
                } => match code {
                    KeyCode::Escape => elwt.exit(),
                    KeyCode::ArrowLeft => renderer.yaw += 0.05,
                    KeyCode::ArrowRight => renderer.yaw -= 0.05,
                    KeyCode::ArrowUp => renderer.pitch = (renderer.pitch + 0.04).clamp(-1.4, 1.4),
                    KeyCode::ArrowDown => renderer.pitch = (renderer.pitch - 0.04).clamp(-1.4, 1.4),
                    KeyCode::KeyN => {
                        renderer.time_of_day = 0.0;
                        log::info!("time -> night");
                    }
                    KeyCode::KeyM => {
                        renderer.time_of_day = 0.5;
                        log::info!("time -> midday");
                    }
                    KeyCode::BracketLeft => {
                        renderer.time_of_day = (renderer.time_of_day - 0.02).rem_euclid(1.0);
                    }
                    KeyCode::BracketRight => {
                        renderer.time_of_day = (renderer.time_of_day + 0.02).rem_euclid(1.0);
                    }
                    KeyCode::Space => {
                        renderer.auto_cycle = !renderer.auto_cycle;
                        log::info!("auto cycle: {}", renderer.auto_cycle);
                    }
                    KeyCode::KeyJ => renderer.play_jump(),
                    KeyCode::KeyL => renderer.play_land(),
                    _ => {}
                },
                WindowEvent::RedrawRequested => match renderer.render() {
                    Ok(()) => {}
                    Err(wgpu::SurfaceError::Lost) => renderer.resize(renderer.size),
                    Err(wgpu::SurfaceError::OutOfMemory) => elwt.exit(),
                    Err(e) => log::error!("render error: {e:?}"),
                },
                _ => {}
            },
            Event::AboutToWait => window.request_redraw(),
            _ => {}
        })
        .expect("event loop run");
}

fn apply_outbound(session: &mut Session, view: &mut ClientView, for_player: PlayerId) {
    for (target, message) in session.drain_outbound() {
        if target.is_none() || target == Some(for_player) {
            view.apply(&message);
        }
    }
}

fn run_headless() {
    println!("Studworks headless loopback client");
    let mut session = Session::new();
    let mut view = ClientView::default();
    let local = PlayerId::new(1).expect("valid id");
    session.handle(
        local,
        ClientMessage::Join {
            player_id: local,
            username: "Local".into(),
        },
    );
    session.handle(local, ClientMessage::RequestCharacter);
    apply_outbound(&mut session, &mut view, local);
    println!(
        "local_player={:?} parts={}",
        view.local_player,
        view.parts.len()
    );
    for (entity, (label, transform)) in &view.parts {
        println!(
            "  E{} '{}' at [{:.1}, {:.1}, {:.1}]",
            entity.index(),
            label,
            transform.position[0],
            transform.position[1],
            transform.position[2]
        );
    }
    let moved = Transform::new([3.0, 0.0, 0.0], [0.0; 3], [1.0; 3]);
    session.handle(
        local,
        ClientMessage::SetCharacterTransform { transform: moved },
    );
    apply_outbound(&mut session, &mut view, local);
    println!("after move: parts={}", view.parts.len());
    println!("Done.");
}

fn main() {
    let headless = std::env::args().any(|a| a == "--headless");
    if headless {
        run_headless();
    } else {
        run_windowed();
    }
}
