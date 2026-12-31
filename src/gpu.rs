use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::anatomy::{RenderMode, SimParticle, SkinFinish, SkinTone, SkinVertex, TargetParticle};
use crate::theme::AppPalette;

pub const SHADOW_MAP_SIZE: u32 = 2048;
pub const THERMAL_MAP_SIZE: u32 = 512;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SimUniforms {
    pub touch_pos: [f32; 4],
    pub touch_vel: [f32; 4],
    pub view_dir: [f32; 4],
    pub params0: [f32; 4],
    pub params1: [f32; 4],
    pub flags: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct RenderUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub cam_pos: [f32; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
    pub rim_cool: [f32; 4],
    pub warm_ember: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ShadowUniforms {
    pub light_view_proj: [[f32; 4]; 4],
    pub breath_heart: [f32; 4],
    pub touch_pos: [f32; 4],
    pub touch_vel: [f32; 4],
    pub touch_extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ThermalUniforms {
    pub uv_touch: [f32; 4],
    pub params: [f32; 4],
    pub dims: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SkinUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub light_view_proj: [[f32; 4]; 4],
    pub cam_pos: [f32; 4],
    pub light_dir: [f32; 4],
    pub albedo: [f32; 4],
    pub sss_color: [f32; 4],
    pub rim_cool: [f32; 4],
    pub warm_light: [f32; 4],
    pub touch_pos: [f32; 4],
    pub touch_vel: [f32; 4],
    pub touch_extra: [f32; 4],
}

/// Computes normalized direction toward the movable warm key light and a tight orthographic
/// light-space view-projection matrix for crisp 2048x2048 PCF self-shadowing.
pub fn compute_key_light(light_azimuth: f32, light_elevation: f32) -> (Vec3, Mat4) {
    let ce = light_elevation.cos();
    let dir = Vec3::new(
        light_azimuth.sin() * ce,
        light_elevation.sin(),
        light_azimuth.cos() * ce,
    )
    .normalize();
    let eye = dir * 2.6;
    let view = Mat4::look_at_rh(eye, Vec3::new(0.0, 0.05, 0.0), Vec3::Y);
    let proj = Mat4::orthographic_rh(-1.05, 1.05, -1.08, 1.08, 0.25, 5.8);
    (dir, proj * view)
}

pub struct ScenePipelines {
    // GPU Particle compute + dual render pipelines (Pure Constellation vs Depth-Tested Hybrid Veil)
    compute_pipeline: wgpu::ComputePipeline,
    particle_pipeline_pure: wgpu::RenderPipeline,
    particle_pipeline_veil: wgpu::RenderPipeline,
    sim_uniform_buf: wgpu::Buffer,
    render_uniform_buf: wgpu::Buffer,
    target_buf: wgpu::Buffer,
    sim_buf: wgpu::Buffer,
    compute_bg: wgpu::BindGroup,
    render_bg: wgpu::BindGroup,
    compute_bgl: wgpu::BindGroupLayout,
    render_bgl: wgpu::BindGroupLayout,
    pub particle_count: usize,

    // 2048x2048 PCF Shadow Map pipeline
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_uniform_buf: wgpu::Buffer,
    shadow_bg: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,

    // 512x512 Persistent GPU UV Thermal & Sheen Memory Compute pipeline
    thermal_pipeline: wgpu::ComputePipeline,
    thermal_uniform_buf: wgpu::Buffer,
    thermal_bg: wgpu::BindGroup,

    // Realistic Subdivided Skin PBR/SSS/Shadow/Thermal Pipeline
    skin_pipeline: wgpu::RenderPipeline,
    skin_uniform_buf: wgpu::Buffer,
    skin_bg: wgpu::BindGroup,
    skin_vb: wgpu::Buffer,
    skin_ib: wgpu::Buffer,
    skin_index_count: u32,
}

impl ScenePipelines {
    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        initial_targets: &[TargetParticle],
        initial_skin_verts: &[SkinVertex],
        initial_skin_indices: &[u32],
    ) -> Self {
        let sim_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sim.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/sim.wgsl").into()),
        });
        let render_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("render.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/render.wgsl").into()),
        });
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/shadow.wgsl").into()),
        });
        let thermal_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("thermal.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/thermal.wgsl").into()),
        });
        let skin_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("skin.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/skin.wgsl").into()),
        });

        // 1. Particle Compute & Render Layouts
        let compute_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("compute_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let render_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("render_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let compute_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("compute_layout"),
            bind_group_layouts: &[&compute_bgl],
            push_constant_ranges: &[],
        });
        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("particle_compute"),
            layout: Some(&compute_layout),
            module: &sim_shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let render_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("render_layout"),
            bind_group_layouts: &[&render_bgl],
            push_constant_ranges: &[],
        });
        let make_particle_pipeline = |depth: Option<wgpu::DepthStencilState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("particle_render"),
                layout: Some(&render_layout),
                vertex: wgpu::VertexState {
                    module: &render_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &render_shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: depth,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let particle_pipeline_pure = make_particle_pipeline(None);
        let particle_pipeline_veil = make_particle_pipeline(Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: -2,
                slope_scale: -1.0,
                clamp: 0.0,
            },
        }));

        // Shared 4-attribute SkinVertex layout
        let skin_vertex_attrs = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 3,
            },
        ];
        let skin_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SkinVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &skin_vertex_attrs,
        };

        // 2. 2048x2048 PCF Shadow Map Resources & Pipeline
        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_map_2048"),
            size: wgpu::Extent3d {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow_pcf_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_bgl"),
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
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_layout"),
            bind_group_layouts: &[&shadow_bgl],
            push_constant_ranges: &[],
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_pipeline"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_main"),
                buffers: std::slice::from_ref(&skin_vbl),
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Front), // Front-face culling eliminates self-shadow acne!
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.5,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let shadow_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow_uniforms"),
            size: std::mem::size_of::<ShadowUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_bg"),
            layout: &shadow_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: shadow_uniform_buf.as_entire_binding(),
            }],
        });

        // 3. 512x512 Persistent GPU UV Thermal Memory Compute Pipeline
        let thermal_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thermal_uv_buf"),
            size: (THERMAL_MAP_SIZE as u64) * (THERMAL_MAP_SIZE as u64) * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let thermal_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thermal_uniforms"),
            size: std::mem::size_of::<ThermalUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let thermal_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("thermal_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let thermal_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("thermal_layout"),
            bind_group_layouts: &[&thermal_bgl],
            push_constant_ranges: &[],
        });
        let thermal_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("thermal_compute"),
            layout: Some(&thermal_layout),
            module: &thermal_shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let thermal_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("thermal_bg"),
            layout: &thermal_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: thermal_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: thermal_buf.as_entire_binding(),
                },
            ],
        });

        // 4. Photorealistic Skin PBR/SSS/Shadow/Thermal Pipeline
        let skin_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skin_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let skin_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skin_layout"),
            bind_group_layouts: &[&skin_bgl],
            push_constant_ranges: &[],
        });
        let skin_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("skin_render"),
            layout: Some(&skin_layout),
            vertex: wgpu::VertexState {
                module: &skin_shader,
                entry_point: Some("vs_main"),
                buffers: std::slice::from_ref(&skin_vbl),
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &skin_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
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
            cache: None,
        });

        let sim_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sim_uniforms"),
            size: std::mem::size_of::<SimUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let render_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("render_uniforms"),
            size: std::mem::size_of::<RenderUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let skin_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("skin_uniforms"),
            size: std::mem::size_of::<SkinUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let skin_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("skin_bg"),
            layout: &skin_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: skin_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: thermal_buf.as_entire_binding(),
                },
            ],
        });

        let skin_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("skin_vb"),
            contents: bytemuck::cast_slice(initial_skin_verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let skin_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("skin_ib"),
            contents: bytemuck::cast_slice(initial_skin_indices),
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        });

        let (target_buf, sim_buf, compute_bg, render_bg) = Self::allocate_particle_buffers(
            device,
            &sim_uniform_buf,
            &render_uniform_buf,
            &compute_bgl,
            &render_bgl,
            initial_targets,
        );

        Self {
            compute_pipeline,
            particle_pipeline_pure,
            particle_pipeline_veil,
            sim_uniform_buf,
            render_uniform_buf,
            target_buf,
            sim_buf,
            compute_bg,
            render_bg,
            compute_bgl,
            render_bgl,
            particle_count: initial_targets.len(),
            shadow_pipeline,
            shadow_uniform_buf,
            shadow_bg,
            shadow_view,
            thermal_pipeline,
            thermal_uniform_buf,
            thermal_bg,
            skin_pipeline,
            skin_uniform_buf,
            skin_bg,
            skin_vb,
            skin_ib,
            skin_index_count: initial_skin_indices.len() as u32,
        }
    }

    fn allocate_particle_buffers(
        device: &wgpu::Device,
        sim_uniform_buf: &wgpu::Buffer,
        render_uniform_buf: &wgpu::Buffer,
        compute_bgl: &wgpu::BindGroupLayout,
        render_bgl: &wgpu::BindGroupLayout,
        targets: &[TargetParticle],
    ) -> (wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup, wgpu::BindGroup) {
        let sims: Vec<SimParticle> = targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let phase = ((i as u32).wrapping_mul(2654435761) >> 8) as f32 / 16_777_216.0;
                SimParticle {
                    pos_warmth: [t.pos_breath[0], t.pos_breath[1], t.pos_breath[2], 0.0],
                    vel_phase: [0.0, 0.0, 0.0, phase],
                    prev_pos: [t.pos_breath[0], t.pos_breath[1], t.pos_breath[2], 0.0],
                }
            })
            .collect();

        let target_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("target_particles"),
            contents: bytemuck::cast_slice(targets),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let sim_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sim_particles"),
            contents: bytemuck::cast_slice(&sims),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let compute_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("compute_bg"),
            layout: compute_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sim_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: target_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: sim_buf.as_entire_binding(),
                },
            ],
        });
        let render_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("render_bg"),
            layout: render_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: render_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: target_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: sim_buf.as_entire_binding(),
                },
            ],
        });

        (target_buf, sim_buf, compute_bg, render_bg)
    }

    pub fn upload_skin_mesh(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        verts: &[SkinVertex],
        indices: &[u32],
    ) {
        let vb_bytes = bytemuck::cast_slice(verts);
        let ib_bytes = bytemuck::cast_slice(indices);
        if vb_bytes.len() as u64 == self.skin_vb.size()
            && ib_bytes.len() as u64 == self.skin_ib.size()
        {
            queue.write_buffer(&self.skin_vb, 0, vb_bytes);
            queue.write_buffer(&self.skin_ib, 0, ib_bytes);
        } else {
            self.skin_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("skin_vb"),
                contents: vb_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            self.skin_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("skin_ib"),
                contents: ib_bytes,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            });
        }
        self.skin_index_count = indices.len() as u32;
    }

    pub fn upload_targets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        targets: &[TargetParticle],
    ) {
        if targets.len() == self.particle_count {
            queue.write_buffer(&self.target_buf, 0, bytemuck::cast_slice(targets));
        } else {
            let (tbuf, sbuf, cbg, rbg) = Self::allocate_particle_buffers(
                device,
                &self.sim_uniform_buf,
                &self.render_uniform_buf,
                &self.compute_bgl,
                &self.render_bgl,
                targets,
            );
            self.target_buf = tbuf;
            self.sim_buf = sbuf;
            self.compute_bg = cbg;
            self.render_bg = rbg;
            self.particle_count = targets.len();
        }
    }

    pub fn dispatch_compute(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        uniforms: &SimUniforms,
    ) {
        queue.write_buffer(&self.sim_uniform_buf, 0, bytemuck::bytes_of(uniforms));
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("particle_sim_pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&self.compute_pipeline);
        cpass.set_bind_group(0, &self.compute_bg, &[]);
        cpass.dispatch_workgroups((self.particle_count as u32).div_ceil(256), 1, 1);
    }

    pub fn dispatch_thermal(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        uniforms: &ThermalUniforms,
    ) {
        queue.write_buffer(&self.thermal_uniform_buf, 0, bytemuck::bytes_of(uniforms));
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("thermal_uv_pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&self.thermal_pipeline);
        cpass.set_bind_group(0, &self.thermal_bg, &[]);
        cpass.dispatch_workgroups(
            THERMAL_MAP_SIZE.div_ceil(16),
            THERMAL_MAP_SIZE.div_ceil(16),
            1,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        mode: RenderMode,
        bg_linear: [f64; 3],
        shadow_u: &ShadowUniforms,
        skin_u: &SkinUniforms,
        render_u: &RenderUniforms,
        is_cloud: bool,
    ) {
        let show_skin = !is_cloud && (mode == RenderMode::Skin || mode == RenderMode::Veil);
        let show_particles = is_cloud || mode == RenderMode::Particles || mode == RenderMode::Veil;

        if show_skin {
            // Pass 0: Render 2048x2048 directional shadow depth map!
            queue.write_buffer(&self.shadow_uniform_buf, 0, bytemuck::bytes_of(shadow_u));
            {
                let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow_map_pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.shadow_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                spass.set_pipeline(&self.shadow_pipeline);
                spass.set_bind_group(0, &self.shadow_bg, &[]);
                spass.set_vertex_buffer(0, self.skin_vb.slice(..));
                spass.set_index_buffer(self.skin_ib.slice(..), wgpu::IndexFormat::Uint32);
                spass.draw_indexed(0..self.skin_index_count, 0, 0..1);
            }

            queue.write_buffer(&self.skin_uniform_buf, 0, bytemuck::bytes_of(skin_u));
        }
        if show_particles {
            queue.write_buffer(&self.render_uniform_buf, 0, bytemuck::bytes_of(render_u));
        }

        // Pass 1: Realistic Skin + Optional Depth-Tested Veil Particles
        if show_skin {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("skin_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg_linear[0],
                            g: bg_linear[1],
                            b: bg_linear[2],
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.skin_pipeline);
            rpass.set_bind_group(0, &self.skin_bg, &[]);
            rpass.set_vertex_buffer(0, self.skin_vb.slice(..));
            rpass.set_index_buffer(self.skin_ib.slice(..), wgpu::IndexFormat::Uint32);
            rpass.draw_indexed(0..self.skin_index_count, 0, 0..1);

            if show_particles {
                rpass.set_pipeline(&self.particle_pipeline_veil);
                rpass.set_bind_group(0, &self.render_bg, &[]);
                rpass.draw(0..6, 0..self.particle_count as u32);
            }
        } else {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("particle_only_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg_linear[0],
                            g: bg_linear[1],
                            b: bg_linear[2],
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.particle_pipeline_pure);
            rpass.set_bind_group(0, &self.render_bg, &[]);
            rpass.draw(0..6, 0..self.particle_count as u32);
        }
    }
}

fn create_depth_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth_tex"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

pub struct GpuContext {
    pub surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    pub depth_view: wgpu::TextureView,
    pub pipelines: ScenePipelines,
    pub egui_renderer: egui_wgpu::Renderer,
}

impl GpuContext {
    pub fn new(
        window: Arc<Window>,
        initial_targets: &[TargetParticle],
        initial_skin_verts: &[SkinVertex],
        initial_skin_indices: &[u32],
    ) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .expect("create Vulkan wgpu surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("No compatible Vulkan GPU adapter found");

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("almost_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .expect("create wgpu device");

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
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_texture(&device, config.width, config.height);
        let pipelines = ScenePipelines::new(
            &device,
            format,
            initial_targets,
            initial_skin_verts,
            initial_skin_indices,
        );
        let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);

        Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            pipelines,
            egui_renderer,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_texture(&self.device, width, height);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_offscreen_png(
    mode: RenderMode,
    targets: &[TargetParticle],
    skin_verts: &[SkinVertex],
    skin_indices: &[u32],
    skin_tone: SkinTone,
    skin_finish: SkinFinish,
    light_angle: f32,
    cam_target: Vec3,
    yaw: f32,
    pitch: f32,
    dist: f32,
    width: u32,
    height: u32,
    palette: &AppPalette,
    is_cloud: bool,
    output_path: &str,
) -> Result<(), String> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok_or_else(|| "No Vulkan GPU adapter available".to_string())?;

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("almost_offscreen"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("Failed to create GPU device: {e}"))?;

    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let pipelines = ScenePipelines::new(&device, format, targets, skin_verts, skin_indices);

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen_tex"),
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
    });
    let color_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = create_depth_texture(&device, width, height);

    let cp = pitch.cos();
    let sp = pitch.sin();
    let sy = yaw.sin();
    let cy = yaw.cos();
    let cam_pos = cam_target + Vec3::new(sy * cp * dist, sp * dist, cy * cp * dist);
    let view_mat = Mat4::look_at_rh(cam_pos, cam_target, Vec3::Y);
    let proj_mat = Mat4::perspective_rh(
        38.0_f32.to_radians(),
        width as f32 / height as f32,
        0.02,
        30.0,
    );
    let fwd = (cam_target - cam_pos).normalize();
    let right = fwd.cross(Vec3::Y).normalize();
    let up = right.cross(fwd).normalize();

    let (light_dir, light_vp) = compute_key_light(light_angle, 0.44);
    let (albedo, sss, _) = skin_tone.colors();
    let veil_dim = if mode == RenderMode::Veil { 0.78 } else { 1.0 };

    let shadow_u = ShadowUniforms {
        light_view_proj: light_vp.to_cols_array_2d(),
        breath_heart: [0.5, 0.25, 0.25, 0.0],
        touch_pos: [0.0; 4],
        touch_vel: [0.0; 4],
        touch_extra: [0.28, 0.0, 0.0, 0.0],
    };

    let skin_u = SkinUniforms {
        view_proj: (proj_mat * view_mat).to_cols_array_2d(),
        light_view_proj: light_vp.to_cols_array_2d(),
        cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, 0.0],
        light_dir: [light_dir.x, light_dir.y, light_dir.z, 0.65],
        albedo: [albedo[0], albedo[1], albedo[2], 0.5],
        sss_color: [sss[0], sss[1], sss[2], 0.25],
        rim_cool: [
            palette.rim_cool[0],
            palette.rim_cool[1],
            palette.rim_cool[2],
            veil_dim,
        ],
        warm_light: [
            palette.warm_ember[0],
            palette.warm_ember[1],
            palette.warm_ember[2],
            0.25,
        ],
        touch_pos: [0.0; 4],
        touch_vel: [0.0; 4],
        touch_extra: [0.28, skin_finish.sheen_param(), 0.90, 0.0],
    };

    let density_scale = (200_000.0 / targets.len() as f32).sqrt().clamp(0.70, 1.25);
    let particle_alpha = if mode == RenderMode::Veil { 0.20 } else { 0.34 };
    let particle_size = if mode == RenderMode::Veil {
        0.0020
    } else {
        0.0026
    };
    let render_u = RenderUniforms {
        view_proj: (proj_mat * view_mat).to_cols_array_2d(),
        cam_pos: [
            cam_pos.x,
            cam_pos.y,
            cam_pos.z,
            width as f32 / height as f32,
        ],
        cam_right: [right.x, right.y, right.z, particle_size * density_scale],
        cam_up: [up.x, up.y, up.z, 0.25],
        rim_cool: [
            palette.rim_cool[0],
            palette.rim_cool[1],
            palette.rim_cool[2],
            particle_alpha * density_scale,
        ],
        warm_ember: [
            palette.warm_ember[0],
            palette.warm_ember[1],
            palette.warm_ember[2],
            0.0,
        ],
    };

    let bytes_per_row = (width * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (bytes_per_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    pipelines.draw_scene(
        &mut encoder,
        &queue,
        &color_view,
        &depth_view,
        mode,
        palette.bg_linear(),
        &shadow_u,
        &skin_u,
        &render_u,
        is_cloud,
    );
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv()
        .map_err(|_| "GPU readback channel error".to_string())?
        .map_err(|e| format!("GPU map error: {e:?}"))?;

    let data = slice.get_mapped_range();
    let file = std::fs::File::create(output_path).map_err(|e| format!("Create PNG failed: {e}"))?;
    let mut png_enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    png_enc.set_color(png::ColorType::Rgba);
    png_enc.set_depth(png::BitDepth::Eight);
    let mut writer = png_enc
        .write_header()
        .map_err(|e| format!("PNG header failed: {e}"))?;

    let mut tight = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        let start = y * bytes_per_row as usize;
        tight.extend_from_slice(&data[start..start + (width * 4) as usize]);
    }
    writer
        .write_image_data(&tight)
        .map_err(|e| format!("PNG write failed: {e}"))?;
    Ok(())
}
