//! Draws the 3D view on the graphics card, into textures of its own: a sky, and tiles of heights with the pictures of
//! the 2D map over them. It knows nothing of the window, so that the tests draw with it too.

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

/// Tiles kept on the graphics card, of about 1 MB each. Those in view always are.
const MOST_KEPT: usize = 600;

/// Stands for a missing height, which a shader cannot be trusted to tell by itself.
const MISSING: f32 = -3.0e38;

/// The bytes of the uniforms of a tile, as the shader has them.
const TILE_BYTES: u64 = 32;
const FRAME_BYTES: u64 = 128;

/// A tile to draw, placed in metres around the place the camera looks at.
#[derive(Debug, Clone, Copy)]
pub struct Placed<K> {
    pub key: K,
    /// The north-west corner, and the width and height.
    pub corner: [f64; 2],
    pub size: [f64; 2],
}

/// What a frame shows.
pub struct View<'a, K> {
    pub sight: &'a Sight,
    /// The height of the place the camera looks at, and how much heights are raised.
    pub base: f64,
    pub exaggeration: f64,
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
    frame_buffer: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    textures_layout: wgpu::BindGroupLayout,
    tile_buffer: wgpu::Buffer,
    tile_group: wgpu::BindGroup,
    tile_stride: u64,
    indices: wgpu::Buffer,
    index_count: u32,
    tiles: HashMap<K, OnCard>,
    /// Which tiles are on the card, for whoever holds their pictures until they are.
    on_card: Arc<Mutex<HashSet<K>>>,
    target: Option<Target>,
    frame: u64,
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
        let textures_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: textures of a tile"),
            entries: &[
                texture(0, false, wgpu::ShaderStages::VERTEX),
                texture(1, true, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let tile_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: tile"),
            entries: &[uniform(0, TILE_BYTES, true)],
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
        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let tile_stride = TILE_BYTES.next_multiple_of(alignment);
        let tile_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D view: tiles"),
            size: tile_stride * MOST_DRAWN as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tile_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3D view: tiles"),
            layout: &tile_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &tile_buffer,
                    offset: 0,
                    size: NonZeroU64::new(TILE_BYTES),
                }),
            }],
        });
        let layout = |layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("3D view"),
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        };
        let pipeline =
            |layout: &wgpu::PipelineLayout, vertex: &str, fragment: &str, writes_depth: bool| {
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
                        depth_write_enabled: Some(writes_depth),
                        depth_compare: Some(match writes_depth {
                            true => wgpu::CompareFunction::Greater,
                            false => wgpu::CompareFunction::Always,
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
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let sky = pipeline(&layout(&[Some(&frame_layout)]), "vs_whole", "fs_sky", false);
        let ground_layout = layout(&[
            Some(&frame_layout),
            Some(&textures_layout),
            Some(&tile_layout),
        ]);
        let ground = pipeline(&ground_layout, "vs_ground", "fs_ground", true);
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
            frame_buffer,
            frame_group,
            textures_layout,
            tile_buffer,
            tile_group,
            tile_stride,
            indices,
            index_count: index_list.len() as u32,
            tiles: HashMap::new(),
            on_card: Arc::default(),
            target: None,
            frame: 0,
        }
    }

    /// Which tiles are on the card. Shared, so that whoever holds their pictures can let them go.
    pub fn on_card(&self) -> Arc<Mutex<HashSet<K>>> {
        self.on_card.clone()
    }

    pub fn has(&self, key: &K) -> bool {
        self.tiles.contains_key(key)
    }

    /// Puts a tile on the card. Its heights are those of [`CELLS`] cells.
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: K,
        picture: &Picture,
        heights: &HeightGrid,
    ) {
        let side = (CELLS + 3) as u32;
        assert_eq!(
            heights.heights.len(),
            (side * side) as usize,
            "heights of {CELLS} cells"
        );
        let texture =
            |label: &str, format, (width, height): (u32, u32), bytes: &[u8], per_pixel: u32| {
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
                        bytes_per_row: Some(per_pixel * width),
                        rows_per_image: Some(height),
                    },
                    size,
                );
                texture.create_view(&wgpu::TextureViewDescriptor::default())
            };
        let levels: Vec<u8> = (heights.heights.iter())
            .map(|&height| if height.is_finite() { height } else { MISSING })
            .flat_map(f32::to_le_bytes)
            .collect();
        let heights = texture(
            "3D view: heights",
            wgpu::TextureFormat::R32Float,
            (side, side),
            &levels,
            4,
        );
        let size = (picture.width as u32, picture.height as u32);
        let picture = texture("3D view: picture", COLOUR, size, &picture.rgba, 4);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3D view: textures of a tile"),
            layout: &self.textures_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&heights),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&picture),
                },
            ],
        });
        let last_seen = self.frame;
        self.tiles.insert(key, OnCard { group, last_seen });
        self.lock().insert(key);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashSet<K>> {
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
        queue.write_buffer(&self.frame_buffer, 0, &frame_bytes(view.sight));
        let mut drawn = Vec::new();
        let mut uniforms = vec![0; (self.tile_stride * MOST_DRAWN as u64) as usize];
        for placed in view.tiles.iter().take(MOST_DRAWN) {
            let Some(on_card) = self.tiles.get_mut(&placed.key) else {
                continue;
            };
            on_card.last_seen = self.frame;
            let at = drawn.len() * self.tile_stride as usize;
            let bytes = tile_bytes(placed, view);
            uniforms[at..at + bytes.len()].copy_from_slice(&bytes);
            drawn.push((placed.key, at as u32));
        }
        queue.write_buffer(&self.tile_buffer, 0, &uniforms);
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
            pass.set_pipeline(&self.ground);
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
            for (key, offset) in &drawn {
                pass.set_bind_group(1, &self.tiles[key].group, &[]);
                pass.set_bind_group(2, &self.tile_group, &[*offset]);
                pass.draw_indexed(0..self.index_count, 0, 0..1);
            }
        }
        self.forget_oldest();
    }

    /// What the last frame drew: [`COLOUR`], of the size it was asked for.
    pub fn drawn(&self) -> Option<(&wgpu::Texture, &wgpu::TextureView)> {
        (self.target.as_ref()).map(|target| (&target.colour, &target.colour_view))
    }

    fn forget_oldest(&mut self) {
        if self.tiles.len() <= MOST_KEPT {
            return;
        }
        let mut seen: Vec<u64> = self.tiles.values().map(|tile| tile.last_seen).collect();
        let oldest_kept = *seen.select_nth_unstable(self.tiles.len() - MOST_KEPT).1;
        let frame = self.frame;
        let forgotten: Vec<K> = (self.tiles.iter())
            .filter(|(_, tile)| tile.last_seen < oldest_kept.min(frame))
            .map(|(key, _)| *key)
            .collect();
        let mut on_card = self.lock();
        for key in &forgotten {
            on_card.remove(key);
        }
        drop(on_card);
        for key in forgotten {
            self.tiles.remove(&key);
        }
    }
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

fn frame_bytes(sight: &Sight) -> Vec<u8> {
    let half = (geotiffy_core::FIELD_OF_VIEW / 2.0).tan();
    let axis = |axis: [f64; 3], w: f64| [axis[0], axis[1], axis[2], w].map(|value| value as f32);
    // From the north-west, high above.
    let light: [f64; 3] = [-0.5, 0.5, 0.707];
    let length = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let mut bytes: Vec<u8> = floats(&sight.view_projection.to_f32()).collect();
    bytes.extend(floats(&axis(sight.forward, half)));
    bytes.extend(floats(&axis(sight.right, sight.aspect)));
    bytes.extend(floats(&axis(sight.up, 0.0)));
    bytes.extend(floats(&axis(light.map(|value| value / length), 0.0)));
    debug_assert_eq!(bytes.len() as u64, FRAME_BYTES);
    bytes
}

fn tile_bytes<K>(placed: &Placed<K>, view: &View<'_, K>) -> Vec<u8> {
    // Deep enough to hide what a coarser neighbour leaves open on a steep slope.
    let skirt = placed.size[0].max(placed.size[1]) * 0.05 * view.exaggeration.max(1.0) + 1.0;
    let mut bytes: Vec<u8> = floats(&[
        placed.corner[0] as f32,
        placed.corner[1] as f32,
        placed.size[0] as f32,
        placed.size[1] as f32,
        view.base as f32,
        view.exaggeration as f32,
        skirt as f32,
    ])
    .collect();
    bytes.extend((CELLS as u32).to_le_bytes());
    debug_assert_eq!(bytes.len() as u64, TILE_BYTES);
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

    fn placed(camera: &Camera, key: u32, area: Area) -> Placed<u32> {
        let corner = camera.local(&GROUND, (area.west, area.north), camera.height);
        Placed {
            key,
            corner: [corner[0], corner[1]],
            size: [area.width(), area.height()],
        }
    }

    /// Draws the tiles and reads the picture back, row after row from the top.
    fn draw(
        state: &egui_wgpu::RenderState,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        size: (u32, u32),
    ) -> Vec<[u8; 4]> {
        let (device, queue) = (&state.device, &state.queue);
        let sight = camera.sight(f64::from(size.0) / f64::from(size.1));
        let view = View {
            sight: &sight,
            base: camera.height,
            exaggeration: GROUND.exaggeration,
            size,
            tiles,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        renderer.draw(device, queue, &mut encoder, &view);
        let (texture, _) = renderer.drawn().unwrap();
        assert_eq!((texture.width(), texture.height()), size);
        let row = (size.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * size.1),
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
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| drop(sender.send(result)));
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        receiver.recv().unwrap().unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        (bytes.chunks_exact(row as usize))
            .flat_map(|line| {
                line[..(size.0 * 4) as usize]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
            })
            .collect()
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
        let (device, queue) = (&state.device, &state.queue);
        renderer.upload(device, queue, 1, &plain(RED), &ridge);
        renderer.upload(device, queue, 2, &plain(GREEN), &level);
        assert!(renderer.has(&1) && renderer.has(&2));
        assert_eq!(renderer.on_card().lock().unwrap().len(), 2);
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
        renderer.upload(device, queue, 1, &plain(RED), &heights(near, |_, _| 0.0));
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("no-ridge", &picture, SIZE);
        let seen = at(&picture, hidden);
        assert!(seen[1] > 2 * seen[0], "{seen:?}");
    }

    #[test]
    fn no_sky_shows_between_two_tiles_whose_heights_differ_at_their_edges() {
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
        let (device, queue) = (&state.device, &state.queue);
        renderer.upload(device, queue, 1, &plain(ORANGE), &heights(west, |_, _| 0.0));
        renderer.upload(
            device,
            queue,
            2,
            &plain(ORANGE),
            &heights(east, |_, _| 30.0),
        );
        let tiles = [placed(&camera, 1, west), placed(&camera, 2, east)];
        let picture = draw(&state, &mut renderer, &camera, &tiles, SIZE);
        keep("step", &picture, SIZE);
        for y in [-150.0, -50.0, 0.0, 50.0, 150.0] {
            let (low, high) = (
                pixel(&camera, [0.0, y, 0.0], SIZE),
                pixel(&camera, [0.0, y, 30.0], SIZE),
            );
            for row in high.1..=low.1 {
                let seen = at(&picture, (low.0, row));
                assert!(!is_sky(seen), "sky at {y}, row {row}: {seen:?}");
            }
        }
    }

    #[test]
    fn a_surface_far_from_the_origin_of_its_map_is_drawn_as_one_near_it() {
        let state = card();
        let (device, queue) = (&state.device, &state.queue);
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
            renderer.upload(device, queue, 1, &plain(ORANGE), &ripples);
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
}
