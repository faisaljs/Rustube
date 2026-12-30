//! Replay only the covered region into a small color attachment. The final
//! callback samples it directly on the GPU, without a screenshot or CPU readback.
use super::*;
use eframe::egui_wgpu::{self as gpu, RenderState};
use std::collections::HashMap;
use wgpu as w;

pub(crate) fn configure(options: &mut eframe::NativeOptions) {
    options.renderer = eframe::Renderer::Glow;
    let instance = w::Instance::new(w::InstanceDescriptor {
        backends: w::Backends::VULKAN,
        ..w::InstanceDescriptor::new_without_display_handle()
    });
    let Ok(adapter) =
        pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions::default()))
    else {
        return;
    };
    if adapter.get_info().device_type == w::DeviceType::Cpu {
        return;
    }
    let limits = w::Limits::downlevel_defaults().using_resolution(adapter.limits());
    let Ok((device, queue)) = pollster::block_on(adapter.request_device(&w::DeviceDescriptor {
        required_limits: limits,
        ..Default::default()
    })) else {
        return;
    };
    options.wgpu_options.wgpu_setup = gpu::WgpuSetupExisting {
        instance,
        adapter,
        device,
        queue,
    }
    .into();
    options.renderer = eframe::Renderer::Wgpu;
}

struct Lens {
    pipeline: w::RenderPipeline,
    group: w::BindGroup,
}
impl gpu::CallbackTrait for Lens {
    fn paint(
        &self,
        _: epaint::PaintCallbackInfo,
        pass: &mut w::RenderPass<'static>,
        _: &gpu::CallbackResources,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

struct Source {
    size: [u32; 2],
    view: w::TextureView,
    group: w::BindGroup,
}
pub(super) struct Glass {
    painter: gpu::Renderer,
    pipeline: w::RenderPipeline,
    uniform: w::Buffer,
    sampler: w::Sampler,
    source: Option<Source>,
    textures: HashMap<TextureId, (w::Texture, TextureId)>,
}
const FORMAT: w::TextureFormat = w::TextureFormat::Rgba8Unorm;
impl Glass {
    pub fn new(state: &RenderState) -> Self {
        let d = &state.device;
        let module = d.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Rustube glass"),
            source: w::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });
        let pipeline = d.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Rustube dock"),
            layout: None,
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(w::ColorTargetState {
                    format: state.target_format,
                    blend: Some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: w::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            depth_stencil: None,
            multiview_mask: None,
            cache: None,
        });
        let sampler = d.create_sampler(&w::SamplerDescriptor {
            min_filter: w::FilterMode::Linear,
            mag_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = d.create_buffer(&w::BufferDescriptor {
            label: Some("Dock geometry"),
            size: 48,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        Self {
            painter: gpu::Renderer::new(d, FORMAT, Default::default()),
            pipeline,
            sampler,
            uniform,
            source: None,
            textures: HashMap::new(),
        }
    }
    fn resize(&mut self, d: &w::Device, size: [u32; 2]) {
        if self.source.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        let texture = d.create_texture(&w::TextureDescriptor {
            label: Some("Dock backdrop"),
            size: w::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: FORMAT,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let group = d.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Glass inputs"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: w::BindingResource::TextureView(&view),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::Sampler(&self.sampler),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: self.uniform.as_entire_binding(),
                },
            ],
        });
        self.source = Some(Source { size, view, group });
    }

    pub fn draw(
        &mut self,
        ui: &Ui,
        state: &RenderState,
        dock: Rect,
        position: f32,
        stretch: f32,
    ) -> bool {
        let area = dock.expand(16.);
        let layer = ui.layer_id();
        let shapes = ui.ctx().graphics(|g| {
            g.get(layer)
                .into_iter()
                .flat_map(|l| l.all_entries())
                .filter(|s| {
                    s.clip_rect.intersects(area)
                        && s.shape.visual_bounding_rect().intersects(area)
                        && !matches!(s.shape, Shape::Callback(_))
                })
                .cloned()
                .collect()
        });
        let mut meshes = ui.ctx().tessellate(shapes, ui.ctx().pixels_per_point());
        let renderer = state.renderer.read();
        let d = &state.device;
        self.textures.retain(|id, (tex, local)| {
            let live = renderer.texture(id).and_then(|t| t.texture.as_ref()) == Some(tex);
            if !live {
                self.painter.free_texture(local);
            }
            live
        });
        let offset = -area.min.to_vec2();
        for item in &mut meshes {
            item.clip_rect = item.clip_rect.intersect(area).translate(offset);
            let epaint::Primitive::Mesh(mesh) = &mut item.primitive else {
                return false;
            };
            let id = mesh.texture_id;
            let Some(texture) = renderer.texture(&id).and_then(|t| t.texture.as_ref()) else {
                // A texture created this pass is uploaded just after App::ui.
                ui.ctx().request_repaint();
                return false;
            };
            let registration = self.textures.entry(id).or_insert_with(|| {
                let view = texture.create_view(&Default::default());
                (
                    texture.clone(),
                    self.painter
                        .register_native_texture(d, &view, w::FilterMode::Linear),
                )
            });
            mesh.texture_id = registration.1;
            mesh.translate(offset);
        }
        drop(renderer);
        let size = [
            (area.width() * 0.5).ceil() as u32,
            (area.height() * 0.5).ceil() as u32,
        ];
        self.resize(d, size);
        let source = self.source.as_ref().unwrap();
        let mut encoder = d.create_command_encoder(&Default::default());
        let screen = gpu::ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: 0.5,
        };
        let queue = &state.queue;
        let _ = self
            .painter
            .update_buffers(d, queue, &mut encoder, &meshes, &screen);
        let pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("Reduced backdrop"),
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view: &source.view,
                depth_slice: None,
                resolve_target: None,
                ops: w::Operations {
                    load: w::LoadOp::Clear(w::Color::BLACK),
                    store: w::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.painter
            .render(&mut pass.forget_lifetime(), &meshes, &screen);
        let [r, g, b, _] = colors().surface.to_normalized_gamma_f32();
        let [x, y, z, _] = colors().accent.to_normalized_gamma_f32();
        let params = [
            dock.width(),
            dock.height(),
            position,
            stretch,
            r,
            g,
            b,
            f32::from(r > 0.5),
            x,
            y,
            z,
            f32::from(state.target_format.is_srgb()),
        ];
        let mut bytes = [0; 48];
        for (chunk, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(params) {
            chunk.copy_from_slice(&value.to_ne_bytes());
        }
        queue.write_buffer(&self.uniform, 0, &bytes);
        queue.submit([encoder.finish()]);
        ui.painter().add(gpu::Callback::new_paint_callback(
            dock,
            Lens {
                pipeline: self.pipeline.clone(),
                group: source.group.clone(),
            },
        ));
        true
    }
}

/// Fall back for sustained slow animation frames. Ignore idle gaps, resumes
/// and infrequent progress updates. No timer is needed to try again.
#[derive(Default)]
pub(super) struct Budget {
    slow: u8,
    retry: f64,
}
impl Budget {
    pub fn available(&mut self, ui: &Ui, focused: bool) -> bool {
        let (now, dt) = ui.input(|i| (i.time, i.unstable_dt));
        if now < self.retry {
            return false;
        }
        if focused && (0.032..0.095).contains(&dt) {
            self.slow += 1;
            if self.slow >= 10 {
                self.slow = 0;
                self.retry = now + 30.;
                return false;
            }
        } else {
            self.slow = 0;
        }
        true
    }
}
