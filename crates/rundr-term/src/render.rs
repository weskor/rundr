//! The compositor: draws every terminal's slot with one instanced quad pipeline.

use crate::atlas::GlyphAtlas;
use crate::draw::{Inst, Scene, Step};
use crate::terminal::{self, Terminal};
use rune::compose::{Compositor, Frame};
use rune::compose::DeviceKey;
use rune::render::{CLIP_WGSL, EffectSite};
use rune::wgpu;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

type Hook<'a> = dyn FnMut(&mut wgpu::RenderPass<'_>, &EffectSite<'_>) + 'a;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    target: [f32; 2],
    origin: [f32; 2],
    window_origin: [f32; 2],
    flags: u32,
    /// How much a shared-element flight scales the grid about its slot's top-left (1 at rest).
    scale: f32,
    clip: [f32; 4],
    fade: [u32; 4],
}

struct Image {
    bind: wgpu::BindGroup,
}

/// What one terminal keeps on the GPU.
struct Slot {
    globals: wgpu::Buffer,
    bind: wgpu::BindGroup,
    insts: wgpu::Buffer,
    capacity: usize,
    images: HashMap<(u32, u64, [u32; 4]), Image>,
}

struct Gpu {
    key: DeviceKey,
    device: wgpu::Device,
    queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
    globals_layout: wgpu::BindGroupLayout,
    image_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    atlas: GlyphAtlas,
    atlas_bind: wgpu::BindGroup,
    blank_image: wgpu::BindGroup,
    sampler: wgpu::Sampler,
}

impl Gpu {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, key: DeviceKey) -> Gpu {
        let source = format!("{CLIP_WGSL}\n{}", include_str!("term.wgsl"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("term"), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("term globals"), entries: &[uniform] });
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("term atlas"), entries: &[texture(0), texture(1)] });
        let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("term image"),
            entries: &[
                texture(0),
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("term"),
            bind_group_layouts: &[Some(&globals_layout), Some(&atlas_layout), Some(&image_layout)],
            immediate_size: 0,
        });
        let atlas = GlyphAtlas::new(device, queue);
        let atlas_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("term atlas"),
            layout: &atlas_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&atlas.mask.view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas.color.view) },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("term images"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let blank_view = image_texture(device, queue, 1, 1, &[0, 0, 0, 0]);
        let blank_image = image_bind(device, &image_layout, &sampler, &blank_view);
        Gpu {
            key,
            device: device.clone(),
            queue: queue.clone(),
            shader,
            globals_layout,
            image_layout,
            pipeline_layout,
            pipelines: HashMap::new(),
            atlas,
            atlas_bind,
            blank_image,
            sampler,
        }
    }

    fn upload_image(&self, w: u32, h: u32, rgba: &[u8]) -> wgpu::TextureView {
        image_texture(&self.device, &self.queue, w, h, rgba)
    }

    fn image_bind(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        image_bind(&self.device, &self.image_layout, &self.sampler, view)
    }

    fn pipeline(&mut self, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        let (device, shader, layout) = (&self.device, &self.shader, &self.pipeline_layout);
        self.pipelines.entry(format).or_insert_with(|| {
            let attrs = [
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Unorm8x4, offset: 32, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 36, shader_location: 3 },
            ];
            let over = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("term"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Inst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
                },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState { color: over, alpha: over }), write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    fn slot(&self) -> Slot {
        let globals = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("term globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("term globals"),
            layout: &self.globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let capacity = 4096;
        Slot { globals, bind, insts: self.instance_buffer(capacity), capacity, images: HashMap::new() }
    }

    fn instance_buffer(&self, capacity: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("term quads"),
            size: (capacity * std::mem::size_of::<Inst>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
}

fn image_texture(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, rgba: &[u8]) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("term image"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        rgba,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    texture.create_view(&Default::default())
}

fn image_bind(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, view: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("term image"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

/// Draws terminals into the effect slots [`terminal_view`](crate::terminal_view) leaves in
/// the view. Install with `App::compositor(TermCompositor::new())`.
#[derive(Default)]
pub struct TermCompositor {
    gpu: Option<Gpu>,
    /// By the slot's mark and which of the frame's draws of it this is: one terminal is drawn
    /// twice in a frame while two frames cross-fade under Reduce Motion, and each draw needs
    /// its own buffers (the queue lands the last write to a buffer for every draw using it).
    slots: HashMap<(u32, u32), Slot>,
    seen: HashSet<(u32, u32)>,
    /// How many times each mark has been drawn so far this frame.
    drawn: HashMap<u32, u32>,
    /// Something is still changing on its own: a blinking cursor, an atlas that was emptied.
    animating: bool,
    stats: Stats,
}

/// CPU time spent in terminals' slots, for `summary` (printed after a headless run).
#[derive(Default)]
struct Stats {
    draws: u32,
    /// Reading the frame and building quads.
    scene: Duration,
    /// All of a slot: scene, uploads and recording.
    total: Duration,
    /// Grid size changes of the terminals drawn: each is a resize their programs are told of.
    grid_changes: u32,
}

impl TermCompositor {
    /// Also lets Rune compile this crate's shader: it builds only its own without being told, and a terminal then draws nothing.
    pub fn new() -> TermCompositor {
        wgpu::register_wgsl_compiler();
        TermCompositor::default()
    }

    /// The compositor's frame, for an app with effect slots of its own: `other` is called
    /// at every slot that isn't a terminal's. [`Compositor::render`] is this with a hook that
    /// does nothing.
    pub fn render_chained<S: 'static>(&mut self, f: &mut Frame<'_, S>, other: &mut Hook<'_>) {
        let (device, queue) = (f.device, f.queue);
        f.ui.prepare(device, queue, &mut f.rt.text.atlas, &f.rt.instances, f.size);
        let clear = f.rt.clear_color();
        let (key, t) = (f.device_key(), f.rt.t);
        if self.gpu.as_ref().is_none_or(|g| g.key != key) {
            self.gpu = Some(Gpu::new(device, queue, key));
            self.slots.clear();
        }
        let gpu = self.gpu.as_mut().unwrap();
        gpu.atlas.begin_frame();
        self.seen.clear();
        self.drawn.clear();
        self.animating = std::mem::take(&mut gpu.atlas.emptied);
        let (slots, seen, drawn, animating, stats) = (&mut self.slots, &mut self.seen, &mut self.drawn, &mut self.animating, &mut self.stats);
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| match terminal::lookup(site.mark) {
            Some(term) => {
                let occurrence = drawn.entry(site.mark).or_insert(0);
                let slot_key = (site.mark, *occurrence);
                *occurrence += 1;
                seen.insert(slot_key);
                let started = Instant::now();
                let (wants_frame, scene) = draw(gpu, slots, slot_key, pass, site, &term, t);
                *animating |= wants_frame;
                stats.grid_changes += term.take_grid_changes();
                stats.draws += 1;
                stats.scene += scene;
                stats.total += started.elapsed();
            }
            None => other(pass, site),
        });
        self.slots.retain(|key, _| self.seen.contains(key));
    }
}

impl<S: 'static> Compositor<S> for TermCompositor {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        self.render_chained(f, &mut |_, _| {});
    }

    fn animating(&self) -> bool {
        self.animating
    }

    fn summary(&mut self, _device: &wgpu::Device) -> Option<String> {
        let s = &self.stats;
        let ms = |d: Duration| d.as_secs_f64() * 1000.0 / s.draws.max(1) as f64;
        (s.draws > 0).then(|| format!("terminals: {} slot draws, mean {:.3} ms of CPU each ({:.3} ms of it reading the screen and building quads), {} grid size changes", s.draws, ms(s.total), ms(s.scene), s.grid_changes))
    }
}

/// One terminal into its slot: whether it wants another frame (a blinking cursor), and how
/// long its scene took to build.
fn draw(gpu: &mut Gpu, slots: &mut HashMap<(u32, u32), Slot>, slot_key: (u32, u32), pass: &mut wgpu::RenderPass<'_>, site: &EffectSite<'_>, term: &Terminal, t: f64) -> (bool, Duration) {
    let [x, y, w, h] = site.instance.rect;
    // A shared-element flight can scale the slot (`site.scale` is the view's scale times the
    // flight's): the grid keeps the size it was laid out at, so the program isn't resized on the
    // way, and is drawn scaled instead, about the slot's top-left.
    let k = site.scale / term.view_scale();
    let k = if (k - 1.0).abs() < 1e-3 { 1.0 } else { k.max(1e-3) };
    let slot_px = ((w / k).round(), (h / k).round());
    // The first fit is to the slot as laid out; a scaled slot isn't that size.
    if k == 1.0 {
        term.fit_if_unsized(slot_px.0 as u32, slot_px.1 as u32);
    }
    let started = Instant::now();
    let (scene, wants_frame) = term.scene(&mut gpu.atlas, slot_px, t);
    let built = started.elapsed();
    let Scene { insts, steps, images, origin } = &scene;
    let slot = slots.entry(slot_key).or_insert_with(|| gpu.slot());
    // Images are uploaded when first drawn; the ones no longer placed go.
    let keep: HashSet<_> = images.iter().map(|i| (i.image, i.generation, i.source)).collect();
    slot.images.retain(|k, _| keep.contains(k));
    for i in images {
        let key = (i.image, i.generation, i.source);
        if !slot.images.contains_key(&key)
            && let Some((iw, ih, rgba)) = term.image_pixels(i.image, i.source)
        {
            let view = gpu.upload_image(iw, ih, &rgba);
            slot.images.insert(key, Image { bind: gpu.image_bind(&view) });
        }
    }
    if insts.len() > slot.capacity {
        slot.capacity = insts.len().next_power_of_two();
        slot.insts = gpu.instance_buffer(slot.capacity);
    }
    if !insts.is_empty() {
        gpu.queue.write_buffer(&slot.insts, 0, bytemuck::cast_slice(insts));
    }
    let globals = Globals {
        target: [site.size[0] as f32, site.size[1] as f32],
        origin: [(x - site.origin[0]).round() + origin[0] * k, (y - site.origin[1]).round() + origin[1] * k],
        window_origin: site.origin,
        flags: site.srgb_blend as u32,
        scale: k,
        clip: site.instance.clip,
        fade: site.instance.fade,
    };
    gpu.queue.write_buffer(&slot.globals, 0, bytemuck::bytes_of(&globals));
    let pipeline = gpu.pipeline(site.format).clone();
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &slot.bind, &[]);
    pass.set_bind_group(1, &gpu.atlas_bind, &[]);
    pass.set_vertex_buffer(0, slot.insts.slice(..));
    for step in steps {
        match step {
            Step::Quads(r) => {
                pass.set_bind_group(2, &gpu.blank_image, &[]);
                pass.draw(0..4, r.clone());
            }
            Step::Image(n) => {
                let i = &images[*n];
                if let Some(image) = slot.images.get(&(i.image, i.generation, i.source)) {
                    pass.set_bind_group(2, &image.bind, &[]);
                    pass.draw(0..4, i.inst..i.inst + 1);
                }
            }
        }
    }
    (wants_frame, built)
}
