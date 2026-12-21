use island_core::Game;
use std::sync::Arc;
use wgpu as g;
use winit::window::Window;

#[derive(Clone, Copy)]
pub struct PauseHud {
    pub controller_ready: bool,
    pub mouse_speed: u8,
    pub backup_status: u8,
}

pub struct Gpu {
    instance: g::Instance,
    surface: g::Surface<'static>,
    device: g::Device,
    queue: g::Queue,
    config: g::SurfaceConfiguration,
    world: g::RenderPipeline,
    hud: g::RenderPipeline,
    uniform: g::Buffer,
    bind: g::BindGroup,
    depth: g::TextureView,
    vertices: g::Buffer,
    count: u32,
    revision: Option<u32>,
    mesh: Vec<f32>,
}
impl Gpu {
    pub async fn new(
        window: Arc<Window>,
        display: winit::event_loop::OwnedDisplayHandle,
        require_hardware_gl: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = g::Instance::new(g::InstanceDescriptor::new_with_display_handle_from_env(
            Box::new(display),
        ));
        let size = window.inner_size();
        let surface = instance.create_surface(window)?;
        let adapter = instance
            .request_adapter(&g::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        if require_hardware_gl {
            let info = adapter.get_info();
            if info.backend != g::Backend::Gl
                || !matches!(
                    info.device_type,
                    g::DeviceType::IntegratedGpu | g::DeviceType::DiscreteGpu
                )
            {
                return Err(format!(
                    "Expected a known hardware GL adapter, got {:?} / {:?} ({})",
                    info.backend, info.device_type, info.name
                )
                .into());
            }
            println!("desktop hardware GL adapter: {}", info.name);
        }
        let (device, queue) = adapter
            .request_device(&g::DeviceDescriptor::default())
            .await?;
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("No graphics surface format")?;
        config.present_mode = g::PresentMode::Fifo;
        surface.configure(&device, &config);
        let depth = Self::depth(&device, &config);
        let uniform = Self::buffer(&device, 48, g::BufferUsages::UNIFORM);
        let layout = device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[g::BindGroupLayoutEntry {
                binding: 0,
                visibility: g::ShaderStages::VERTEX,
                ty: g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind = device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("camera"),
            layout: &layout,
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("island"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let shader = device.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("island"),
            source: g::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let attributes = g::vertex_attr_array![0=>Float32x3,1=>Float32x3];
        let geometry = [Some(g::VertexBufferLayout {
            array_stride: 24,
            step_mode: g::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let build = |hud: bool| {
            device.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some(if hud { "hud" } else { "terrain" }),
                layout: Some(&pipeline_layout),
                vertex: g::VertexState {
                    module: &shader,
                    entry_point: Some(if hud { "hud_vs" } else { "terrain_vs" }),
                    buffers: if hud { &[] } else { &geometry },
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: Some(g::DepthStencilState {
                    format: g::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(!hud),
                    depth_compare: Some(if hud {
                        g::CompareFunction::Always
                    } else {
                        g::CompareFunction::Less
                    }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(g::FragmentState {
                    module: &shader,
                    entry_point: Some(if hud { "hud_fs" } else { "terrain_fs" }),
                    compilation_options: Default::default(),
                    targets: &[Some(g::ColorTargetState {
                        format: config.format,
                        blend: hud.then_some(g::BlendState::ALPHA_BLENDING),
                        write_mask: g::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let world = build(false);
        let hud = build(true);
        let vertices = Self::buffer(&device, 4, g::BufferUsages::VERTEX);
        Ok(Self {
            instance,
            surface,
            device,
            queue,
            config,
            world,
            hud,
            uniform,
            bind,
            depth,
            vertices,
            count: 0,
            revision: None,
            mesh: Vec::new(),
        })
    }
    fn buffer(device: &g::Device, size: u64, usage: g::BufferUsages) -> g::Buffer {
        device.create_buffer(&g::BufferDescriptor {
            label: None,
            size,
            usage: usage | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
    fn depth(device: &g::Device, config: &g::SurfaceConfiguration) -> g::TextureView {
        device
            .create_texture(&g::TextureDescriptor {
                label: Some("depth"),
                size: g::Extent3d {
                    width: config.width,
                    height: config.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: g::TextureFormat::Depth24Plus,
                usage: g::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default())
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        self.depth = Self::depth(&self.device, &self.config);
    }
    pub fn draw(
        &mut self,
        window: &Arc<Window>,
        game: &Game,
        selected: usize,
        pause: Option<PauseHud>,
        save_warning: crate::SaveWarning,
    ) -> Result<Option<(u32, u32)>, g::CreateSurfaceError> {
        let frame = match self.surface.get_current_texture() {
            g::CurrentSurfaceTexture::Success(f) | g::CurrentSurfaceTexture::Suboptimal(f) => f,
            g::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(None);
            }
            g::CurrentSurfaceTexture::Lost => {
                self.surface = self.instance.create_surface(window.clone())?;
                self.surface.configure(&self.device, &self.config);
                return Ok(None);
            }
            _ => return Ok(None),
        };
        if self.revision != Some(game.revision()) {
            self.mesh.clear();
            game.mesh(&mut self.mesh);
            let bytes = bytemuck::cast_slice(&self.mesh);
            if bytes.len() as u64 > self.vertices.size() {
                self.vertices = Self::buffer(
                    &self.device,
                    (bytes.len() as u64).next_power_of_two(),
                    g::BufferUsages::VERTEX,
                );
            }
            if !bytes.is_empty() {
                self.queue.write_buffer(&self.vertices, 0, bytes);
            }
            self.count = (self.mesh.len() / 6) as u32;
            self.revision = Some(game.revision());
        }
        let [x, y, z, a, b, c] = game.camera();
        let break_target = pause.is_none() && game.has_break_target();
        let u = [
            x,
            y,
            z,
            pause.map_or(0.0, |hud| {
                f32::from(hud.mouse_speed + 3 * hud.backup_status)
            }),
            a,
            b,
            c,
            f32::from(u8::from(break_target)),
            self.config.width as f32,
            self.config.height as f32,
            selected as f32,
            f32::from(
                u8::from(pause.is_some_and(|hud| hud.controller_ready)) + 2 * save_warning as u8,
            ),
        ];
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&u));
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color {
                            r: 0.52,
                            g: 0.72,
                            b: 0.73,
                            a: 1.0,
                        }),
                        store: g::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(g::Operations {
                        load: g::LoadOp::Clear(1.0),
                        store: g::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_pipeline(&self.world);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.count, 0..1);
            pass.set_pipeline(&self.hud);
            // The extra HUD quad is either Pause or the aiming ring, never both.
            pass.draw(
                0..6,
                0..if pause.is_some() || break_target {
                    13
                } else {
                    12
                },
            );
            if save_warning != crate::SaveWarning::None {
                pass.draw(0..6, 13..14);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        window.pre_present_notify();
        let actual = frame.texture.size();
        self.queue.present(frame);
        Ok(Some((actual.width, actual.height)))
    }
}
