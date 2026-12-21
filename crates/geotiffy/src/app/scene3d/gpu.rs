//! Draws the 3D view on the graphics card, into textures of its own: a sky, and tiles of heights with the pictures of
//! the layers of the 2D map over them, from the bottom up. It knows nothing of the window, so that the tests draw with it
//! too.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::wgpu;
use geotiffy_core::{CELLS, HeightGrid, Picture, Sight};

/// The format of what is drawn, which egui shows as it is.
pub const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Tiles drawn at most in one frame.
pub const MOST_DRAWN: usize = 400;

/// Pictures kept on the graphics card, of about 1 MB each, and heights, of about 18 kB. Those in view always are.
const MOST_PICTURES: usize = 600;
const MOST_HEIGHTS: usize = 2_000;

/// Stands for a missing height, which a shader cannot be trusted to tell by itself.
const MISSING: f32 = -3.0e38;

/// The bytes of the uniforms of a drawing of a tile, as the shader has them: 80, then the heights of its edges, four for
/// each corner of cells along them. The shader has room for 65 corners.
const DRAW_BYTES: u64 = 80 + 16 * (CELLS as u64 + 1);
const _: () = assert!(CELLS == 64);
const FRAME_BYTES: u64 = 128;

/// What is kept on the card: the heights of a tile, or the picture of a layer over a tile. Each has a key of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Held<K> {
    Heights(K),
    Picture(K),
}

/// A tile to draw, placed in metres around the place the camera looks at.
#[derive(Debug, Clone)]
pub struct Placed<K> {
    pub heights: K,
    /// The north-west corner and the south-east one. The corners of the tiles beside are worked out alike, so that edges
    /// between them are the same numbers.
    pub corner: [f64; 2],
    pub far: [f64; 2],
    /// Whether a skirt hangs from its north, east, south and west edges, beside a tile of another level. The edges meet
    /// there, and the skirt covers only what rounding leaves open.
    pub skirts: [bool; 4],
    /// The heights that its north, east, south and west edges take from coarser tiles beside, from the west or the north,
    /// at each corner of cells: those of the coarser tile there, so that the two meet without a crack. Empty, or not a
    /// number at a corner, where the edge keeps its own.
    pub edges: [Vec<f32>; 4],
    /// The pictures over it, from the bottom up.
    pub drapes: Vec<Drape<K>>,
}

/// A picture laid over a tile.
#[derive(Debug, Clone, Copy)]
pub struct Drape<K> {
    pub picture: K,
    /// From 0 to 1.
    pub opacity: f32,
    /// The part of the picture over the tile: the west and north of it, and its width and height, from 0 to 1.
    pub within: [f32; 4],
}

impl<K> Drape<K> {
    /// The whole picture, as it is.
    pub fn whole(picture: K) -> Self {
        Drape {
            picture,
            opacity: 1.0,
            within: [0.0, 0.0, 1.0, 1.0],
        }
    }
}

/// What a frame shows.
pub struct View<'a, K> {
    pub sight: &'a Sight,
    /// The height of the place the camera looks at, and how much heights are raised.
    pub base: f64,
    pub exaggeration: f64,
    /// Towards the light that lights the surface, or `None` to show the colours as they are.
    pub light: Option<[f64; 3]>,
    /// In pixels.
    pub size: (u32, u32),
    pub tiles: &'a [Placed<K>],
}

struct OnCard {
    group: wgpu::BindGroup,
    last_seen: u64,
}

struct Target {
    size: (u32, u32),
    colour: wgpu::Texture,
    colour_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
}

pub struct Renderer<K> {
    sky: wgpu::RenderPipeline,
    ground: wgpu::RenderPipeline,
    picture: wgpu::RenderPipeline,
    frame_buffer: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    heights_layout: wgpu::BindGroupLayout,
    picture_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    draws: Draws,
    indices: wgpu::Buffer,
    index_count: u32,
    held: HashMap<Held<K>, OnCard>,
    /// What is on the card, for whoever holds the heights and pictures until they are.
    on_card: Arc<Mutex<HashSet<Held<K>>>>,
    target: Option<Target>,
    frame: u64,
}

/// The uniforms of the drawings of a frame, one after the other.
struct Draws {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    stride: u64,
    /// How many there is room for.
    room: usize,
}

impl<K: Copy + Eq + Hash> Renderer<K> {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("3D view"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("scene.wgsl"))),
        });
        let uniform =
            |binding: u32, bytes: u64, has_dynamic_offset: bool| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset,
                    min_binding_size: NonZeroU64::new(bytes),
                },
                count: None,
            };
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: frame"),
            entries: &[
                uniform(0, FRAME_BYTES, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let texture = |binding: u32, filterable: bool, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let heights_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: heights of a tile"),
            entries: &[texture(0, false, wgpu::ShaderStages::VERTEX)],
        });
        let picture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: picture over a tile"),
            entries: &[texture(0, true, wgpu::ShaderStages::FRAGMENT)],
        });
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: drawing of a tile"),
            entries: &[uniform(0, DRAW_BYTES, true)],
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D view: frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("3D view"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3D view: frame"),
            layout: &frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let draws = Draws::new(device, &draw_layout, MOST_DRAWN * 4);
        let layout = |layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("3D view"),
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        };
        // Pictures are drawn where the ground was, over it and over each other, without writing the depth.
        let pipeline =
            |layout: &wgpu::PipelineLayout, vertex: &str, fragment: &str, depth: Depth| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("3D view"),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(vertex),
                        buffers: &[],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    // Nearer is larger: depth falls from 1 at the near plane towards 0 far off.
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(depth == Depth::Nearest),
                        depth_compare: Some(match depth {
                            Depth::Nearest => wgpu::CompareFunction::Greater,
                            Depth::Over => wgpu::CompareFunction::GreaterEqual,
                            Depth::Behind => wgpu::CompareFunction::Always,
                        }),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(fragment),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: COLOUR,
                            blend: (depth == Depth::Over)
                                .then_some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let sky = pipeline(
            &layout(&[Some(&frame_layout)]),
            "vs_whole",
            "fs_sky",
            Depth::Behind,
        );
        let ground_layout = layout(&[
            Some(&frame_layout),
            Some(&heights_layout),
            Some(&draw_layout),
        ]);
        let ground = pipeline(&ground_layout, "vs_ground", "fs_ground", Depth::Nearest);
        let picture_layout_of_pipeline = layout(&[
            Some(&frame_layout),
            Some(&heights_layout),
            Some(&draw_layout),
            Some(&picture_layout),
        ]);
        let picture = pipeline(
            &picture_layout_of_pipeline,
            "vs_ground",
            "fs_picture",
            Depth::Over,
        );
        let index_list = indices();
        let indices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D view: triangles of a tile"),
            size: (index_list.len() * 2) as u64,
            usage: wgpu::BufferUsages::INDEX,
            mapped_at_creation: true,
        });
        let bytes: Vec<u8> = index_list
            .iter()
            .flat_map(|index| index.to_le_bytes())
            .collect();
        (indices.slice(..).get_mapped_range_mut())
            .expect("mapped at creation")
            .copy_from_slice(&bytes);
        indices.unmap();
        Renderer {
            sky,
            ground,
            picture,
            frame_buffer,
            frame_group,
            heights_layout,
            picture_layout,
            draw_layout,
            draws,
            indices,
            index_count: index_list.len() as u32,
            held: HashMap::new(),
            on_card: Arc::default(),
            target: None,
            frame: 0,
        }
    }

    /// What is on the card. Shared, so that whoever holds the heights and pictures can let them go.
    pub fn on_card(&self) -> Arc<Mutex<HashSet<Held<K>>>> {
        self.on_card.clone()
    }

    pub fn has(&self, held: &Held<K>) -> bool {
        self.held.contains_key(held)
    }

    /// Puts the heights of a tile on the card, those of [`CELLS`] cells.
    pub fn upload_heights(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: K,
        heights: &HeightGrid,
    ) {
        let side = (CELLS + 3) as u32;
        assert_eq!(
            heights.heights.len(),
            (side * side) as usize,
            "heights of {CELLS} cells"
        );
        let levels: Vec<u8> = (heights.heights.iter())
            .map(|&height| if height.is_finite() { height } else { MISSING })
            .flat_map(f32::to_le_bytes)
            .collect();
        let format = wgpu::TextureFormat::R32Float;
        let view = texture(
            device,
            queue,
            "3D view: heights",
            format,
            (side, side),
            &levels,
        );
        let group = group(device, &self.heights_layout, &view);
        self.keep(Held::Heights(key), group);
    }

    /// Puts a picture to lie over tiles on the card.
    pub fn upload_picture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: K,
        picture: &Picture,
    ) {
        let size = (picture.width as u32, picture.height as u32);
        let view = texture(
            device,
            queue,
            "3D view: picture",
            COLOUR,
            size,
            &picture.rgba,
        );
        let group = group(device, &self.picture_layout, &view);
        self.keep(Held::Picture(key), group);
    }

    fn keep(&mut self, held: Held<K>, group: wgpu::BindGroup) {
        let last_seen = self.frame;
        self.held.insert(held, OnCard { group, last_seen });
        self.lock().insert(held);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashSet<Held<K>>> {
        self.on_card.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Draws a frame into the texture that [`Renderer::drawn`] gives. Tiles that are not on the card are left out.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &View<'_, K>,
    ) {
        self.frame += 1;
        let size = (view.size.0.max(1), view.size.1.max(1));
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            self.target = Some(target(device, size));
        }
        queue.write_buffer(&self.frame_buffer, 0, &frame_bytes(view.sight, view.light));
        // The ground of each tile whose heights are on the card, then the pictures over it that are.
        let mut drawn = Vec::new();
        let mut uniforms = Vec::new();
        let frame = self.frame;
        for placed in view.tiles.iter().take(MOST_DRAWN) {
            let Some(heights) = self.held.get_mut(&Held::Heights(placed.heights)) else {
                continue;
            };
            heights.last_seen = frame;
            let ground = Drape::whole(placed.heights);
            let mut drapes = vec![None];
            uniforms.push(draw_bytes(placed, &ground, view));
            for drape in &placed.drapes {
                if let Some(picture) = self.held.get_mut(&Held::Picture(drape.picture)) {
                    picture.last_seen = frame;
                    drapes.push(Some(drape.picture));
                    uniforms.push(draw_bytes(placed, drape, view));
                }
            }
            drawn.push((placed.heights, drapes));
        }
        if uniforms.len() > self.draws.room {
            let room = uniforms.len().next_power_of_two();
            self.draws = Draws::new(device, &self.draw_layout, room);
        }
        let stride = self.draws.stride as usize;
        let mut bytes = vec![0; uniforms.len() * stride];
        for (index, uniform) in uniforms.iter().enumerate() {
            bytes[index * stride..index * stride + uniform.len()].copy_from_slice(uniform);
        }
        queue.write_buffer(&self.draws.buffer, 0, &bytes);
        let target = self.target.as_ref().expect("made above");
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D view"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.colour_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
            let mut offset = 0;
            for (heights, drapes) in &drawn {
                pass.set_bind_group(1, &self.held[&Held::Heights(*heights)].group, &[]);
                for drape in drapes {
                    match drape {
                        None => pass.set_pipeline(&self.ground),
                        Some(picture) => {
                            pass.set_pipeline(&self.picture);
                            pass.set_bind_group(3, &self.held[&Held::Picture(*picture)].group, &[]);
                        }
                    }
                    pass.set_bind_group(2, &self.draws.group, &[offset]);
                    pass.draw_indexed(0..self.index_count, 0, 0..1);
                    offset += self.draws.stride as u32;
                }
            }
        }
        self.forget_oldest();
    }

    /// What the last frame drew: [`COLOUR`], of the size it was asked for.
    /// Runs the commands of `encoder`, which draw a frame, and reads the frame back. Waits for the graphics card.
    pub fn read(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
    ) -> Result<Picture, String> {
        let (texture, _) = self.drawn().ok_or("nothing is drawn")?;
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame read back"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        let submitted = queue.submit([encoder.finish()]);
        let mapped: Arc<Mutex<Option<Result<(), wgpu::BufferAsyncError>>>> = Arc::default();
        let into = mapped.clone();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                *into.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: Some(std::time::Duration::from_secs(20)),
            })
            .map_err(|error| error.to_string())?;
        // The wait has called back.
        let mapped = mapped.lock().unwrap_or_else(PoisonError::into_inner).take();
        mapped
            .ok_or("the graphics card did not answer")?
            .map_err(|error| error.to_string())?;
        let bytes = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|error| error.to_string())?;
        let rgba = (bytes.chunks_exact(row as usize))
            .flat_map(|line| &line[..(width * 4) as usize])
            .copied()
            .collect();
        Ok(Picture {
            width: width as usize,
            height: height as usize,
            rgba,
        })
    }

    pub fn drawn(&self) -> Option<(&wgpu::Texture, &wgpu::TextureView)> {
        (self.target.as_ref()).map(|target| (&target.colour, &target.colour_view))
    }

    /// What has been out of view longest goes, when there is more than the card should keep.
    fn forget_oldest(&mut self) {
        let is_heights = |held: &Held<K>| matches!(held, Held::Heights(_));
        let mut forgotten = Vec::new();
        for (heights, most) in [(true, MOST_HEIGHTS), (false, MOST_PICTURES)] {
            let mut seen: Vec<u64> = (self.held.iter())
                .filter(|(held, _)| is_heights(held) == heights)
                .map(|(_, kept)| kept.last_seen)
                .collect();
            if seen.len() <= most {
                continue;
            }
            let count = seen.len();
            let oldest_kept = *seen.select_nth_unstable(count - most).1;
            let frame = self.frame;
            forgotten.extend((self.held.iter()).filter_map(|(held, kept)| {
                let is_old = kept.last_seen < oldest_kept.min(frame);
                (is_heights(held) == heights && is_old).then_some(*held)
            }));
        }
        let mut on_card = self.lock();
        for held in &forgotten {
            on_card.remove(held);
        }
        drop(on_card);
        for held in forgotten {
            self.held.remove(&held);
        }
    }
}

impl Draws {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, room: usize) -> Self {
        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let stride = DRAW_BYTES.next_multiple_of(alignment);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D view: drawings"),
            size: stride * room as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3D view: drawings"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: NonZeroU64::new(DRAW_BYTES),
                }),
            }],
        });
        Draws {
            buffer,
            group,
            stride,
            room,
        }
    }
}

/// What the shader reads a texture by.
fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("3D view: what lies on a tile"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

/// How the depth of what is drawn is compared with what is there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Depth {
    /// The nearest is kept.
    Nearest,
    /// Over what was drawn at the same depth.
    Over,
    /// Behind everything.
    Behind,
}

fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
    bytes: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn target(device: &wgpu::Device, (width, height): (u32, u32)) -> Target {
    let texture = |label: &str, format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let colour = texture(
        "3D view: colours",
        COLOUR,
        wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        "3D view: depth",
        DEPTH,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    Target {
        size: (width, height),
        colour_view: colour.create_view(&wgpu::TextureViewDescriptor::default()),
        colour,
        depth_view: depth.create_view(&wgpu::TextureViewDescriptor::default()),
    }
}

/// Two triangles for each cell, and for each cell of the skirt around them.
fn indices() -> Vec<u16> {
    let side = (CELLS + 3) as u16;
    let mut indices = Vec::new();
    for row in 0..side - 1 {
        for column in 0..side - 1 {
            let top = row * side + column;
            let bottom = top + side;
            indices.extend([top, bottom, top + 1, top + 1, bottom, bottom + 1]);
        }
    }
    indices
}

fn floats(values: &[f32]) -> impl Iterator<Item = u8> + '_ {
    values.iter().flat_map(|value| value.to_le_bytes())
}

fn frame_bytes(sight: &Sight, light: Option<[f64; 3]>) -> Vec<u8> {
    let half = (geotiffy_core::FIELD_OF_VIEW / 2.0).tan();
    let axis = |axis: [f64; 3], w: f64| [axis[0], axis[1], axis[2], w].map(|value| value as f32);
    let towards = light.map_or([0.0, 0.0, 1.0], |light| {
        let length = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
        light.map(|value| value / length)
    });
    let mut bytes: Vec<u8> = floats(&sight.view_projection.to_f32()).collect();
    bytes.extend(floats(&axis(sight.forward, half)));
    bytes.extend(floats(&axis(sight.right, sight.aspect)));
    bytes.extend(floats(&axis(sight.up, 0.0)));
    bytes.extend(floats(&axis(
        towards,
        if light.is_some() { 1.0 } else { 0.0 },
    )));
    debug_assert_eq!(bytes.len() as u64, FRAME_BYTES);
    bytes
}

fn draw_bytes<K>(placed: &Placed<K>, drape: &Drape<K>, view: &View<'_, K>) -> Vec<u8> {
    // A tenth of a cell: a pixel or so wherever the tile is drawn, which covers the slivers that rounding leaves between
    // edges that meet, and is too short to be seen where it hangs at the edge of the ground.
    let size = (placed.far[0] - placed.corner[0]).max(placed.corner[1] - placed.far[1]);
    let skirt = size / CELLS as f64 * 0.1;
    let mut bytes: Vec<u8> = floats(&[
        placed.corner[0] as f32,
        placed.corner[1] as f32,
        placed.far[0] as f32,
        placed.far[1] as f32,
        view.base as f32,
        view.exaggeration as f32,
        skirt as f32,
    ])
    .collect();
    bytes.extend((CELLS as u32).to_le_bytes());
    bytes.extend(floats(&drape.within));
    bytes.extend(floats(&[drape.opacity, 0.0, 0.0, 0.0]));
    bytes.extend(floats(
        &placed.skirts.map(|hangs| if hangs { 1.0 } else { 0.0 }),
    ));
    for index in 0..=CELLS {
        bytes.extend(floats(&placed.edges.each_ref().map(|edge| {
            edge.get(index)
                .copied()
                .filter(|height| height.is_finite())
                .unwrap_or(MISSING)
        })));
    }
    debug_assert_eq!(bytes.len() as u64, DRAW_BYTES);
    bytes
}

/// Shows what a [`Renderer`] drew, in the render pass of the window.
pub struct Shower {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    group: Option<wgpu::BindGroup>,
}

impl Shower {
    /// For the pass of the window, of `format` with one sample to a pixel.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("3D view: shown"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("show.wgsl"))),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: shown"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("3D view: shown"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("3D view: shown"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_whole"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_show"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("3D view: shown"),
            ..Default::default()
        });
        Shower {
            pipeline,
            layout,
            sampler,
            group: None,
        }
    }

    /// Shows this from now on.
    pub fn show(&mut self, device: &wgpu::Device, drawn: &wgpu::TextureView) {
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3D view: shown"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(drawn),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
    }

    pub fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(group) = &self.group {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui_wgpu;
    use geotiffy_core::{Area, Camera, Ground};

    use super::super::card;
    use super::*;

    const GROUND: Ground = Ground {
        metres_per_unit: (1.0, 1.0),
        exaggeration: 1.0,
    };

    const SIZE: (u32, u32) = (300, 200);

    fn plain(colour: [u8; 4]) -> Picture {
        Picture {
            width: 8,
            height: 8,
            rgba: colour.repeat(64),
        }
    }

    /// Heights over an area, from a function of the place.
    fn heights(area: Area, height: impl Fn(f64, f64) -> f64) -> HeightGrid {
        let side = CELLS + 3;
        let step = (area.width() / CELLS as f64, area.height() / CELLS as f64);
        let heights = (0..side * side)
            .map(|index| {
                let (column, row) = ((index % side) as f64 - 1.0, (index / side) as f64 - 1.0);
                height(area.west + column * step.0, area.north - row * step.1) as f32
            })
            .collect();
        HeightGrid {
            area,
            cells: CELLS,
            heights,
        }
    }

    /// A tile with its own picture over it.
    fn placed(camera: &Camera, key: u32, area: Area) -> Placed<u32> {
        let corner = camera.local(&GROUND, (area.west, area.north), camera.height);
        let far = camera.local(&GROUND, (area.east, area.south), camera.height);
        Placed {
            heights: key,
            corner: [corner[0], corner[1]],
            far: [far[0], far[1]],
            skirts: [true; 4],
            edges: Default::default(),
            drapes: vec![Drape::whole(key)],
        }
    }

    /// Heights and a picture of the same key.
    fn upload(
        state: &egui_wgpu::RenderState,
        renderer: &mut Renderer<u32>,
        key: u32,
        picture: &Picture,
        heights: &HeightGrid,
    ) {
        let (device, queue) = (&state.device, &state.queue);
        renderer.upload_heights(device, queue, key, heights);
        renderer.upload_picture(device, queue, key, picture);
    }

    /// Draws the tiles and reads the picture back, row after row from the top. The colours are as the pictures have them.
    fn draw(
        state: &egui_wgpu::RenderState,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        size: (u32, u32),
    ) -> Vec<[u8; 4]> {
        draw_lit(state, renderer, camera, tiles, size, None)
    }

    fn draw_lit(
        state: &egui_wgpu::RenderState,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        size: (u32, u32),
        light: Option<[f64; 3]>,
    ) -> Vec<[u8; 4]> {
        let (device, queue) = (&state.device, &state.queue);
        let sight = camera.sight(f64::from(size.0) / f64::from(size.1));
        let view = View {
            sight: &sight,
            base: camera.height,
            exaggeration: GROUND.exaggeration,
            light,
            size,
            tiles,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        renderer.draw(device, queue, &mut encoder, &view);
        let picture = renderer.read(device, queue, encoder).unwrap();
        assert_eq!((picture.width as u32, picture.height as u32), size);
        picture.rgba.as_chunks::<4>().0.to_vec()
    }

    /// Keeps a picture where GEOTIFFY_TEST_PICTURES says, to be looked at.
    pub fn keep(name: &str, picture: &[[u8; 4]], (width, height): (u32, u32)) {
        let Some(folder) = std::env::var_os("GEOTIFFY_TEST_PICTURES") else {
            return;
        };
        let file = std::fs::File::create(std::path::Path::new(&folder).join(format!("{name}.png")))
            .unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(picture.as_flattened()).unwrap();
    }

    /// Where a place lies in the picture.
    fn pixel(camera: &Camera, place: [f64; 3], size: (u32, u32)) -> (usize, usize) {
        let sight = camera.sight(f64::from(size.0) / f64::from(size.1));
        let [x, y, _, w] = sight.view_projection.apply(place);
        let column = (x / w * 0.5 + 0.5) * f64::from(size.0);
        let row = (0.5 - y / w * 0.5) * f64::from(size.1);
        (column as usize, row as usize)
    }

    fn at(picture: &[[u8; 4]], (column, row): (usize, usize)) -> [u8; 4] {
        picture[row * SIZE.0 as usize + column]
    }

    const RED: [u8; 4] = [200, 30, 30, 255];
    const GREEN: [u8; 4] = [30, 200, 30, 255];
    const ORANGE: [u8; 4] = [240, 140, 20, 255];

    fn is_reddish(pixel: [u8; 4]) -> bool {
        pixel[0] > 2 * pixel[1] && pixel[0] > 2 * pixel[2]
    }

    fn is_sky(pixel: [u8; 4]) -> bool {
        // Blue above the horizon, grey below it: never more red than blue.
        pixel[2] >= pixel[0]
    }

    #[test]
    fn the_sky_is_above_the_ground_and_a_near_ridge_hides_a_far_tile() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.35,
            distance: 500.0,
        };
        let near = Area {
            west: -500.0,
            south: -500.0,
            east: 500.0,
            north: 500.0,
        };
        let far = Area {
            south: 500.0,
            north: 1_500.0,
            ..near
        };
        // A ridge 150 high along the north of the near tile.
        let ridge = heights(near, |_, y| if y >= 300.0 { 150.0 } else { 0.0 });
        let level = heights(far, |_, _| 50.0);
        upload(&state, &mut renderer, 1, &plain(RED), &ridge);
        upload(&state, &mut renderer, 2, &plain(GREEN), &level);
        assert!(renderer.has(&Held::Heights(1)) && renderer.has(&Held::Picture(2)));
        assert_eq!(renderer.on_card().lock().unwrap().len(), 4);
        let tiles = [placed(&camera, 1, near), placed(&camera, 2, far)];
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("ridge", &picture, SIZE);
        assert!(is_sky(at(&picture, (5, 2))), "{:?}", at(&picture, (5, 2)));
        assert!(is_reddish(at(
            &picture,
            pixel(&camera, [0.0, -200.0, 0.0], SIZE)
        )));
        // Behind the ridge: the ridge, and not the far tile.
        let hidden = pixel(&camera, [0.0, 1_000.0, 50.0], SIZE);
        assert!(
            is_reddish(at(&picture, hidden)),
            "{:?}",
            at(&picture, hidden)
        );
        // Without the ridge, the far tile shows there.
        upload(
            &state,
            &mut renderer,
            1,
            &plain(RED),
            &heights(near, |_, _| 0.0),
        );
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("no-ridge", &picture, SIZE);
        let seen = at(&picture, hidden);
        assert!(seen[1] > 2 * seen[0], "{seen:?}");
    }

    #[test]
    fn no_pinholes_of_sky_show_between_tiles_of_one_level_without_skirts() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        // Numbers that f32 cannot hold, far from the corners of the tiles, seen at a slant.
        let camera = Camera {
            target: (1_234.567_89, -987.654_321),
            height: 0.0,
            heading: 0.7,
            tilt: 1.3,
            distance: 2_500.0,
        };
        let side = 333.333_337;
        let wave = |x: f64, y: f64| 40.0 * (x / 700.0).sin() * (y / 900.0).cos();
        let mut tiles = Vec::new();
        for (index, (column, row)) in (-10..10)
            .flat_map(|x| (-10..10).map(move |y| (x, y)))
            .enumerate()
        {
            let area = Area {
                west: -3.3 + f64::from(column) * side,
                east: -3.3 + f64::from(column + 1) * side,
                north: 7.7 - f64::from(row) * side,
                south: 7.7 - f64::from(row + 1) * side,
            };
            let key = index as u32;
            upload(
                &state,
                &mut renderer,
                key,
                &plain(ORANGE),
                &heights(area, wave),
            );
            tiles.push(Placed {
                skirts: [false; 4],
                ..placed(&camera, key, area)
            });
        }
        let size = (900, 600);
        let picture = draw(&state, &mut renderer, &camera, &tiles, size);
        keep("pinholes", &picture, size);
        // The lower half is all ground, near the camera.
        let half = picture.len() / 2;
        let sky = picture[half..]
            .iter()
            .filter(|pixel| is_sky(**pixel))
            .count();
        assert_eq!(sky, 0);
    }

    /// The heights along the west edge of `area` that a coarser tile beside it has.
    fn west_of(area: Area, coarser: &HeightGrid) -> Vec<f32> {
        (0..=CELLS)
            .map(|index| {
                let y = area.north - index as f64 / CELLS as f64 * area.height();
                coarser.height_at((area.west, y)).unwrap() as f32
            })
            .collect()
    }

    #[test]
    fn no_sky_shows_where_a_coarser_tile_meets_finer_ones_with_other_heights_along_the_edge() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        // Coarser tiles of 2 000 m west of x 0, and finer ones of 1 000 m east of it, far enough around for the ground to
        // fill the lower half of the picture. The coarser have other heights along the edge, up to 8 m above and below, as
        // overviews do, and the finer ones take those of the coarser there, as the scene gives them.
        let hills = |x: f64, y: f64, other: f64| {
            40.0 * (x / 110.0).cos() * (y / 90.0).cos() + 0.05 * y + other * 8.0 * (y / 60.0).sin()
        };
        let mut tiles = Vec::new();
        let mut add = |west: f64, north: f64, side: f64, skirts: [bool; 4]| {
            let other = if side > 1_000.0 { 1.0 } else { 0.0 };
            let area = Area {
                west,
                east: west + side,
                north,
                south: north - side,
            };
            let grid = heights(area, |x, y| hills(x, y, other));
            tiles.push((tiles.len() as u32, area, skirts, grid));
        };
        for row in -3..3 {
            let north = f64::from(row + 1) * 2_000.0;
            for column in -3..0 {
                let west = f64::from(column) * 2_000.0;
                add(west, north, 2_000.0, [false, column == -1, false, false]);
            }
            for half in [0.0, 1_000.0] {
                for column in 0..6 {
                    let west = f64::from(column) * 1_000.0;
                    add(
                        west,
                        north - half,
                        1_000.0,
                        [false, false, false, column == 0],
                    );
                }
            }
        }
        for (key, _, _, grid) in &tiles {
            upload(&state, &mut renderer, *key, &plain(ORANGE), grid);
        }
        let coarser = |area: &Area| {
            let beside = tiles.iter().find(|(_, other, _, _)| {
                other.east == area.west && other.north >= area.north && other.south <= area.south
            });
            beside.map(|(_, _, _, grid)| west_of(*area, grid))
        };
        let edges: Vec<Vec<f32>> = (tiles.iter())
            .map(|(_, area, _, _)| coarser(area).unwrap_or_default())
            .collect();
        let size = (900, 600);
        let sky_in_sight = |renderer: &mut Renderer<u32>, is_stitched: bool| {
            let mut found = Vec::new();
            for heading in [0.0, 0.4, 1.2, 3.0, 4.7, 5.5] {
                for tilt in [1.0, 1.3] {
                    let camera = Camera {
                        target: (-50.0, -300.0),
                        height: 0.0,
                        heading,
                        tilt,
                        distance: 2_500.0,
                    };
                    let placed = (tiles.iter().zip(&edges))
                        .map(|(&(key, area, skirts, _), west)| Placed {
                            skirts,
                            edges: [Vec::new(), Vec::new(), Vec::new(), west.clone()]
                                .map(|edge| if is_stitched { edge } else { Vec::new() }),
                            ..placed(&camera, key, area)
                        })
                        .collect::<Vec<_>>();
                    let picture = draw(&state, renderer, &camera, &placed, size);
                    keep(&format!("levels-{heading}-{tilt}"), &picture, size);
                    let half = picture.len() / 2;
                    let sky = picture[half..].iter().filter(|pixel| is_sky(**pixel));
                    found.push((heading, tilt, sky.count()));
                }
            }
            found.retain(|(_, _, sky)| *sky > 0);
            found
        };
        assert_eq!(sky_in_sight(&mut renderer, true), []);
        // With only their skirts, which are short, the cracks are open.
        assert_ne!(sky_in_sight(&mut renderer, false), []);
    }

    #[test]
    fn a_finer_tile_takes_the_heights_of_a_coarser_one_along_their_edge() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        // Looking east across the line between them.
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: std::f64::consts::FRAC_PI_2,
            tilt: 1.2,
            distance: 600.0,
        };
        let finer = Area {
            west: -1_000.0,
            south: -1_000.0,
            east: 0.0,
            north: 1_000.0,
        };
        let coarser = Area {
            west: 0.0,
            east: 2_000.0,
            ..finer
        };
        let low = heights(finer, |_, _| 0.0);
        let high = heights(coarser, |_, _| 30.0);
        upload(&state, &mut renderer, 1, &plain(ORANGE), &low);
        upload(&state, &mut renderer, 2, &plain(ORANGE), &high);
        let east = (0..=CELLS)
            .map(|index| {
                let y = finer.north - index as f64 / CELLS as f64 * finer.height();
                high.height_at((0.0, y)).unwrap() as f32
            })
            .collect();
        let tiles = [
            Placed {
                edges: [Vec::new(), east, Vec::new(), Vec::new()],
                ..placed(&camera, 1, finer)
            },
            placed(&camera, 2, coarser),
        ];
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("step", &picture, SIZE);
        let crack = |picture: &[[u8; 4]]| {
            let mut sky = Vec::new();
            for y in [-150.0, -50.0, 0.0, 50.0, 150.0] {
                let (low, high) = (
                    pixel(&camera, [0.0, y, 0.0], SIZE),
                    pixel(&camera, [0.0, y, 30.0], SIZE),
                );
                let rows = high.1..=low.1;
                sky.extend(
                    rows.filter(|row| is_sky(at(picture, (low.0, *row))))
                        .map(|row| (y, row)),
                );
            }
            sky
        };
        assert_eq!(crack(&picture), []);
        // With its own heights the step is open: the skirts are too short to cover it.
        let own = tiles.map(|tile| Placed {
            edges: Default::default(),
            ..tile
        });
        assert!(!crack(&draw(&state, &mut renderer, &camera, &own, SIZE)).is_empty());
    }

    #[test]
    fn a_surface_far_from_the_origin_of_its_map_is_drawn_as_one_near_it() {
        let state = card();
        let device = &state.device;
        // A UTM place in the north of France, in metres with millimetres.
        let mut pictures = Vec::new();
        for (east, north) in [(0.0, 0.0), (500_123.456, 4_982_234.567)] {
            let mut renderer = Renderer::new(device);
            let camera = Camera {
                target: (east, north),
                height: 0.0,
                heading: 0.4,
                tilt: 1.3,
                distance: 300.0,
            };
            let area = Area {
                west: east - 500.0,
                south: north - 500.0,
                east: east + 500.0,
                north: north + 500.0,
            };
            // Ripples a metre high, two metres apart.
            let ripples = heights(area, |x, y| {
                ((x - east) * 3.0).sin() + ((y - north) * 3.0).cos()
            });
            upload(&state, &mut renderer, 1, &plain(ORANGE), &ripples);
            pictures.push(draw(
                &state,
                &mut renderer,
                &camera,
                &[placed(&camera, 1, area)],
                SIZE,
            ));
        }
        let differ = (pictures[0].iter().zip(&pictures[1])).filter(|(one, other)| one != other);
        assert_eq!(differ.count(), 0);
    }

    #[test]
    fn a_frame_is_drawn_at_the_size_asked_for_and_leaves_out_tiles_not_on_the_card() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 0.0,
            distance: 1_000.0,
        };
        let area = Area {
            west: -100.0,
            south: -100.0,
            east: 100.0,
            north: 100.0,
        };
        let tiles = [placed(&camera, 7, area)];
        // Only sky, from straight above: the grey below the horizon.
        let picture = draw(&state, &mut renderer, &camera, &tiles, (40, 30));
        assert!(picture.iter().all(|&pixel| is_sky(pixel)));
        let picture = draw(&state, &mut renderer, &camera, &tiles, (64, 48));
        assert_eq!(picture.len(), 64 * 48);
    }

    /// Looking east, across the line between two tiles at x 0, each of 1 000 m.
    fn across() -> (Camera, Area, Area) {
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: std::f64::consts::FRAC_PI_2,
            tilt: 1.0,
            distance: 600.0,
        };
        let west = Area {
            west: -1_000.0,
            south: -1_000.0,
            east: 0.0,
            north: 1_000.0,
        };
        let east = Area {
            west: 0.0,
            east: 1_000.0,
            ..west
        };
        (camera, west, east)
    }

    #[test]
    fn no_skirt_hangs_alone_where_the_ground_beside_an_edge_between_tiles_is_missing() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        let (camera, west, east) = across();
        // The edge between them has heights, but the cells on both sides of it have none: a hole across the line.
        let cell = west.width() / CELLS as f64;
        let holed = |area: Area| {
            heights(area, move |x, y| {
                let is_hole = y.abs() < 300.0 && x.abs() > 1.0 && x.abs() < 1.5 * cell;
                if is_hole { f64::NAN } else { 0.0 }
            })
        };
        upload(&state, &mut renderer, 1, &plain(ORANGE), &holed(west));
        upload(&state, &mut renderer, 2, &plain(ORANGE), &holed(east));
        let tiles = [placed(&camera, 1, west), placed(&camera, 2, east)];
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("hole-at-a-seam", &picture, SIZE);
        // Down into the hole, onto the line between the tiles, where the skirts of both would hang.
        for y in [-100.0, 0.0, 100.0] {
            let below = pixel(&camera, [0.0, y, -cell / 3.0], SIZE);
            let seen = at(&picture, below);
            assert!(is_sky(seen), "a skirt at {y}: {seen:?}");
        }
        // Beside the hole the ground is there.
        let ground = at(&picture, pixel(&camera, [200.0, 500.0, 0.0], SIZE));
        assert!(!is_sky(ground), "{ground:?}");
    }

    #[test]
    fn pictures_lie_over_the_ground_from_the_bottom_up_with_their_opacity_and_a_part_stands_in() {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        let (device, queue) = (&state.device, &state.queue);
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 0.0,
            distance: 1_500.0,
        };
        let area = Area {
            west: -500.0,
            south: -500.0,
            east: 500.0,
            north: 500.0,
        };
        renderer.upload_heights(device, queue, 1, &heights(area, |_, _| 0.0));
        renderer.upload_picture(device, queue, 10, &plain(RED));
        // Blue in its western half, nothing in its eastern half.
        let half = Picture {
            width: 8,
            height: 8,
            rgba: [[0, 0, 255, 255].repeat(4), [0, 0, 0, 0].repeat(4)]
                .concat()
                .repeat(8),
        };
        renderer.upload_picture(device, queue, 11, &half);
        let corner = camera.local(&GROUND, (area.west, area.north), 0.0);
        let far = camera.local(&GROUND, (area.east, area.south), 0.0);
        let tile = |drapes: Vec<Drape<u32>>| Placed {
            heights: 1,
            corner: [corner[0], corner[1]],
            far: [far[0], far[1]],
            skirts: [true; 4],
            edges: Default::default(),
            drapes,
        };
        let west = pixel(&camera, [-250.0, 0.0, 0.0], SIZE);
        let east = pixel(&camera, [250.0, 0.0, 0.0], SIZE);
        let over = Drape {
            opacity: 0.5,
            ..Drape::whole(11)
        };
        let tiles = [tile(vec![Drape::whole(10), over])];
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("drapes", &picture, SIZE);
        // Half blue over red in the west, red alone where the blue picture has nothing.
        let mixed = at(&picture, west);
        assert!(
            mixed[0].abs_diff(100) <= 3
                && mixed[1].abs_diff(15) <= 3
                && mixed[2].abs_diff(142) <= 3,
            "{mixed:?}"
        );
        assert_eq!(at(&picture, east), RED);
        // Without pictures over it, the ground shows in its own colour; one not on the card is left out.
        let tiles = [tile(vec![Drape::whole(12)])];
        let bare = at(&draw(&state, &mut renderer, &camera, &tiles, SIZE), west);
        assert!(
            bare[0] > 150 && bare[0].abs_diff(bare[1]) < 10 && !is_sky(bare),
            "{bare:?}"
        );
        // The western half of the blue picture stretched over the whole tile: blue in the east too.
        let part = Drape {
            within: [0.0, 0.0, 0.5, 1.0],
            ..Drape::whole(11)
        };
        let tiles = [tile(vec![Drape::whole(10), part])];
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        assert_eq!(at(&picture, east), [0, 0, 255, 255]);
    }

    #[test]
    fn the_light_brightens_slopes_that_face_it_darkens_the_others_and_leaves_level_ground_as_it_is()
    {
        let state = card();
        let mut renderer = Renderer::new(&state.device);
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 0.0,
            distance: 2_000.0,
        };
        let area = Area {
            west: -500.0,
            south: -500.0,
            east: 500.0,
            north: 500.0,
        };
        // Rising to the west in the west, level in the middle, rising to the east in the east.
        let ground = heights(area, |x, _| match x {
            x if x < -150.0 => -(x + 150.0),
            x if x > 150.0 => x - 150.0,
            _ => 0.0,
        });
        let brown = [160, 128, 96, 255];
        upload(&state, &mut renderer, 1, &plain(brown), &ground);
        let tiles = [placed(&camera, 1, area)];
        // From the west, high up.
        let light = Some([-1.0, 0.0, 1.0]);
        let picture = draw_lit(&state, &mut renderer, &camera, &tiles, SIZE, light);
        keep("lit", &picture, SIZE);
        let seen = |x: f64| {
            let height = ground.height_at((x, 0.0)).unwrap();
            at(&picture, pixel(&camera, [x, 0.0, height], SIZE))[0]
        };
        // The western slope faces east, away from the light; the eastern one faces it.
        let (away, level, facing) = (seen(-350.0), seen(0.0), seen(350.0));
        assert!(level.abs_diff(160) <= 2, "{level}");
        assert!(away < 100 && facing > 150, "{away} {level} {facing}");
        let unlit = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        assert!(
            unlit
                .iter()
                .filter(|pixel| !is_sky(**pixel))
                .all(|pixel| *pixel == brown)
        );
    }
}
