//! Studworks desktop client with a visible skybox.
//!
//! Loads the six `content/sky/null_plainsky512_*.jpg` faces when present
//! (repo root or cwd). If they are missing, builds a simple procedural
//! gradient cubemap so the sky is never empty.
//!
//! Pass `--headless` to run the old loopback session demo without a window.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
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
    // Skybox is centered on the camera; only rotation from view_proj matters.
    var clip = uniforms.view_proj * vec4<f32>(position, 1.0);
    // Force depth to far plane so the sky is behind all opaque geometry.
    out.clip_position = vec4<f32>(clip.xy, clip.w, clip.w);
    out.direction = position;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(sky_texture, sky_sampler, normalize(in.direction));
}
"#;

/// Unit cube positions used as skybox directions (36 verts, 12 triangles).
fn skybox_vertices() -> Vec<[f32; 3]> {
    let faces: [[[f32; 3]; 6]; 6] = [
        // +X
        [
            [1.0, -1.0, -1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
        ],
        // -X
        [
            [-1.0, -1.0, 1.0],
            [-1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, 1.0, 1.0],
        ],
        // +Y
        [
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ],
        // -Y
        [
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ],
        // +Z
        [
            [1.0, -1.0, 1.0],
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
        ],
        // -Z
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
struct Uniforms {
    view_proj: [[f32; 4]; 4],
}

fn find_sky_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("content/sky"),
        PathBuf::from("../content/sky"),
        PathBuf::from("../../content/sky"),
    ];
    candidates.into_iter().find(|p| p.join("null_plainsky512_ft.jpg").is_file())
}

/// Face order for wgpu cube maps: +X, -X, +Y, -Y, +Z, -Z.
fn load_sky_faces(sky_dir: &Path) -> Result<Vec<image::RgbaImage>, String> {
    let names = [
        "null_plainsky512_rt.jpg", // +X
        "null_plainsky512_lf.jpg", // -X
        "null_plainsky512_up.jpg", // +Y
        "null_plainsky512_dn.jpg", // -Y
        "null_plainsky512_ft.jpg", // +Z
        "null_plainsky512_bk.jpg", // -Z
    ];
    let mut faces = Vec::with_capacity(6);
    for name in names {
        let path = sky_dir.join(name);
        let img = image::open(&path)
            .map_err(|e| format!("failed to open {}: {e}", path.display()))?
            .to_rgba8();
        faces.push(img);
    }
    let (w, h) = faces[0].dimensions();
    for (i, face) in faces.iter().enumerate() {
        if face.dimensions() != (w, h) {
            return Err(format!("sky face {i} size mismatch"));
        }
    }
    Ok(faces)
}

fn procedural_sky_faces(size: u32) -> Vec<image::RgbaImage> {
    // Soft blue gradient: brighter near zenith, slightly warmer near horizon.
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
                img.put_pixel(
                    x,
                    y,
                    image::Rgba([r as u8, g as u8, b as u8, 255]),
                );
            }
        }
        faces.push(img);
    }
    faces
}

struct SkyRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    size: winit::dpi::PhysicalSize<u32>,
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    vertex_count: u32,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    yaw: f32,
    pitch: f32,
}

impl SkyRenderer {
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

        let (faces, source) = match find_sky_dir() {
            Some(dir) => match load_sky_faces(&dir) {
                Ok(faces) => {
                    log::info!("loaded skybox from {}", dir.display());
                    (faces, "content/sky")
                }
                Err(err) => {
                    log::warn!("sky load failed ({err}); using procedural sky");
                    (procedural_sky_faces(256), "procedural")
                }
            },
            None => {
                log::warn!("content/sky not found; using procedural sky");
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky-bg"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&cubemap_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky-shader"),
            source: wgpu::ShaderSource::Wgsl(SKY_WGSL.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        let verts = skybox_vertices();
        let vertex_count = verts.len() as u32;
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-vertices"),
            size: (verts.len() * 12) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(&verts));

        Self {
            surface,
            device,
            queue,
            config,
            size,
            pipeline,
            vertex_buffer,
            vertex_count,
            uniform_buffer,
            bind_group,
            yaw: 0.4,
            pitch: -0.15,
        }
    }

    fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.size = new_size;
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        let proj = Mat4::perspective_rh(45f32.to_radians(), aspect, 0.1, 100.0);
        // Camera at origin looking with yaw/pitch; translation stripped for sky.
        let orientation = Mat4::from_rotation_y(self.yaw) * Mat4::from_rotation_x(self.pitch);
        let view = orientation.inverse();
        let view_proj = proj * view;

        let uniforms = Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        let output = self.surface.get_current_texture()?;
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sky-encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.4,
                            g: 0.7,
                            b: 1.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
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
            .with_title("Studworks — skybox")
            .with_inner_size(LogicalSize::new(1280, 720))
            .build(&event_loop)
            .expect("window"),
    );

    let mut renderer = pollster::block_on(SkyRenderer::new(window.clone()));

    event_loop
        .run(move |event, elwt| {
            match event {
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
                        KeyCode::ArrowUp => {
                            renderer.pitch = (renderer.pitch + 0.04).clamp(-1.4, 1.4)
                        }
                        KeyCode::ArrowDown => {
                            renderer.pitch = (renderer.pitch - 0.04).clamp(-1.4, 1.4)
                        }
                        _ => {}
                    },
                    WindowEvent::RedrawRequested => {
                        match renderer.render() {
                            Ok(()) => {}
                            Err(wgpu::SurfaceError::Lost) => renderer.resize(renderer.size),
                            Err(wgpu::SurfaceError::OutOfMemory) => elwt.exit(),
                            Err(e) => log::error!("render error: {e:?}"),
                        }
                    }
                    _ => {}
                },
                Event::AboutToWait => window.request_redraw(),
                _ => {}
            }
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

    println!("local_player={:?} parts={}", view.local_player, view.parts.len());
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
