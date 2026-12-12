//! Studworks desktop client: sky, grass, R6 avatar, HUD, SFX.
//! Run from repo root so `content/` resolves.
//! Controls: arrows look | N/M night/day | [/] time | Space pause
//!   J/L SFX | H/G hurt/heal | Esc quit

mod mesh;
mod hud;

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use hud::Hud;
use mesh::{load_mesh_file, unit_cube, LitVertex, LoadedMesh};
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
struct U { view_proj: mat4x4<f32>, tint: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var sky_tex: texture_cube<f32>;
@group(0) @binding(2) var sky_samp: sampler;
struct VO { @builtin(position) pos: vec4<f32>, @location(0) dir: vec3<f32> };
@vertex fn vs_main(@location(0) p: vec3<f32>) -> VO {
    var o: VO;
    var c = u.view_proj * vec4<f32>(p, 1.0);
    o.pos = vec4<f32>(c.xy, c.w, c.w);
    o.dir = p;
    return o;
}
@fragment fn fs_main(i: VO) -> @location(0) vec4<f32> {
    let b = textureSample(sky_tex, sky_samp, normalize(i.dir));
    return vec4<f32>(b.rgb * u.tint.rgb, 1.0);
}
"#;

const GROUND_WGSL: &str = r#"
struct U { view_proj: mat4x4<f32>, tint: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
struct VI { @location(0) p: vec3<f32>, @location(1) uv: vec2<f32> };
struct VO { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_main(i: VI) -> VO {
    var o: VO;
    o.pos = u.view_proj * vec4<f32>(i.p, 1.0);
    o.uv = i.uv;
    return o;
}
@fragment fn fs_main(i: VO) -> @location(0) vec4<f32> {
    let b = textureSample(tex, samp, i.uv);
    return vec4<f32>(b.rgb * u.tint.rgb, 1.0);
}
"#;

const LIT_WGSL: &str = r#"
struct U {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    color: vec4<f32>,
    light_dir: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
struct VI { @location(0) p: vec3<f32>, @location(1) n: vec3<f32> };
struct VO { @builtin(position) pos: vec4<f32>, @location(0) n: vec3<f32> };
@vertex fn vs_main(i: VI) -> VO {
    var o: VO;
    o.pos = u.view_proj * (u.model * vec4<f32>(i.p, 1.0));
    o.n = (u.model * vec4<f32>(i.n, 0.0)).xyz;
    return o;
}
@fragment fn fs_main(i: VO) -> @location(0) vec4<f32> {
    let nd = max(dot(normalize(i.n), normalize(u.light_dir.xyz)), 0.15);
    return vec4<f32>(u.color.rgb * nd, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    position: [f32; 3],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MatTintU {
    view_proj: [[f32; 4]; 4],
    tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LitU {
    view_proj: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    color: [f32; 4],
    light_dir: [f32; 4],
}

struct MeshGpu {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
    ub: wgpu::Buffer,
    bg: wgpu::BindGroup,
    color: [f32; 4],
    model: Mat4,
}

struct Sfx {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    dir: Option<PathBuf>,
}

impl Sfx {
    fn new(content: Option<&Path>) -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        Some(Self {
            _stream: stream,
            handle,
            dir: content.map(|c| c.join("sounds")).filter(|p| p.is_dir()),
        })
    }
    fn play(&self, file: &str) {
        let Some(dir) = &self.dir else {
            return;
        };
        let path = dir.join(file);
        let Ok(f) = File::open(&path) else {
            return;
        };
        let Ok(src) = Decoder::new(BufReader::new(f)) else {
            return;
        };
        if let Ok(sink) = Sink::try_new(&self.handle) {
            sink.append(src);
            sink.detach();
        }
    }
}

fn find_content() -> Option<PathBuf> {
    [
        PathBuf::from("content"),
        PathBuf::from("../content"),
        PathBuf::from("../../content"),
    ]
    .into_iter()
    .find(|p| p.is_dir())
}

fn sky_tint(time: f32) -> [f32; 4] {
    let t = time.rem_euclid(1.0);
    let day = [1.0, 1.0, 1.0, 1.0];
    let night = [0.08, 0.10, 0.22, 1.0];
    let dawn = [1.0, 0.65, 0.45, 1.0];
    let lerp = |a: [f32; 4], b: [f32; 4], u: f32| {
        [
            a[0] + (b[0] - a[0]) * u,
            a[1] + (b[1] - a[1]) * u,
            a[2] + (b[2] - a[2]) * u,
            1.0,
        ]
    };
    if t < 0.25 {
        lerp(night, dawn, (t / 0.25).clamp(0.0, 1.0))
    } else if t < 0.35 {
        lerp(dawn, day, ((t - 0.25) / 0.10).clamp(0.0, 1.0))
    } else if t < 0.70 {
        day
    } else {
        lerp(day, night, ((t - 0.70) / 0.30).clamp(0.0, 1.0))
    }
}

fn sun_dir(time: f32) -> Vec3 {
    let a = (time.rem_euclid(1.0) - 0.25) * std::f32::consts::TAU;
    Vec3::new(a.cos(), a.sin(), 0.15).normalize()
}

fn sky_cube_verts() -> Vec<[f32; 3]> {
    let f = [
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
    f.into_iter().flatten().collect()
}

fn load_rgba(path: &Path, fallback: [u8; 4]) -> image::RgbaImage {
    image::open(path).map(|i| i.to_rgba8()).unwrap_or_else(|_| {
        let mut img = image::RgbaImage::new(4, 4);
        for p in img.pixels_mut() {
            *p = image::Rgba(fallback);
        }
        img
    })
}

fn upload_tex(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    img: &image::RgbaImage,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let (w, h) = img.dimensions();
    let tex = device.create_texture(&wgpu::TextureDescriptor {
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
            texture: &tex,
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
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn upload_mesh(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    mesh: &LoadedMesh,
    color: [f32; 4],
    model: Mat4,
    label: &str,
) -> MeshGpu {
    let vb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (mesh.vertices.len() * std::mem::size_of::<LitVertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&vb, 0, bytemuck::cast_slice(&mesh.vertices));
    let ib = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (mesh.indices.len() * 4) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&ib, 0, bytemuck::cast_slice(&mesh.indices));
    let ub = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of::<LitU>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub.as_entire_binding(),
        }],
    });
    MeshGpu {
        vb,
        ib,
        count: mesh.indices.len() as u32,
        ub,
        bg,
        color,
        model,
    }
}

struct App {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: winit::dpi::PhysicalSize<u32>,
    depth: wgpu::TextureView,
    sky_pipe: wgpu::RenderPipeline,
    sky_vb: wgpu::Buffer,
    sky_vc: u32,
    sky_ub: wgpu::Buffer,
    sky_bg: wgpu::BindGroup,
    ground_pipe: wgpu::RenderPipeline,
    ground_vb: wgpu::Buffer,
    ground_vc: u32,
    ground_ub: wgpu::Buffer,
    ground_bg: wgpu::BindGroup,
    lit_pipe: wgpu::RenderPipeline,
    avatar: Vec<MeshGpu>,
    hud: Hud,
    yaw: f32,
    pitch: f32,
    time: f32,
    auto: bool,
    last: Instant,
    sfx: Option<Sfx>,
}

impl App {
    fn depth(device: &wgpu::Device, cfg: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
                size: wgpu::Extent3d {
                    width: cfg.width,
                    height: cfg.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    async fn new(window: Arc<winit::window::Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone()).expect("surface");
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .expect("adapter");
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("dev"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                },
                None,
            )
            .await
            .expect("device");
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: caps.present_modes[0],
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        let depth = Self::depth(&device, &config);
        let content = find_content();

        let sky_dir = content.as_ref().map(|c| c.join("sky"));
        let faces: Vec<image::RgbaImage> = {
            let names = [
                "null_plainsky512_rt.jpg",
                "null_plainsky512_lf.jpg",
                "null_plainsky512_up.jpg",
                "null_plainsky512_dn.jpg",
                "null_plainsky512_ft.jpg",
                "null_plainsky512_bk.jpg",
            ];
            let mut out = Vec::new();
            if let Some(dir) = &sky_dir {
                for n in names {
                    let p = dir.join(n);
                    if p.is_file() {
                        out.push(load_rgba(&p, [120, 170, 230, 255]));
                    }
                }
            }
            if out.len() != 6 {
                log::warn!("sky faces incomplete; solid fallback");
                out = (0..6)
                    .map(|_| load_rgba(Path::new("__none__"), [120, 170, 230, 255]))
                    .collect();
            } else {
                log::info!("loaded sky cubemap");
            }
            out
        };
        let (fw, fh) = faces[0].dimensions();
        let cube = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cube"),
            size: wgpu::Extent3d {
                width: fw,
                height: fh,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (i, face) in faces.iter().enumerate() {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &cube,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                face.as_raw(),
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * fw),
                    rows_per_image: Some(fh),
                },
                wgpu::Extent3d {
                    width: fw,
                    height: fh,
                    depth_or_array_layers: 1,
                },
            );
        }
        let cube_view = cube.create_view(&wgpu::TextureViewDescriptor {
            label: Some("cube-v"),
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let samp_clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let samp_rep = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let make_bgl_tex = |is_cube: bool| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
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
                            view_dimension: if is_cube {
                                wgpu::TextureViewDimension::Cube
                            } else {
                                wgpu::TextureViewDimension::D2
                            },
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
            })
        };
        let sky_bgl = make_bgl_tex(true);
        let ground_bgl = make_bgl_tex(false);
        let sky_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-u"),
            size: std::mem::size_of::<MatTintU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &sky_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sky_ub.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&cube_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&samp_clamp),
                },
            ],
        });
        let sky_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SKY_WGSL.into()),
        });
        let sky_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&sky_bgl],
            push_constant_ranges: &[],
        });
        let sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky"),
            layout: Some(&sky_pl),
            vertex: wgpu::VertexState {
                module: &sky_sh,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_sh,
                entry_point: "fs_main",
                targets: &[Some(format.into())],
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
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
        });
        let sv = sky_cube_verts();
        let sky_vc = sv.len() as u32;
        let sky_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (sv.len() * 12) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&sky_vb, 0, bytemuck::cast_slice(&sv));

        let grass_path = content
            .as_ref()
            .map(|c| c.join("textures/Grass_Texture.jpg"))
            .unwrap_or_default();
        let grass = load_rgba(&grass_path, [60, 120, 50, 255]);
        let (_gt, gv) = upload_tex(&device, &queue, &grass, "grass");
        let ground_ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<MatTintU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ground_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &ground_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ground_ub.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&gv),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&samp_rep),
                },
            ],
        });
        let gsh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(GROUND_WGSL.into()),
        });
        let gpl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&ground_bgl],
            push_constant_ranges: &[],
        });
        let ground_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ground"),
            layout: Some(&gpl),
            vertex: wgpu::VertexState {
                module: &gsh,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &gsh,
                entry_point: "fs_main",
                targets: &[Some(format.into())],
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
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
        });
        let half = 40.0f32;
        let tiles = 16.0f32;
        let gvts: Vec<MeshVertex> = [
            ([-half, 0.0, -half], [0.0, 0.0]),
            ([half, 0.0, -half], [tiles, 0.0]),
            ([half, 0.0, half], [tiles, tiles]),
            ([-half, 0.0, -half], [0.0, 0.0]),
            ([half, 0.0, half], [tiles, tiles]),
            ([-half, 0.0, half], [0.0, tiles]),
        ]
        .into_iter()
        .map(|(position, uv)| MeshVertex { position, uv })
        .collect();
        let ground_vc = gvts.len() as u32;
        let ground_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (gvts.len() * 20) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ground_vb, 0, bytemuck::cast_slice(&gvts));

        let lit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let lsh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(LIT_WGSL.into()),
        });
        let lpl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&lit_bgl],
            push_constant_ranges: &[],
        });
        let lit_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lit"),
            layout: Some(&lpl),
            vertex: wgpu::VertexState {
                module: &lsh,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &lsh,
                entry_point: "fs_main",
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
        });

        let skin = [0.95, 0.76, 0.65, 1.0];
        let shirt = [0.25, 0.55, 0.95, 1.0];
        let pants = [0.30, 0.55, 0.30, 1.0];
        let mut avatar = Vec::new();
        if let Some(fonts) = content.as_ref().map(|c| c.join("fonts")) {
            let parts = [
                (
                    "CompositTorsoBase.mesh",
                    shirt,
                    Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)),
                ),
                (
                    "CompositLeftArmBase.mesh",
                    skin,
                    Mat4::from_translation(Vec3::new(-1.5, 1.0, 0.0)),
                ),
                (
                    "CompositRightArmBase.mesh",
                    skin,
                    Mat4::from_translation(Vec3::new(1.5, 1.0, 0.0)),
                ),
                (
                    "CompositLeftLegBase.mesh",
                    pants,
                    Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.0)),
                ),
                (
                    "CompositRightLegBase.mesh",
                    pants,
                    Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0)),
                ),
            ];
            for (name, color, model) in parts {
                let path = fonts.join(name);
                match load_mesh_file(&path) {
                    Ok(m) => {
                        log::info!("loaded {name}: {}v {}i", m.vertices.len(), m.indices.len());
                        avatar.push(upload_mesh(
                            &device, &queue, &lit_bgl, &m, color, model, name,
                        ));
                    }
                    Err(e) => log::warn!("{e}"),
                }
            }
        }
        let head = unit_cube();
        let head_m = Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0))
            * Mat4::from_scale(Vec3::new(0.5, 0.5, 0.5));
        avatar.push(upload_mesh(
            &device, &queue, &lit_bgl, &head, skin, head_m, "head",
        ));
        log::info!("avatar parts {}", avatar.len());

        let sfx = Sfx::new(content.as_deref());
        let hud = Hud::new(&device, &queue, format, content.as_deref());
        Self {
            surface,
            device,
            queue,
            config,
            size,
            depth,
            sky_pipe,
            sky_vb,
            sky_vc,
            sky_ub,
            sky_bg,
            ground_pipe,
            ground_vb,
            ground_vc,
            ground_ub,
            ground_bg,
            lit_pipe,
            avatar,
            hud,
            yaw: 0.0,
            pitch: -0.2,
            time: 0.4,
            auto: true,
            last: Instant::now(),
            sfx,
        }
    }

    fn resize(&mut self, s: winit::dpi::PhysicalSize<u32>) {
        if s.width > 0 && s.height > 0 {
            self.size = s;
            self.config.width = s.width;
            self.config.height = s.height;
            self.surface.configure(&self.device, &self.config);
            self.depth = Self::depth(&self.device, &self.config);
        }
    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        if self.auto {
            self.time = (self.time + dt / 120.0).rem_euclid(1.0);
        }
        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        let proj = Mat4::perspective_rh(55f32.to_radians(), aspect, 0.1, 200.0);
        let eye = Vec3::new(0.0, 1.8, 8.0);
        let orient = Mat4::from_rotation_y(self.yaw) * Mat4::from_rotation_x(self.pitch);
        let forward = orient.transform_vector3(Vec3::new(0.0, 0.0, -1.0));
        let view = Mat4::look_to_rh(eye, forward, Vec3::Y);
        let vp = proj * view;
        let sky_vp = proj * orient.inverse();
        let tint = sky_tint(self.time);
        self.queue.write_buffer(
            &self.sky_ub,
            0,
            bytemuck::bytes_of(&MatTintU {
                view_proj: sky_vp.to_cols_array_2d(),
                tint,
            }),
        );
        self.queue.write_buffer(
            &self.ground_ub,
            0,
            bytemuck::bytes_of(&MatTintU {
                view_proj: vp.to_cols_array_2d(),
                tint,
            }),
        );
        let light = sun_dir(self.time);
        let frame = self.surface.get_current_texture()?;
        let view_tex = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view_tex,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.2,
                            g: 0.3,
                            b: 0.45,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.sky_pipe);
            pass.set_bind_group(0, &self.sky_bg, &[]);
            pass.set_vertex_buffer(0, self.sky_vb.slice(..));
            pass.draw(0..self.sky_vc, 0..1);
            pass.set_pipeline(&self.ground_pipe);
            pass.set_bind_group(0, &self.ground_bg, &[]);
            pass.set_vertex_buffer(0, self.ground_vb.slice(..));
            pass.draw(0..self.ground_vc, 0..1);
            pass.set_pipeline(&self.lit_pipe);
            for part in &self.avatar {
                let u = LitU {
                    view_proj: vp.to_cols_array_2d(),
                    model: part.model.to_cols_array_2d(),
                    color: part.color,
                    light_dir: [light.x, light.y, light.z, 0.0],
                };
                self.queue.write_buffer(&part.ub, 0, bytemuck::bytes_of(&u));
                pass.set_bind_group(0, &part.bg, &[]);
                pass.set_vertex_buffer(0, part.vb.slice(..));
                pass.set_index_buffer(part.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..part.count, 0, 0..1);
            }
            // Screen-space HUD (no depth)
            self.hud.draw(
                &self.queue,
                &mut pass,
                self.config.width as f32,
                self.config.height as f32,
            );
        }
        self.queue.submit(Some(enc.finish()));
        frame.present();
        Ok(())
    }
}

fn run_windowed() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let el = EventLoop::new().expect("el");
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Studworks — R6 + HUD")
            .with_inner_size(LogicalSize::new(1280, 720))
            .build(&el)
            .expect("window"),
    );
    let mut app = pollster::block_on(App::new(window.clone()));
    log::info!("arrows look | N/M day | [] time | Space pause | J/L sfx | H/G health");
    el.run(move |event, elwt| match event {
        Event::WindowEvent { event, .. } => match event {
            WindowEvent::CloseRequested => elwt.exit(),
            WindowEvent::Resized(s) => app.resize(s),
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
                KeyCode::ArrowLeft => app.yaw += 0.05,
                KeyCode::ArrowRight => app.yaw -= 0.05,
                KeyCode::ArrowUp => app.pitch = (app.pitch + 0.04).clamp(-1.4, 1.4),
                KeyCode::ArrowDown => app.pitch = (app.pitch - 0.04).clamp(-1.4, 1.4),
                KeyCode::KeyN => app.time = 0.0,
                KeyCode::KeyM => app.time = 0.5,
                KeyCode::BracketLeft => app.time = (app.time - 0.02).rem_euclid(1.0),
                KeyCode::BracketRight => app.time = (app.time + 0.02).rem_euclid(1.0),
                KeyCode::Space => app.auto = !app.auto,
                KeyCode::KeyJ => {
                    if let Some(s) = &app.sfx {
                        s.play("action_jump.mp3");
                    }
                }
                KeyCode::KeyL => {
                    if let Some(s) = &app.sfx {
                        s.play("action_jump_land.mp3");
                    }
                }
                KeyCode::KeyH => {
                    app.hud.health = (app.hud.health - 0.1).clamp(0.0, 1.0);
                }
                KeyCode::KeyG => {
                    app.hud.health = (app.hud.health + 0.1).clamp(0.0, 1.0);
                }
                _ => {}
            },
            WindowEvent::RedrawRequested => match app.render() {
                Ok(()) => {}
                Err(wgpu::SurfaceError::Lost) => app.resize(app.size),
                Err(wgpu::SurfaceError::OutOfMemory) => elwt.exit(),
                Err(e) => log::error!("{e:?}"),
            },
            _ => {}
        },
        Event::AboutToWait => window.request_redraw(),
        _ => {}
    })
    .expect("run");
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
    let local = PlayerId::new(1).expect("id");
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
    if std::env::args().any(|a| a == "--headless") {
        run_headless();
    } else {
        run_windowed();
    }
}
