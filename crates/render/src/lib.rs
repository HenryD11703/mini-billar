//! Motor 3D sobre wgpu. No sabe de billar: recibe mallas con material, una cámara y una luz.
use bytemuck::{Pod, Zeroable, cast_slice};
use glam::{Mat4, Vec3, Vec4, vec3};
use glam::camera::rh::{proj::directx as proj, view};
use std::f32::consts::TAU;

pub const MAX_PATCHES: usize = 8;
const SAMPLES: u32 = 4;
const SHADOW: u32 = 2048;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const SHADOW_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[derive(Clone, Copy, PartialEq)]
pub enum Mesh {
    /// Cubo de lado 1 centrado en el origen.
    Cube,
    /// Esfera de radio 1.
    Sphere,
    /// Cilindro de radio 1, de y = 0 a y = 1.
    Cylinder,
    /// Igual, sin tapas.
    Tube,
    /// Aro plano de radio 1.
    Ring,
    /// Cuña: sube de y = 0 en x = 0 a y = 1 en x = 1; z de -0.5 a 0.5.
    Wedge,
    /// El terreno cargado con `set_terrain`.
    Terrain,
}
const MESHES: usize = 6;

#[derive(Clone, Copy)]
pub enum Material {
    Plain { gloss: f32 },
    Cloth,
    /// Bola con número; 0 es la blanca.
    Ball(u32),
    Unlit,
    /// Marco a rayas; `true` si corre a lo largo de la mesa.
    Frame(bool),
    Hole,
    Ground,
    /// Rampa con flechas; el dato es largo entre ancho.
    Ramp(f32),
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: Mat4,
    color: Vec4,
    info: Vec4,
}

/// Zona pintada sobre el paño.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub struct Patch {
    pub geom: Vec4,
    pub kind: Vec4,
    pub dir: Vec4,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: Mat4,
    light_proj: Mat4,
    eye: Vec4,
    light: Vec4,
    info: Vec4,
    table: Vec4,
    pockets: [Vec4; 8],
    patches: [Patch; MAX_PATCHES],
    pits: [Vec4; 4],
}

/// Todo lo que se dibuja en un cuadro.
pub struct Frame {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub light: Vec3,
    pub background: Vec3,
    pub time: f32,
    pub table: [f32; 2],
    /// x, y, radio.
    pub pockets: Vec<[f32; 3]>,
    pub patches: Vec<Patch>,
    /// Huecos: esquina mínima x, y y máxima x, y.
    pub pits: Vec<[f32; 4]>,
    items: Vec<(Mesh, bool, Instance)>,
}

impl Frame {
    pub fn new(view_proj: Mat4, eye: Vec3, light: Vec3, background: Vec3, time: f32) -> Self {
        Frame {
            view_proj,
            eye,
            light: light.normalize(),
            background,
            time,
            table: [1.0, 1.0],
            pockets: vec![],
            patches: vec![],
            pits: vec![],
            items: vec![],
        }
    }
    /// `color` en lineal, con alfa.
    pub fn add(&mut self, mesh: Mesh, material: Material, color: Vec4, model: Mat4) {
        let (id, data, gloss) = match material {
            Material::Plain { gloss } => (0, 0.0, gloss),
            Material::Cloth => (1, 0.0, 0.0),
            Material::Ball(n) => (2, n as f32, 1.0),
            Material::Unlit => (3, 0.0, 0.0),
            Material::Frame(long) => (4, long as u8 as f32, 0.25),
            Material::Hole => (5, 0.0, 0.0),
            Material::Ground => (6, 0.0, 0.0),
            Material::Ramp(shape) => (7, shape, 0.2),
        };
        let casts = matches!(id, 0 | 2 | 4 | 7);
        let info = Vec4::new(id as f32, data, gloss, 0.0);
        self.items.push((mesh, casts, Instance { model, color, info }));
    }
}

/// Color `0xRRGGBB` de pantalla a lineal.
pub fn rgb(hex: u32) -> Vec4 {
    let c = |s: u32| (((hex >> s) & 255) as f32 / 255.0).powf(2.2);
    Vec4::new(c(16), c(8), c(0), 1.0)
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    main: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    maps_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    vertices: wgpu::Buffer,
    ranges: [std::ops::Range<u32>; MESHES],
    terrain: Option<(wgpu::Buffer, u32)>,
    instances: wgpu::Buffer,
    capacity: usize,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

impl Renderer {
    /// `digits`: diez casillas de 128x128 en gris, una al lado de otra, con los números 0 a 9.
    pub async fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
        digits: &[u8],
    ) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let mut config = surface
            .get_default_config(&adapter, size.0.max(1), size.1.max(1))
            .ok_or("la pantalla no es compatible")?;
        let formats = surface.get_capabilities(&adapter).formats;
        config.format = formats.iter().copied().find(|f| f.has_srgb_suffix()).unwrap_or(config.format);
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        use wgpu::{BindGroupLayoutEntry, BindingType, ShaderStages};
        let entry = |binding, visibility, ty| BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[entry(
                0,
                ShaderStages::VERTEX_FRAGMENT,
                BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            )],
        });
        let texture = |sample_type| BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let f = ShaderStages::FRAGMENT;
        let maps_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, f, texture(wgpu::TextureSampleType::Depth)),
                entry(1, f, BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                entry(2, f, texture(wgpu::TextureSampleType::Float { filterable: true })),
                entry(3, f, BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });

        let tex = |w, h, format, usage| wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
                texture_binding_view_dimension: None,
        };
        use wgpu::TextureUsages as Use;
        let shadow_view = device
            .create_texture(&tex(SHADOW, SHADOW, SHADOW_DEPTH, Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING))
            .create_view(&Default::default());
        let digits_tex = device.create_texture(&tex(
            1280,
            128,
            wgpu::TextureFormat::R8Unorm,
            Use::TEXTURE_BINDING | Use::COPY_DST,
        ));
        if digits.len() == 1280 * 128 {
            queue.write_texture(
                digits_tex.as_image_copy(),
                digits,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(1280), rows_per_image: None },
                digits_tex.size(),
            );
        }
        let linear = wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        };
        let compare = wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..linear.clone()
        };
        let digits_view = digits_tex.create_view(&Default::default());
        let res = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let maps_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &maps_layout,
            entries: &[
                res(0, wgpu::BindingResource::TextureView(&shadow_view)),
                res(1, wgpu::BindingResource::Sampler(&device.create_sampler(&compare))),
                res(2, wgpu::BindingResource::TextureView(&digits_view)),
                res(3, wgpu::BindingResource::Sampler(&device.create_sampler(&linear))),
            ],
        });

        let vertex = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        };
        let per_item = wgpu::VertexBufferLayout {
            array_stride: size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
                5 => Float32x4, 6 => Float32x4, 7 => Float32x4],
        };
        let buffers = [Some(vertex), Some(per_item)];
        let pipeline = |shadow: bool| {
            let groups: &[_] = if shadow {
                &[Some(&globals_layout)]
            } else {
                &[Some(&globals_layout), Some(&maps_layout)]
            };
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            let targets = [Some(wgpu::ColorTargetState {
                format: config.format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if shadow { "vs_shadow" } else { "vs" }),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: if shadow { SHADOW_DEPTH } else { DEPTH },
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: if shadow { 1 } else { SAMPLES },
                    ..Default::default()
                },
                fragment: (!shadow).then_some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (main, shadow) = (pipeline(false), pipeline(true));

        let (data, ranges) = meshes();
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of_val(&data[..]) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertices, 0, cast_slice(&data));
        let capacity = 512;
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (capacity * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (color, depth) = targets(&device, &config);
        Ok(Renderer {
            surface, config, device, queue, main, shadow, globals, globals_group, maps_group,
            shadow_view, vertices, ranges, terrain: None, instances, capacity, color, depth,
        })
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        (self.config.width, self.config.height) = (w.max(1), h.max(1));
        self.surface.configure(&self.device, &self.config);
        (self.color, self.depth) = targets(&self.device, &self.config);
    }

    /// Carga una malla propia: posición y normal de cada vértice, en triángulos.
    pub fn set_terrain(&mut self, data: &[Vertex]) {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of_val(data) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, cast_slice(data));
        self.terrain = Some((buffer, data.len() as u32));
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    pub fn draw(&mut self, frame: &Frame) {
        use wgpu::CurrentSurfaceTexture as Got;
        let target = match self.surface.get_current_texture() {
            Got::Success(t) | Got::Suboptimal(t) => t,
            Got::Outdated | Got::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        // Luz direccional con una caja que cubre la mesa.
        let c = vec3(frame.table[0] / 2.0, 0.0, frame.table[1] / 2.0);
        let half = vec3(frame.table[0], 0.4, frame.table[1]).length() / 2.0 + 0.12;
        let light_proj = proj::orthographic(-half, half, -half, half, 0.1, 4.0)
            * view::look_at_mat4(c + frame.light * 2.0, c, Vec3::X);
        let mut globals = Globals {
            view_proj: frame.view_proj,
            light_proj,
            eye: frame.eye.extend(1.0),
            light: frame.light.extend(0.0),
            info: Vec4::new(
                frame.time,
                frame.pockets.len().min(8) as f32,
                frame.patches.len().min(MAX_PATCHES) as f32,
                frame.pits.len().min(4) as f32,
            ),
            table: Vec4::new(frame.table[0], frame.table[1], 0.0, 0.0),
            pockets: [Vec4::ZERO; 8],
            patches: [Patch::default(); MAX_PATCHES],
            pits: [Vec4::ZERO; 4],
        };
        for (d, p) in globals.pits.iter_mut().zip(&frame.pits) {
            *d = Vec4::from_array(*p);
        }
        for (d, p) in globals.pockets.iter_mut().zip(&frame.pockets) {
            *d = Vec4::new(p[0], p[1], p[2], 0.0);
        }
        for (d, p) in globals.patches.iter_mut().zip(&frame.patches) {
            *d = *p;
        }
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        let items: Vec<Instance> = frame.items.iter().take(self.capacity).map(|i| i.2).collect();
        self.queue.write_buffer(&self.instances, 0, cast_slice(&items));

        // Tramos seguidos de la misma malla: conservan el orden para las transparencias.
        let mut runs: Vec<(usize, bool, std::ops::Range<u32>)> = vec![];
        for (i, (mesh, casts, _)) in frame.items.iter().take(self.capacity).enumerate() {
            let i = i as u32;
            match runs.last_mut() {
                Some(r) if r.0 == *mesh as usize && r.1 == *casts => r.2.end = i + 1,
                _ => runs.push((*mesh as usize, *casts, i..i + 1)),
            }
        }

        let view = target.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        let clear_depth = |view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(clear_depth(&self.shadow_view)),
                ..Default::default()
            });
            pass.set_pipeline(&self.shadow);
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            for (mesh, _, range) in runs.iter().filter(|r| r.1) {
                self.run(&mut pass, *mesh, range);
            }
        }
        {
            let b = frame.background;
            let clear = wgpu::Color { r: b.x as f64, g: b.y as f64, b: b.z as f64, a: 1.0 };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color,
                    depth_slice: None,
                    resolve_target: Some(&view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(clear_depth(&self.depth)),
                ..Default::default()
            });
            pass.set_pipeline(&self.main);
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_bind_group(1, &self.maps_group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            for (mesh, _, range) in &runs {
                self.run(&mut pass, *mesh, range);
            }
        }
        self.queue.submit([enc.finish()]);
        self.queue.present(target);
    }

    /// WebGL no permite empezar en una instancia distinta de 0: se mueve el inicio del búfer.
    fn run(&self, pass: &mut wgpu::RenderPass, mesh: usize, range: &std::ops::Range<u32>) {
        let from = range.start as u64 * size_of::<Instance>() as u64;
        pass.set_vertex_buffer(1, self.instances.slice(from..));
        let count = 0..range.end - range.start;
        if mesh < MESHES {
            pass.draw(self.ranges[mesh].clone(), count);
        } else if let Some((buffer, n)) = &self.terrain {
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..*n, count);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
        }
    }
}

fn targets(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let make = |format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: config.width,
                    height: config.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default())
    };
    (make(config.format), make(DEPTH))
}

/// Posición y normal.
pub type Vertex = [[f32; 3]; 2];

/// Genera todas las mallas en un solo búfer.
fn meshes() -> (Vec<Vertex>, [std::ops::Range<u32>; MESHES]) {
    let mut v: Vec<Vertex> = vec![];
    let mut ranges: [std::ops::Range<u32>; MESHES] = Default::default();
    let quad = |v: &mut Vec<Vertex>, q: [(Vec3, Vec3); 4]| {
        for i in [0, 1, 2, 0, 2, 3] {
            v.push([q[i].0.to_array(), q[i].1.to_array()]);
        }
    };
    let on = |a: f32, y: f32| vec3(a.cos(), y, a.sin());
    let mut start = 0;
    for (mesh, range) in ranges.iter_mut().enumerate() {
        const N: usize = 40;
        let ang = |i: usize| i as f32 / N as f32 * TAU;
        match mesh {
            0 => {
                for n in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
                    let (a, b) = (n.yzx(), n.zxy());
                    let p = |s: f32, t: f32| ((n + a * s + b * t) * 0.5, n);
                    quad(&mut v, [p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)]);
                }
            }
            1 => {
                const M: usize = 24;
                let p = |i: usize, j: usize| {
                    let t = j as f32 / M as f32 * TAU / 2.0;
                    let q = on(ang(i), 0.0) * t.sin() + Vec3::Y * t.cos();
                    (q, q)
                };
                for i in 0..N {
                    for j in 0..M {
                        quad(&mut v, [p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)]);
                    }
                }
            }
            2 | 3 => {
                for i in 0..N {
                    let (a, b) = (ang(i), ang(i + 1));
                    let (na, nb) = (on(a, 0.0), on(b, 0.0));
                    quad(&mut v, [(na, na), (nb, nb), (on(b, 1.0), nb), (on(a, 1.0), na)]);
                    if mesh == 2 {
                        for (y, n) in [(0.0, Vec3::NEG_Y), (1.0, Vec3::Y)] {
                            for q in [Vec3::Y * y, on(a, y), on(b, y)] {
                                v.push([q.to_array(), n.to_array()]);
                            }
                        }
                    }
                }
            }
            5 => {
                let p = |x: f32, y: f32, z: f32| vec3(x, y, z * 0.5);
                let mut face = |q: [Vec3; 4]| {
                    let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize();
                    quad(&mut v, q.map(|k| (k, n)));
                };
                face([p(0.0, 0.0, -1.0), p(0.0, 0.0, 1.0), p(1.0, 1.0, 1.0), p(1.0, 1.0, -1.0)]);
                face([p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0), p(1.0, 0.0, 1.0), p(1.0, 0.0, -1.0)]);
                for z in [-1.0, 1.0] {
                    for q in [p(0.0, 0.0, z), p(1.0, 0.0, z), p(1.0, 1.0, z)] {
                        v.push([q.to_array(), [0.0, 0.0, z]]);
                    }
                }
            }
            _ => {
                for i in 0..N {
                    let (a, b) = (on(ang(i), 0.0), on(ang(i + 1), 0.0));
                    let n = Vec3::Y;
                    quad(&mut v, [(a * 0.86, n), (b * 0.86, n), (b, n), (a, n)]);
                }
            }
        }
        *range = start..v.len() as u32;
        start = v.len() as u32;
    }
    (v, ranges)
}

use glam::Vec3Swizzles;
