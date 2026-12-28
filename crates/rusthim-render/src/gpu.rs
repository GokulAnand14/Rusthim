//! Core `wgpu` 4x MSAA 2D/3D GPU renderer with decoupled fill/stroke Bezier caching.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, Mat4};
use rayon::prelude::*;
use rusthim_anim::SceneEvalState;
use rusthim_core::{Mesh3D, MobjectId, VMobject, Vertex3D};
use thiserror::Error;
use wgpu::util::DeviceExt;

use crate::tessellator::{
    TessellatedFill, TessellatedStroke, VectorVertex, tessellate_fill, tessellate_stroke,
};

pub const MSAA_SAMPLE_COUNT: u32 = 4;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("no compatible GPU adapter found")]
    NoAdapter,
    #[error("GPU device request failed: {0}")]
    DeviceRequest(#[from] wgpu::RequestDeviceError),
    #[error("surface creation failed: {0}")]
    SurfaceCreate(#[from] wgpu::CreateSurfaceError),
    #[error("event loop error: {0}")]
    EventLoop(String),
    #[error("ffmpeg binary not found in PATH")]
    FfmpegMissing,
    #[error("ffmpeg failed (exit {0:?}): {1}")]
    FfmpegFailed(Option<i32>, String),
    #[error("PNG encode error: {0}")]
    PngEncode(#[from] png::EncodingError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    fixed_proj: [[f32; 4]; 4],
    eye_pos: [f32; 4],
    light_dir: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct VectorInstance {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    flags: u32,
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct MeshInstance {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    tint: [f32; 4],
    params: [f32; 4],
}

#[derive(Default)]
struct CachedVectorGpu {
    fill_version: u64,
    fill_vb: Option<wgpu::Buffer>,
    fill_ib: Option<wgpu::Buffer>,
    fill_indices: u32,
    stroke_version: u64,
    stroke_vb: Option<wgpu::Buffer>,
    stroke_ib: Option<wgpu::Buffer>,
    stroke_indices: u32,
}

struct CachedMeshGpu {
    version: u64,
    vert_count: usize,
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    indices: u32,
    wire_ib: Option<wgpu::Buffer>,
    wire_indices: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RenderStats {
    pub draw_calls: u32,
    pub triangles: u32,
    pub tessellated_objects: u32,
    pub cached_objects: u32,
}

struct VectorDrawCmd {
    id: MobjectId,
    is_stroke: bool,
    instance_idx: u32,
    use_depth: bool,
    z_order: f32,
    fixed: bool,
    seq: usize,
}

struct MeshDrawCmd {
    id: MobjectId,
    instance_idx: u32,
    opaque: bool,
    has_wire: bool,
}

pub struct GpuRenderer {
    pub format: wgpu::TextureFormat,
    frame_uniform_buf: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,

    vec_instance_layout: wgpu::BindGroupLayout,
    vec_instance_buf: wgpu::Buffer,
    vec_instance_capacity: usize,
    vec_instance_bind_group: wgpu::BindGroup,

    mesh_instance_layout: wgpu::BindGroupLayout,
    mesh_instance_buf: wgpu::Buffer,
    mesh_instance_capacity: usize,
    mesh_instance_bind_group: wgpu::BindGroup,

    vector_depth_pipeline: wgpu::RenderPipeline,
    vector_hud_pipeline: wgpu::RenderPipeline,
    mesh_opaque_pipeline: wgpu::RenderPipeline,
    mesh_transparent_pipeline: wgpu::RenderPipeline,
    wire_pipeline: wgpu::RenderPipeline,

    msaa_tex: wgpu::Texture,
    msaa_view: wgpu::TextureView,
    depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    width: u32,
    height: u32,

    vector_cache: HashMap<MobjectId, CachedVectorGpu>,
    mesh_cache: HashMap<MobjectId, CachedMeshGpu>,
}

impl GpuRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rusthim_shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<FrameUniforms>() as u64),
                },
                count: None,
            }],
        });

        let vec_instance_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("vec_instance_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let mesh_instance_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("mesh_instance_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let frame_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame_uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_bg"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_uniform_buf.as_entire_binding(),
            }],
        });

        let vec_instance_capacity = 256;
        let vec_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vec_instances"),
            size: (vec_instance_capacity * std::mem::size_of::<VectorInstance>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vec_instance_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vec_inst_bg"),
            layout: &vec_instance_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: vec_instance_buf.as_entire_binding(),
            }],
        });

        let mesh_instance_capacity = 64;
        let mesh_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh_instances"),
            size: (mesh_instance_capacity * std::mem::size_of::<MeshInstance>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mesh_instance_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mesh_inst_bg"),
            layout: &mesh_instance_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: mesh_instance_buf.as_entire_binding(),
            }],
        });

        let vector_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vector_pipeline_layout"),
                bind_group_layouts: &[Some(&frame_layout), Some(&vec_instance_layout)],
                immediate_size: 0,
            });

        let mesh_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("mesh_pipeline_layout"),
                bind_group_layouts: &[Some(&frame_layout), Some(&mesh_instance_layout)],
                immediate_size: 0,
            });

        let vec_vert_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VectorVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            }],
        };

        let make_vector_pipeline = |label: &str, depth_compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&vector_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_vector"),
                    compilation_options: Default::default(),
                    buffers: &[Some(vec_vert_layout.clone())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_vector"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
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
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(depth_compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: MSAA_SAMPLE_COUNT,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache: None,
            })
        };

        let vector_depth_pipeline =
            make_vector_pipeline("vector_depth_pipeline", wgpu::CompareFunction::LessEqual);
        let vector_hud_pipeline =
            make_vector_pipeline("vector_hud_pipeline", wgpu::CompareFunction::Always);

        let mesh_vert_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3D>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 24,
                    shader_location: 2,
                },
            ],
        };

        let make_mesh_pipeline = |label: &str,
                                  frag_entry: &str,
                                  topology: wgpu::PrimitiveTopology,
                                  depth_write: bool,
                                  depth_compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&mesh_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_mesh"),
                    compilation_options: Default::default(),
                    buffers: &[Some(mesh_vert_layout.clone())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(frag_entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(depth_compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: MSAA_SAMPLE_COUNT,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache: None,
            })
        };

        let mesh_opaque_pipeline = make_mesh_pipeline(
            "mesh_opaque",
            "fs_mesh",
            wgpu::PrimitiveTopology::TriangleList,
            true,
            wgpu::CompareFunction::Less,
        );
        let mesh_transparent_pipeline = make_mesh_pipeline(
            "mesh_transparent",
            "fs_mesh",
            wgpu::PrimitiveTopology::TriangleList,
            false,
            wgpu::CompareFunction::LessEqual,
        );
        let wire_pipeline = make_mesh_pipeline(
            "mesh_wire",
            "fs_wire",
            wgpu::PrimitiveTopology::LineList,
            false,
            wgpu::CompareFunction::LessEqual,
        );

        let (msaa_tex, msaa_view, depth_tex, depth_view) =
            Self::create_msaa_and_depth(device, format, width, height);

        Self {
            format,
            frame_uniform_buf,
            frame_bind_group,
            vec_instance_layout,
            vec_instance_buf,
            vec_instance_capacity,
            vec_instance_bind_group,
            mesh_instance_layout,
            mesh_instance_buf,
            mesh_instance_capacity,
            mesh_instance_bind_group,
            vector_depth_pipeline,
            vector_hud_pipeline,
            mesh_opaque_pipeline,
            mesh_transparent_pipeline,
            wire_pipeline,
            msaa_tex,
            msaa_view,
            depth_tex,
            depth_view,
            width,
            height,
            vector_cache: HashMap::new(),
            mesh_cache: HashMap::new(),
        }
    }

    fn create_msaa_and_depth(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let msaa_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("msaa_color"),
            size,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaa_view = msaa_tex.create_view(&Default::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("msaa_depth"),
            size,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());
        (msaa_tex, msaa_view, depth_tex, depth_view)
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w != self.width || h != self.height {
            self.width = w;
            self.height = h;
            let (mt, mv, dt, dv) = Self::create_msaa_and_depth(device, self.format, w, h);
            self.msaa_tex = mt;
            self.msaa_view = mv;
            self.depth_tex = dt;
            self.depth_view = dv;
        }
    }

    pub fn render_state(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        resolve_view: &wgpu::TextureView,
        state: &SceneEvalState,
        width: u32,
        height: u32,
    ) -> RenderStats {
        self.resize(device, width, height);
        let aspect = self.width as f64 / self.height.max(1) as f64;
        let eye = state.camera.eye_position_f32();
        let frame_uni = FrameUniforms {
            view_proj: state.camera.view_projection_f32(aspect).to_cols_array_2d(),
            fixed_proj: state
                .camera
                .fixed_in_frame_projection_f32(aspect)
                .to_cols_array_2d(),
            eye_pos: [eye[0], eye[1], eye[2], 1.0],
            light_dir: [0.45, 0.55, 0.72, 0.0],
        };
        queue.write_buffer(&self.frame_uniform_buf, 0, bytemuck::bytes_of(&frame_uni));

        let mut stats = RenderStats::default();

        // 1. Collect visible VMobjects
        let mut renderables: Vec<(DMat4, &VMobject)> = Vec::new();
        for v in &state.vobjects {
            v.collect_renderables(DMat4::IDENTITY, &mut renderables);
        }

        // Decoupled fill vs stroke invalidation: Create/Write only re-tessellate strokes!
        let dirty_fills: Vec<&VMobject> = renderables
            .iter()
            .filter_map(|(_, m)| {
                let needs = self
                    .vector_cache
                    .get(&m.id)
                    .map(|c| c.fill_version != m.fill_version)
                    .unwrap_or(true);
                if needs { Some(*m) } else { None }
            })
            .collect();

        let dirty_strokes: Vec<&VMobject> = renderables
            .iter()
            .filter_map(|(_, m)| {
                let needs = self
                    .vector_cache
                    .get(&m.id)
                    .map(|c| c.stroke_version != m.geometry_version)
                    .unwrap_or(true);
                if needs { Some(*m) } else { None }
            })
            .collect();

        stats.tessellated_objects = dirty_strokes.len().max(dirty_fills.len()) as u32;
        stats.cached_objects = (renderables.len() - dirty_strokes.len()) as u32;

        if self.vector_cache.len() > renderables.len() * 2 + 256 {
            let live_ids: HashSet<MobjectId> = renderables.iter().map(|(_, m)| m.id).collect();
            self.vector_cache.retain(|id, _| live_ids.contains(id));
        }

        if !dirty_fills.is_empty() {
            let fills: Vec<(MobjectId, u64, TessellatedFill)> = dirty_fills
                .par_iter()
                .map(|m| (m.id, m.fill_version, tessellate_fill(m)))
                .collect();

            for (id, ver, f) in fills {
                let entry = self.vector_cache.entry(id).or_default();
                entry.fill_version = ver;
                if !f.indices.is_empty() {
                    entry.fill_vb = Some(device.create_buffer_init(
                        &wgpu::util::BufferInitDescriptor {
                            label: Some("fill_vb"),
                            contents: bytemuck::cast_slice(&f.vertices),
                            usage: wgpu::BufferUsages::VERTEX,
                        },
                    ));
                    entry.fill_ib = Some(device.create_buffer_init(
                        &wgpu::util::BufferInitDescriptor {
                            label: Some("fill_ib"),
                            contents: bytemuck::cast_slice(&f.indices),
                            usage: wgpu::BufferUsages::INDEX,
                        },
                    ));
                    entry.fill_indices = f.indices.len() as u32;
                } else {
                    entry.fill_vb = None;
                    entry.fill_ib = None;
                    entry.fill_indices = 0;
                }
            }
        }

        if !dirty_strokes.is_empty() {
            let strokes: Vec<(MobjectId, u64, TessellatedStroke)> = dirty_strokes
                .par_iter()
                .map(|m| (m.id, m.geometry_version, tessellate_stroke(m)))
                .collect();

            for (id, ver, s) in strokes {
                let entry = self.vector_cache.entry(id).or_default();
                entry.stroke_version = ver;
                if !s.indices.is_empty() {
                    entry.stroke_vb = Some(device.create_buffer_init(
                        &wgpu::util::BufferInitDescriptor {
                            label: Some("stroke_vb"),
                            contents: bytemuck::cast_slice(&s.vertices),
                            usage: wgpu::BufferUsages::VERTEX,
                        },
                    ));
                    entry.stroke_ib = Some(device.create_buffer_init(
                        &wgpu::util::BufferInitDescriptor {
                            label: Some("stroke_ib"),
                            contents: bytemuck::cast_slice(&s.indices),
                            usage: wgpu::BufferUsages::INDEX,
                        },
                    ));
                    entry.stroke_indices = s.indices.len() as u32;
                } else {
                    entry.stroke_vb = None;
                    entry.stroke_ib = None;
                    entry.stroke_indices = 0;
                }
            }
        }

        // Build vector instance buffer and draw order
        let mut vec_instances = Vec::with_capacity(renderables.len() * 2);
        let mut vec_cmds = Vec::with_capacity(renderables.len() * 2);

        for (seq, (world, m)) in renderables.iter().enumerate() {
            let Some(cached) = self.vector_cache.get(&m.id) else {
                continue;
            };
            let model = world.as_mat4().to_cols_array_2d();
            let flags = if m.style.fixed_in_frame { 1u32 } else { 0u32 };
            let use_depth = m.style.depth_test && !m.style.fixed_in_frame;

            let push_fill = |vec_instances: &mut Vec<VectorInstance>,
                             vec_cmds: &mut Vec<VectorDrawCmd>| {
                if cached.fill_indices > 0 && m.style.fill_opacity > 1e-4 {
                    let inst_idx = vec_instances.len() as u32;
                    let c = m
                        .style
                        .fill_color
                        .with_alpha(m.style.fill_color.a * m.style.fill_opacity)
                        .to_linear_array();
                    vec_instances.push(VectorInstance {
                        model,
                        color: c,
                        flags,
                        _pad: [0; 3],
                    });
                    vec_cmds.push(VectorDrawCmd {
                        id: m.id,
                        is_stroke: false,
                        instance_idx: inst_idx,
                        use_depth,
                        z_order: m.z_index,
                        fixed: m.style.fixed_in_frame,
                        seq,
                    });
                }
            };

            let push_stroke = |vec_instances: &mut Vec<VectorInstance>,
                               vec_cmds: &mut Vec<VectorDrawCmd>| {
                if cached.stroke_indices > 0 && m.style.stroke_opacity > 1e-4 {
                    let inst_idx = vec_instances.len() as u32;
                    let c = m
                        .style
                        .stroke_color
                        .with_alpha(m.style.stroke_color.a * m.style.stroke_opacity)
                        .to_linear_array();
                    vec_instances.push(VectorInstance {
                        model,
                        color: c,
                        flags,
                        _pad: [0; 3],
                    });
                    vec_cmds.push(VectorDrawCmd {
                        id: m.id,
                        is_stroke: true,
                        instance_idx: inst_idx,
                        use_depth,
                        z_order: m.z_index + 0.0001,
                        fixed: m.style.fixed_in_frame,
                        seq,
                    });
                }
            };

            if m.style.draw_stroke_behind_fill {
                push_stroke(&mut vec_instances, &mut vec_cmds);
                push_fill(&mut vec_instances, &mut vec_cmds);
            } else {
                push_fill(&mut vec_instances, &mut vec_cmds);
                push_stroke(&mut vec_instances, &mut vec_cmds);
            }
        }

        vec_cmds.sort_by(|a, b| {
            a.fixed
                .cmp(&b.fixed)
                .then_with(|| a.z_order.total_cmp(&b.z_order))
                .then_with(|| a.seq.cmp(&b.seq))
        });

        if !vec_instances.is_empty() {
            if vec_instances.len() > self.vec_instance_capacity {
                self.vec_instance_capacity = (vec_instances.len() * 2).max(256);
                self.vec_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("vec_instances"),
                    size: (self.vec_instance_capacity * std::mem::size_of::<VectorInstance>())
                        as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.vec_instance_bind_group =
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("vec_inst_bg"),
                        layout: &self.vec_instance_layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.vec_instance_buf.as_entire_binding(),
                        }],
                    });
            }
            queue.write_buffer(&self.vec_instance_buf, 0, bytemuck::cast_slice(&vec_instances));
        }

        // 2. Upload dirty 3D Meshes & pack instances
        let mut mesh_instances = Vec::new();
        let mut mesh_cmds = Vec::new();
        for mesh in &state.meshes {
            if !mesh.visible || mesh.indices().is_empty() || mesh.material.opacity <= 1e-4 {
                continue;
            }
            let needs_upload = self
                .mesh_cache
                .get(&mesh.id)
                .map(|c| c.version != mesh.geometry_version)
                .unwrap_or(true);
            if needs_upload {
                self.upload_mesh(device, queue, mesh);
            }
            let inst_idx = mesh_instances.len() as u32;
            let model_f32: Mat4 = mesh.transform.as_mat4();
            let normal_mat = model_f32.inverse().transpose();
            let wire_tint = mesh
                .material
                .wireframe_color
                .map(|c| c.to_linear_array())
                .unwrap_or([0.0; 4]);
            mesh_instances.push(MeshInstance {
                model: model_f32.to_cols_array_2d(),
                normal_mat: normal_mat.to_cols_array_2d(),
                tint: wire_tint,
                params: [
                    mesh.material.opacity,
                    if mesh.material.shaded { 1.0 } else { 0.0 },
                    0.0,
                    0.0,
                ],
            });
            mesh_cmds.push(MeshDrawCmd {
                id: mesh.id,
                instance_idx: inst_idx,
                opaque: mesh.material.opacity >= 0.995,
                has_wire: mesh.material.wireframe_color.is_some(),
            });
        }

        if !mesh_instances.is_empty() {
            if mesh_instances.len() > self.mesh_instance_capacity {
                self.mesh_instance_capacity = (mesh_instances.len() * 2).max(64);
                self.mesh_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("mesh_instances"),
                    size: (self.mesh_instance_capacity * std::mem::size_of::<MeshInstance>())
                        as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.mesh_instance_bind_group =
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("mesh_inst_bg"),
                        layout: &self.mesh_instance_layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.mesh_instance_buf.as_entire_binding(),
                        }],
                    });
            }
            queue.write_buffer(
                &self.mesh_instance_buf,
                0,
                bytemuck::cast_slice(&mesh_instances),
            );
        }

        // 3. Execute single 4x MSAA RenderPass
        let bg = state.camera.background_color.to_linear_array();
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rusthim_main_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.msaa_view,
                depth_slice: None,
                resolve_target: Some(resolve_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: bg[0] as f64,
                        g: bg[1] as f64,
                        b: bg[2] as f64,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        rpass.set_bind_group(0, &self.frame_bind_group, &[]);

        if !mesh_cmds.is_empty() {
            rpass.set_bind_group(1, &self.mesh_instance_bind_group, &[]);
            rpass.set_pipeline(&self.mesh_opaque_pipeline);
            for cmd in mesh_cmds.iter().filter(|c| c.opaque) {
                if let Some(m) = self.mesh_cache.get(&cmd.id) {
                    rpass.set_vertex_buffer(0, m.vb.slice(..));
                    rpass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..m.indices, 0, cmd.instance_idx..cmd.instance_idx + 1);
                    stats.draw_calls += 1;
                    stats.triangles += m.indices / 3;
                }
            }
            rpass.set_pipeline(&self.mesh_transparent_pipeline);
            for cmd in mesh_cmds.iter().filter(|c| !c.opaque) {
                if let Some(m) = self.mesh_cache.get(&cmd.id) {
                    rpass.set_vertex_buffer(0, m.vb.slice(..));
                    rpass.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..m.indices, 0, cmd.instance_idx..cmd.instance_idx + 1);
                    stats.draw_calls += 1;
                    stats.triangles += m.indices / 3;
                }
            }
            rpass.set_pipeline(&self.wire_pipeline);
            for cmd in mesh_cmds.iter().filter(|c| c.has_wire) {
                if let Some(m) = self.mesh_cache.get(&cmd.id) {
                    if let Some(wire_ib) = &m.wire_ib {
                        rpass.set_vertex_buffer(0, m.vb.slice(..));
                        rpass.set_index_buffer(wire_ib.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(
                            0..m.wire_indices,
                            0,
                            cmd.instance_idx..cmd.instance_idx + 1,
                        );
                        stats.draw_calls += 1;
                    }
                }
            }
        }

        if !vec_cmds.is_empty() {
            rpass.set_bind_group(1, &self.vec_instance_bind_group, &[]);
            let mut active_depth_pipeline: Option<bool> = None;
            for cmd in &vec_cmds {
                if active_depth_pipeline != Some(cmd.use_depth) {
                    if cmd.use_depth {
                        rpass.set_pipeline(&self.vector_depth_pipeline);
                    } else {
                        rpass.set_pipeline(&self.vector_hud_pipeline);
                    }
                    active_depth_pipeline = Some(cmd.use_depth);
                }
                if let Some(cached) = self.vector_cache.get(&cmd.id) {
                    let (vb, ib, count) = if cmd.is_stroke {
                        (&cached.stroke_vb, &cached.stroke_ib, cached.stroke_indices)
                    } else {
                        (&cached.fill_vb, &cached.fill_ib, cached.fill_indices)
                    };
                    if let (Some(vb), Some(ib)) = (vb, ib) {
                        rpass.set_vertex_buffer(0, vb.slice(..));
                        rpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..count, 0, cmd.instance_idx..cmd.instance_idx + 1);
                        stats.draw_calls += 1;
                        stats.triangles += count / 3;
                    }
                }
            }
        }

        stats
    }

    fn upload_mesh(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: &Mesh3D) {
        let verts = mesh.vertices();
        if let Some(existing) = self.mesh_cache.get_mut(&mesh.id)
            && existing.vert_count == verts.len()
            && existing.indices as usize == mesh.indices().len()
        {
            queue.write_buffer(&existing.vb, 0, bytemuck::cast_slice(verts));
            existing.version = mesh.geometry_version;
            return;
        }
        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh_vb"),
            contents: bytemuck::cast_slice(verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh_ib"),
            contents: bytemuck::cast_slice(mesh.indices()),
            usage: wgpu::BufferUsages::INDEX,
        });
        let wire = mesh.wire_indices();
        let (wire_ib, wire_indices) = if !wire.is_empty() {
            let wib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh_wire_ib"),
                contents: bytemuck::cast_slice(wire),
                usage: wgpu::BufferUsages::INDEX,
            });
            (Some(wib), wire.len() as u32)
        } else {
            (None, 0)
        };
        self.mesh_cache.insert(
            mesh.id,
            CachedMeshGpu {
                version: mesh.geometry_version,
                vert_count: verts.len(),
                vb,
                ib,
                indices: mesh.indices().len() as u32,
                wire_ib,
                wire_indices,
            },
        );
    }
}

pub fn create_headless_device() -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), RenderError>
{
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .map_err(|_| RenderError::NoAdapter)?;

    let info = adapter.get_info();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    Ok((device, queue, info))
}
