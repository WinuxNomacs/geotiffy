//! Draws the 3D view on the graphics card, into textures of its own: a sky, and tiles of heights with the pictures of
//! the layers of the 2D map over them, from the bottom up. It knows nothing of the window, so that the tests draw with it
//! too.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex, PoisonError};

use geotiffy_core::{CELLS, HeightGrid, Matrix, Picture, PointShape, Shapes3d, Sight};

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
const FRAME_BYTES: u64 = 208;
/// Of the uniforms of a layer at its heights, as lifted.wgsl has them.
const LIFT_BYTES: u64 = 48;

/// How the corners of triangles, the pieces of lines and the points of layers at their heights are laid out for the shader.
const SOLID: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
const PIECE: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Float32];
const POINT: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Float32];

/// What is kept on the card: the heights of a tile, the picture of a layer over a tile, or what a layer draws at its
/// heights. Each has a key of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Held<K> {
    Heights(K),
    Picture(K),
    Shapes(K),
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

/// What lies behind the ground. Colours are as egui has them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Backdrop {
    Sky,
    /// A floor of squares under the sky, at a height as those of the ground are drawn: from the base, and raised.
    Grid {
        height: f64,
        floor: [u8; 3],
        lines: [u8; 3],
        strong: [u8; 3],
    },
    Space,
    Colour([u8; 3]),
    /// Nothing: see-through, as a picture of a map is around it.
    Clear,
}

/// A layer whose points, lines and polygons are drawn at their heights.
#[derive(Debug, Clone, Copy)]
pub struct Lifted<K> {
    pub shapes: K,
    /// From the place the camera looks at to the origin of the shapes, in the units of the map.
    pub shift: [f64; 2],
    pub metres_per_unit: [f64; 2],
    /// From 0 to 1.
    pub opacity: f32,
}

/// The part of the whole picture that a target holds, from 0 to 1 across and down from the top left. A picture larger than the
/// card draws is drawn in parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub corner: (f64, f64),
    pub size: (f64, f64),
}

impl Part {
    pub const WHOLE: Part = Part {
        corner: (0.0, 0.0),
        size: (1.0, 1.0),
    };

    /// Its middle and half its width and height, from -1 to 1 as the card counts across and up the whole picture.
    fn on_card(&self) -> [f64; 4] {
        let middle_x = (self.corner.0 + self.size.0 / 2.0) * 2.0 - 1.0;
        let middle_y = 1.0 - (self.corner.1 + self.size.1 / 2.0) * 2.0;
        [middle_x, middle_y, self.size.0, self.size.1]
    }

    /// What takes the whole picture to this part.
    fn matrix(&self) -> Matrix {
        let [x, y, half_width, half_height] = self.on_card();
        #[rustfmt::skip]
        let matrix = Matrix([
            1.0 / half_width, 0.0, 0.0, 0.0,
            0.0, 1.0 / half_height, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            -x / half_width, -y / half_height, 0.0, 1.0,
        ]);
        matrix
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
    pub backdrop: Backdrop,
    /// In pixels: those of the part.
    pub size: (u32, u32),
    /// Of the whole picture that `sight` sees.
    pub part: Part,
    pub tiles: &'a [Placed<K>],
    /// Drawn after the ground.
    pub lifted: &'a [Lifted<K>],
}

struct OnCard {
    group: wgpu::BindGroup,
    last_seen: u64,
}

/// What a layer draws at its heights, on the card. A buffer is left out when it would be empty.
struct ShapesOnCard {
    triangles: Option<wgpu::Buffer>,
    /// Corners of triangles, of which the first `opaque` hide what lies behind.
    corners: u32,
    opaque: u32,
    pieces: Option<wgpu::Buffer>,
    piece_count: u32,
    points: Option<wgpu::Buffer>,
    point_count: u32,
    shape: u32,
    last_seen: u64,
}

struct Target {
    size: (u32, u32),
    colour: wgpu::Texture,
    colour_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
}

/// What a view draws with of its own: the uniforms of its frame and of its drawings, and what it is drawn into. Writes to
/// the card's buffers all land before the frame is drawn, so two views that shared them would both be drawn as the last.
struct Canvas<K> {
    frame_buffer: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    draws: Draws,
    lifts: Draws,
    target: Option<Target>,
    /// The layers drawn at their heights in its last frame, which stay on the card while a view draws them.
    used: HashSet<K>,
    /// The frame it was last drawn in. One not drawn in this frame nor the one before is gone, with its view.
    last_frame: u64,
}

pub struct Renderer<K> {
    sky: wgpu::RenderPipeline,
    ground: wgpu::RenderPipeline,
    picture: wgpu::RenderPipeline,
    /// Of layers at their heights: triangles that hide what lies behind, and those that do not, pieces of lines, and points.
    solid: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    points: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    heights_layout: wgpu::BindGroupLayout,
    picture_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    lift_layout: wgpu::BindGroupLayout,
    /// Of each view, by its number.
    canvases: HashMap<usize, Canvas<K>>,
    indices: wgpu::Buffer,
    index_count: u32,
    held: HashMap<Held<K>, OnCard>,
    shapes: HashMap<K, ShapesOnCard>,
    /// What is on the card, for whoever holds the heights and pictures until they are.
    on_card: Arc<Mutex<HashSet<Held<K>>>>,
    frame: u64,
    /// The views drawn in this frame of the window. A view drawn again begins the next frame.
    drawn_now: Vec<usize>,
}

/// The uniforms of the drawings of a frame, one after the other.
struct Draws {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    stride: u64,
    /// How many there is room for, of how many bytes each.
    room: usize,
    bytes: u64,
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("3D view"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let lift_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3D view: a layer at its heights"),
            entries: &[uniform(0, LIFT_BYTES, true)],
        });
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
        let lifted_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("3D view: layers at their heights"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("lifted.wgsl"))),
        });
        let lifted_layout = layout(&[Some(&frame_layout), Some(&lift_layout)]);
        let lifted =
            |vertex: &str, fragment: &str, depth: Depth, buffer: wgpu::VertexBufferLayout| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("3D view: a layer at its heights"),
                    layout: Some(&lifted_layout),
                    vertex: wgpu::VertexState {
                        module: &lifted_module,
                        entry_point: Some(vertex),
                        buffers: &[Some(buffer)],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(depth == Depth::Nearest),
                        depth_compare: Some(match depth {
                            Depth::Nearest => wgpu::CompareFunction::Greater,
                            _ => wgpu::CompareFunction::GreaterEqual,
                        }),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &lifted_module,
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
        let buffer = |stride: u64, step_mode, attributes| wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode,
            attributes,
        };
        let (vertex, instance) = (wgpu::VertexStepMode::Vertex, wgpu::VertexStepMode::Instance);
        let solid = lifted(
            "vs_solid",
            "fs_solid",
            Depth::Nearest,
            buffer(16, vertex, &SOLID),
        );
        let glass = lifted(
            "vs_solid",
            "fs_solid",
            Depth::Over,
            buffer(16, vertex, &SOLID),
        );
        let lines = lifted(
            "vs_piece",
            "fs_flat",
            Depth::Over,
            buffer(32, instance, &PIECE),
        );
        let points = lifted(
            "vs_point",
            "fs_point",
            Depth::Over,
            buffer(20, instance, &POINT),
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
            solid,
            glass,
            lines,
            points,
            frame_layout,
            sampler,
            heights_layout,
            picture_layout,
            draw_layout,
            lift_layout,
            canvases: HashMap::new(),
            indices,
            index_count: index_list.len() as u32,
            held: HashMap::new(),
            shapes: HashMap::new(),
            on_card: Arc::default(),
            frame: 0,
            drawn_now: Vec::new(),
        }
    }

    fn canvas(&self, device: &wgpu::Device) -> Canvas<K> {
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D view: frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3D view: frame"),
            layout: &self.frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Canvas {
            frame_buffer,
            frame_group,
            draws: Draws::new(device, &self.draw_layout, MOST_DRAWN * 4, DRAW_BYTES),
            lifts: Draws::new(device, &self.lift_layout, 16, LIFT_BYTES),
            target: None,
            used: HashSet::new(),
            last_frame: 0,
        }
    }

    /// What is on the card. Shared, so that whoever holds the heights and pictures can let them go.
    pub fn on_card(&self) -> Arc<Mutex<HashSet<Held<K>>>> {
        self.on_card.clone()
    }

    pub fn has(&self, held: &Held<K>) -> bool {
        match held {
            Held::Shapes(key) => self.shapes.contains_key(key),
            _ => self.held.contains_key(held),
        }
    }

    /// Puts what a layer draws at its heights on the card.
    pub fn upload_shapes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: K,
        shapes: &Shapes3d,
    ) {
        let buffer = |label: &str, bytes: Vec<u8>| {
            (!bytes.is_empty()).then(|| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: bytes.len() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&buffer, 0, &bytes);
                buffer
            })
        };
        let corners = (shapes.triangles.iter())
            .flat_map(|corner| floats(&corner.at).chain(corner.colour).collect::<Vec<u8>>())
            .collect();
        let pieces = (shapes.pieces.iter())
            .flat_map(|piece| {
                let ends = floats(&piece.from).chain(floats(&piece.to));
                ends.chain(piece.colour)
                    .chain(piece.width.to_le_bytes())
                    .collect::<Vec<u8>>()
            })
            .collect();
        let points = (shapes.points.iter())
            .flat_map(|point| {
                let at = floats(&point.at).chain(point.colour);
                at.chain(point.size.to_le_bytes()).collect::<Vec<u8>>()
            })
            .collect();
        let on_card = ShapesOnCard {
            triangles: buffer("3D view: triangles of a layer", corners),
            corners: shapes.triangles.len() as u32,
            opaque: shapes.opaque.min(shapes.triangles.len()) as u32,
            pieces: buffer("3D view: lines of a layer", pieces),
            piece_count: shapes.pieces.len() as u32,
            points: buffer("3D view: points of a layer", points),
            point_count: shapes.points.len() as u32,
            shape: match shapes.shape {
                PointShape::Circle => 0,
                PointShape::Square => 1,
                PointShape::Triangle => 2,
                PointShape::Diamond => 3,
                PointShape::Cross => 4,
            },
            last_seen: self.frame,
        };
        self.shapes.insert(key, on_card);
        self.lock().insert(Held::Shapes(key));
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

    /// Draws a frame of the first view.
    #[cfg(test)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &View<'_, K>,
    ) {
        self.draw_in(0, device, queue, encoder, view);
    }

    /// Draws a frame of a view, the one of that number, into the texture that [`Renderer::drawn_in`] gives. Tiles that
    /// are not on the card are left out.
    pub fn draw_in(
        &mut self,
        number: usize,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &View<'_, K>,
    ) {
        if self.drawn_now.contains(&number) {
            self.frame += 1;
            self.drawn_now.clear();
        }
        self.drawn_now.push(number);
        if !self.canvases.contains_key(&number) {
            let canvas = self.canvas(device);
            self.canvases.insert(number, canvas);
        }
        let canvas = self.canvases.get_mut(&number).expect("made above");
        let size = (view.size.0.max(1), view.size.1.max(1));
        if (canvas.target.as_ref()).is_none_or(|target| target.size != size) {
            canvas.target = Some(target(device, size));
        }
        queue.write_buffer(
            &canvas.frame_buffer,
            0,
            &frame_bytes(view.sight, view.part, view.light, view.backdrop),
        );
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
        if uniforms.len() > canvas.draws.room {
            let room = uniforms.len().next_power_of_two();
            canvas.draws = Draws::new(device, &self.draw_layout, room, DRAW_BYTES);
        }
        canvas.draws.write(queue, &uniforms);
        // Then the layers at their heights whose shapes are on the card.
        let lifted: Vec<(Lifted<K>, Vec<u8>)> = (view.lifted.iter())
            .filter_map(|lifted| {
                let kept = self.shapes.get_mut(&lifted.shapes)?;
                kept.last_seen = frame;
                Some((*lifted, lift_bytes(lifted, kept.shape, view)))
            })
            .collect();
        if lifted.len() > canvas.lifts.room {
            let room = lifted.len().next_power_of_two();
            canvas.lifts = Draws::new(device, &self.lift_layout, room, LIFT_BYTES);
        }
        let lift_uniforms: Vec<Vec<u8>> = lifted.iter().map(|(_, bytes)| bytes.clone()).collect();
        canvas.lifts.write(queue, &lift_uniforms);
        canvas.used = lifted.iter().map(|(lifted, _)| lifted.shapes).collect();
        canvas.last_frame = frame;
        let target = canvas.target.as_ref().expect("made above");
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
            pass.set_bind_group(0, &canvas.frame_group, &[]);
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
                    pass.set_bind_group(2, &canvas.draws.group, &[offset]);
                    pass.draw_indexed(0..self.index_count, 0, 0..1);
                    offset += canvas.draws.stride as u32;
                }
            }
            // Those that hide what lies behind them first, of all layers, then those that let it show through, then the
            // lines and points over them.
            let stride = canvas.lifts.stride as u32;
            for pass_of in [Pass::Solid, Pass::Glass, Pass::Lines, Pass::Points] {
                for (index, (lifted, _)) in lifted.iter().enumerate() {
                    let kept = &self.shapes[&lifted.shapes];
                    // A layer that is not wholly opaque lets everything show through.
                    let opaque = if lifted.opacity >= 1.0 {
                        kept.opaque
                    } else {
                        0
                    };
                    let (pipeline, buffer, drawn, instances) = match pass_of {
                        Pass::Solid => (&self.solid, &kept.triangles, 0..opaque, 0..1),
                        Pass::Glass => (&self.glass, &kept.triangles, opaque..kept.corners, 0..1),
                        Pass::Lines => (&self.lines, &kept.pieces, 0..6, 0..kept.piece_count),
                        Pass::Points => (&self.points, &kept.points, 0..6, 0..kept.point_count),
                    };
                    let Some(buffer) = buffer else {
                        continue;
                    };
                    if drawn.is_empty() || instances.is_empty() {
                        continue;
                    }
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(1, &canvas.lifts.group, &[index as u32 * stride]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(drawn, instances);
                }
            }
        }
        self.forget_oldest();
    }

    /// Runs the commands of `encoder`, which draw a frame of the first view, and reads the frame back.
    #[cfg(test)]
    pub fn read(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
    ) -> Result<Picture, String> {
        self.read_in(0, device, queue, encoder)
    }

    /// Runs the commands of `encoder`, which draw a frame of a view, and reads the frame back. Waits for the graphics card.
    pub fn read_in(
        &self,
        number: usize,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
    ) -> Result<Picture, String> {
        let (texture, _) = self.drawn_in(number).ok_or("nothing is drawn")?;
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

    /// The numbers of the views that are drawn.
    pub fn views(&self) -> HashSet<usize> {
        self.canvases.keys().copied().collect()
    }

    /// What the last frame of a view drew: [`COLOUR`], of the size it was asked for.
    pub fn drawn_in(&self, number: usize) -> Option<(&wgpu::Texture, &wgpu::TextureView)> {
        let target = self.canvases.get(&number)?.target.as_ref()?;
        Some((&target.colour, &target.colour_view))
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
        // What a layer draws at its heights is large, and goes as soon as no view draws it.
        let frame = self.frame;
        (self.canvases).retain(|_, canvas| canvas.last_frame + 1 >= frame);
        let used: HashSet<K> = (self.canvases.values())
            .flat_map(|canvas| canvas.used.iter().copied())
            .collect();
        (self.shapes.keys())
            .filter(|key| !used.contains(key))
            .for_each(|key| forgotten.push(Held::Shapes(*key)));
        let mut on_card = self.lock();
        for held in &forgotten {
            on_card.remove(held);
        }
        drop(on_card);
        for held in forgotten {
            match held {
                Held::Shapes(key) => self.shapes.remove(&key).map(|_| ()),
                _ => self.held.remove(&held).map(|_| ()),
            };
        }
    }
}

/// The passes in which layers at their heights are drawn.
#[derive(Clone, Copy)]
enum Pass {
    Solid,
    Glass,
    Lines,
    Points,
}

impl Draws {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, room: usize, bytes: u64) -> Self {
        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let stride = bytes.next_multiple_of(alignment);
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
                    size: NonZeroU64::new(bytes),
                }),
            }],
        });
        Draws {
            buffer,
            group,
            stride,
            room,
            bytes,
        }
    }

    /// Writes the uniforms of a frame, one after the other, each `bytes` long.
    fn write(&self, queue: &wgpu::Queue, uniforms: &[Vec<u8>]) {
        let stride = self.stride as usize;
        let mut all = vec![0; uniforms.len() * stride];
        for (index, uniform) in uniforms.iter().enumerate() {
            debug_assert_eq!(uniform.len() as u64, self.bytes);
            all[index * stride..index * stride + uniform.len()].copy_from_slice(uniform);
        }
        queue.write_buffer(&self.buffer, 0, &all);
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

fn frame_bytes(sight: &Sight, part: Part, light: Option<[f64; 3]>, backdrop: Backdrop) -> Vec<u8> {
    let half = (geotiffy_core::FIELD_OF_VIEW / 2.0).tan();
    let axis = |axis: [f64; 3], w: f64| [axis[0], axis[1], axis[2], w].map(|value| value as f32);
    let towards = light.map_or([0.0, 0.0, 1.0], |light| {
        let length = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
        light.map(|value| value / length)
    });
    let [middle_x, middle_y, half_width, half_height] = part.on_card();
    let view_projection = part.matrix().times(&sight.view_projection);
    let mut bytes: Vec<u8> = floats(&view_projection.to_f32()).collect();
    bytes.extend(floats(&axis(sight.forward, half)));
    bytes.extend(floats(&axis(sight.right, sight.aspect)));
    bytes.extend(floats(&axis(sight.up, half_width)));
    bytes.extend(floats(&axis(
        towards,
        if light.is_some() { 1.0 } else { 0.0 },
    )));
    let colour =
        |[red, green, blue]: [u8; 3]| [red, green, blue, 255].map(|part| f32::from(part) / 255.0);
    let none = [0; 3];
    let (kind, height, paint, lines, strong) = match backdrop {
        Backdrop::Sky => (0.0, 0.0, none, none, none),
        Backdrop::Grid {
            height,
            floor,
            lines,
            strong,
        } => (1.0, height as f32, floor, lines, strong),
        Backdrop::Space => (2.0, 0.0, none, none, none),
        Backdrop::Colour(paint) => (3.0, 0.0, paint, none, none),
        Backdrop::Clear => (4.0, 0.0, none, none, none),
    };
    bytes.extend(floats(&[kind, height, middle_x as f32, middle_y as f32]));
    for part in [paint, lines, strong] {
        bytes.extend(floats(&colour(part)));
    }
    bytes.extend(floats(&axis(sight.eye, half_height)));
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

fn lift_bytes<K>(lifted: &Lifted<K>, shape: u32, view: &View<'_, K>) -> Vec<u8> {
    let mut bytes: Vec<u8> = floats(&[
        lifted.shift[0] as f32,
        lifted.shift[1] as f32,
        lifted.metres_per_unit[0] as f32,
        lifted.metres_per_unit[1] as f32,
        view.base as f32,
        view.exaggeration as f32,
        lifted.opacity,
    ])
    .collect();
    bytes.extend(shape.to_le_bytes());
    bytes.extend(floats(&[view.size.0 as f32, view.size.1 as f32, 0.0, 0.0]));
    debug_assert_eq!(bytes.len() as u64, LIFT_BYTES);
    bytes
}

/// Shows what a [`Renderer`] drew, in the render pass of the window.
pub struct Shower {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// What each view shows, by its number.
    groups: HashMap<usize, wgpu::BindGroup>,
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
            groups: HashMap::new(),
        }
    }

    /// Shows this in a view, the one of that number, from now on.
    pub fn show(&mut self, number: usize, device: &wgpu::Device, drawn: &wgpu::TextureView) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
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
        });
        self.groups.insert(number, group);
    }

    /// Lets go of what views that are gone showed.
    pub fn keep_only(&mut self, views: &HashSet<usize>) {
        self.groups.retain(|number, _| views.contains(number));
    }

    pub fn paint(&self, number: usize, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(group) = self.groups.get(&number) {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use geotiffy_core::{Area, Camera, Ground};

    use super::*;
    use crate::card;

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
        state: &crate::Card,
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
        state: &crate::Card,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        size: (u32, u32),
    ) -> Vec<[u8; 4]> {
        draw_lit(state, renderer, camera, tiles, size, None)
    }

    fn draw_lit(
        state: &crate::Card,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        size: (u32, u32),
        light: Option<[f64; 3]>,
    ) -> Vec<[u8; 4]> {
        draw_all(state, renderer, camera, tiles, &[], size, light)
    }

    fn draw_all(
        state: &crate::Card,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        lifted: &[Lifted<u32>],
        size: (u32, u32),
        light: Option<[f64; 3]>,
    ) -> Vec<[u8; 4]> {
        let backdrop = Backdrop::Sky;
        draw_before(
            state, renderer, camera, tiles, lifted, size, light, backdrop,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_before(
        state: &crate::Card,
        renderer: &mut Renderer<u32>,
        camera: &Camera,
        tiles: &[Placed<u32>],
        lifted: &[Lifted<u32>],
        size: (u32, u32),
        light: Option<[f64; 3]>,
        backdrop: Backdrop,
    ) -> Vec<[u8; 4]> {
        let (device, queue) = (&state.device, &state.queue);
        let sight = camera.sight(f64::from(size.0) / f64::from(size.1));
        let view = View {
            sight: &sight,
            base: camera.height,
            exaggeration: GROUND.exaggeration,
            light,
            backdrop,
            size,
            part: Part::WHOLE,
            tiles,
            lifted,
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
        let [red, green, blue, _] = pixel.map(u16::from);
        red > 2 * green && red > 2 * blue
    }

    fn is_sky(pixel: [u8; 4]) -> bool {
        // Blue above the horizon, grey below it: never more red than blue.
        pixel[2] >= pixel[0]
    }

    #[test]
    fn two_views_drawn_in_one_frame_look_as_each_alone_and_keep_a_layer_that_only_one_of_them_draws()
     {
        use geotiffy_core::Corner3d;

        let state = card(true).unwrap();
        let (device, queue) = (&state.device, &state.queue);
        let mut renderer = Renderer::new(device);
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.0,
            distance: 800.0,
        };
        // Far to the east, where there is no ground.
        let elsewhere = Camera {
            target: (50_000.0, 0.0),
            ..camera
        };
        let area = Area {
            west: -500.0,
            south: -500.0,
            east: 500.0,
            north: 500.0,
        };
        upload(
            &state,
            &mut renderer,
            1,
            &plain(RED),
            &heights(area, |_, _| 0.0),
        );
        let wall = [[-50.0, 0.0, 0.0], [50.0, 0.0, 0.0], [50.0, 0.0, 80.0]];
        let shapes = Shapes3d {
            origin: (0.0, 0.0),
            triangles: wall.map(|at| Corner3d { at, colour: ORANGE }).to_vec(),
            opaque: 3,
            pieces: Vec::new(),
            points: Vec::new(),
            shape: PointShape::Square,
            lifted: vec![true],
            anchors: Vec::new(),
            heights: Some((0.0, 80.0)),
        };
        renderer.upload_shapes(device, queue, 7, &shapes);
        let lifted = [Lifted {
            shapes: 7,
            shift: [0.0, 0.0],
            metres_per_unit: [1.0, 1.0],
            opacity: 1.0,
        }];
        let tiles = [placed(&camera, 1, area)];
        let alone = draw_all(&state, &mut renderer, &camera, &tiles, &lifted, SIZE, None);
        let middle = pixel(&camera, [0.0, -200.0, 0.0], SIZE);
        assert!(is_reddish(at(&alone, middle)), "{:?}", at(&alone, middle));

        let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
        let (sight, other_sight) = (camera.sight(aspect), elsewhere.sight(aspect));
        let other_tiles = [placed(&elsewhere, 1, area)];
        fn view<'a>(
            sight: &'a Sight,
            tiles: &'a [Placed<u32>],
            lifted: &'a [Lifted<u32>],
        ) -> View<'a, u32> {
            View {
                sight,
                base: 0.0,
                exaggeration: GROUND.exaggeration,
                light: None,
                backdrop: Backdrop::Sky,
                size: SIZE,
                part: Part::WHOLE,
                tiles,
                lifted,
            }
        }
        let frame = |renderer: &mut Renderer<u32>, lifted: &[Lifted<u32>]| {
            let mut encoder = device.create_command_encoder(&Default::default());
            renderer.draw_in(
                0,
                device,
                queue,
                &mut encoder,
                &view(&sight, &tiles, lifted),
            );
            renderer.draw_in(
                1,
                device,
                queue,
                &mut encoder,
                &view(&other_sight, &other_tiles, &[]),
            );
            let first = renderer.read_in(0, device, queue, encoder).unwrap();
            let encoder = device.create_command_encoder(&Default::default());
            let second = renderer.read_in(1, device, queue, encoder);
            (first.rgba, second.map(|second| second.rgba))
        };
        // The second view is drawn after the first, in the same frame, with another camera.
        let (first, second) = frame(&mut renderer, &lifted);
        assert!(
            first == alone.as_flattened(),
            "the first view is not drawn as it is alone"
        );
        let second = second.unwrap().as_chunks::<4>().0.to_vec();
        assert!(is_sky(at(&second, middle)), "{:?}", at(&second, middle));
        assert!(renderer.has(&Held::Shapes(7)));
        assert_eq!(renderer.views(), HashSet::from([0, 1]));
        // Neither draws the layer: it goes.
        let (_, second) = frame(&mut renderer, &[]);
        assert!(second.is_ok() && !renderer.has(&Held::Shapes(7)));
        // A view that is no longer drawn goes after a frame without it.
        for _ in 0..2 {
            let mut encoder = device.create_command_encoder(&Default::default());
            renderer.draw_in(0, device, queue, &mut encoder, &view(&sight, &tiles, &[]));
            queue.submit([encoder.finish()]);
        }
        assert_eq!(renderer.views(), HashSet::from([0]));
    }

    #[test]
    fn the_sky_is_above_the_ground_and_a_near_ridge_hides_a_far_tile() {
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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

    const DARK_GRID: Backdrop = Backdrop::Grid {
        height: -1.0,
        floor: [22, 24, 29],
        lines: [45, 52, 64],
        strong: [70, 84, 106],
    };

    /// Looking north, nearly level, over one red tile of 1 000 m.
    fn looking_north() -> (Camera, Area) {
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.35,
            distance: 500.0,
        };
        let area = Area {
            west: -500.0,
            south: -500.0,
            east: 500.0,
            north: 500.0,
        };
        (camera, area)
    }

    #[test]
    fn each_background_lies_behind_the_ground_and_shows_where_there_is_none_and_a_clear_one_is_see_through()
     {
        let state = card(true).unwrap();
        let mut renderer = Renderer::new(&state.device);
        let (camera, area) = looking_north();
        upload(
            &state,
            &mut renderer,
            1,
            &plain(RED),
            &heights(area, |_, _| 0.0),
        );
        let tiles = [placed(&camera, 1, area)];
        let ground = pixel(&camera, [0.0, -200.0, 0.0], SIZE);
        // Beyond the tile, on the floor of the grid; and far off, near the horizon.
        let beyond = pixel(&camera, [0.0, 800.0, -1.0], SIZE);
        let far = pixel(&camera, [0.0, 20_000.0, -1.0], SIZE);
        let draw = |renderer: &mut Renderer<u32>, backdrop: Backdrop| {
            let picture = draw_before(&state, renderer, &camera, &tiles, &[], SIZE, None, backdrop);
            assert!(is_reddish(at(&picture, ground)), "{backdrop:?}");
            [(5, 2), beyond, far].map(|place| at(&picture, place))
        };

        let [sky, below, horizon] = draw(&mut renderer, Backdrop::Sky);
        assert!(sky[2] > sky[0] + 40, "{sky:?}");
        // Grey below the horizon.
        assert!(
            below[0].abs_diff(below[2]) < 30 && below[0] > 110,
            "{below:?}"
        );
        let [above, floor, far_off] = draw(&mut renderer, DARK_GRID);
        assert_eq!(above, sky);
        assert!(floor.iter().take(3).all(|part| *part < 110), "{floor:?}");
        assert!(is_sky(floor));
        // Far off, the floor has the colour of the horizon, without lines that shimmer.
        let pale = [204, 219, 235];
        assert!(
            (0..3).all(|part| far_off[part].abs_diff(pale[part]) < 16),
            "{far_off:?} {horizon:?}"
        );
        let [above, below, _] = draw(&mut renderer, Backdrop::Space);
        assert!(above.iter().take(3).all(|part| *part < 40), "{above:?}");
        assert!(below.iter().take(3).all(|part| *part < 40), "{below:?}");
        let blue = [30, 40, 220];
        for seen in draw(&mut renderer, Backdrop::Colour(blue)) {
            assert_eq!(seen, [30, 40, 220, 255]);
        }
        // Around the ground of a picture, nothing.
        for seen in draw(&mut renderer, Backdrop::Clear) {
            assert_eq!(seen, [0, 0, 0, 0]);
        }
    }

    #[test]
    fn from_straight_above_the_floor_of_the_grid_shows_around_the_ground_and_never_over_it() {
        let state = card(true).unwrap();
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
        upload(
            &state,
            &mut renderer,
            3,
            &plain(RED),
            &heights(area, |_, _| 0.0),
        );
        let tiles = [placed(&camera, 3, area)];
        let picture = draw_before(
            &state,
            &mut renderer,
            &camera,
            &tiles,
            &[],
            SIZE,
            None,
            DARK_GRID,
        );
        let inside = pixel(&camera, [0.0, 0.0, 0.0], SIZE);
        let corner = pixel(&camera, [95.0, 95.0, 0.0], SIZE);
        assert!(is_reddish(at(&picture, inside)) && is_reddish(at(&picture, corner)));
        // Around it, the floor and its lines, and nothing else: no sky, and nothing undefined straight down.
        let around: Vec<_> = (picture.iter())
            .filter(|pixel| !is_reddish(**pixel))
            .collect();
        assert!(around.len() > picture.len() / 2);
        assert!(
            around
                .iter()
                .all(|pixel| is_sky(**pixel) && pixel[2] <= 106 && pixel[0] >= 22)
        );
        let floor = around
            .iter()
            .filter(|pixel| pixel[..3] == [22, 24, 29])
            .count();
        let lines = around.iter().filter(|pixel| pixel[2] > 40).count();
        assert!(
            floor > around.len() / 2 && lines > 100,
            "{floor} {lines} {}",
            around.len()
        );
    }

    #[test]
    fn the_stars_of_deep_space_turn_with_the_camera_and_are_the_same_each_time() {
        let state = card(true).unwrap();
        let mut renderer = Renderer::new(&state.device);
        let (camera, area) = looking_north();
        upload(
            &state,
            &mut renderer,
            1,
            &plain(RED),
            &heights(area, |_, _| 0.0),
        );
        let size = (600, 400);
        let mut draw = |camera: &Camera| {
            let tiles = [placed(camera, 1, area)];
            draw_before(
                &state,
                &mut renderer,
                camera,
                &tiles,
                &[],
                size,
                None,
                Backdrop::Space,
            )
        };
        let stars = |picture: &[[u8; 4]]| -> Vec<usize> {
            let upper = &picture[..picture.len() / 4];
            (upper.iter().enumerate())
                .filter(|(_, pixel)| pixel[..3].iter().any(|part| *part > 100))
                .map(|(index, _)| index)
                .collect()
        };
        let seen = stars(&draw(&camera));
        assert!(seen.len() > 10, "{}", seen.len());
        assert_eq!(stars(&draw(&camera)), seen);
        let turned = Camera {
            heading: 0.05,
            ..camera
        };
        // They move across the picture: few stay where they were.
        let other = stars(&draw(&turned));
        let stayed = other.iter().filter(|star| seen.contains(star)).count();
        assert!(
            other.len() > 10 && stayed * 4 < other.len(),
            "{stayed} of {}",
            other.len()
        );
    }

    #[test]
    fn a_frame_is_drawn_at_the_size_asked_for_and_leaves_out_tiles_not_on_the_card() {
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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
        let state = card(true).unwrap();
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

    #[test]
    fn a_layer_at_its_heights_is_drawn_over_the_ground_where_it_lies_and_leaves_the_card_with_its_frames()
     {
        use geotiffy_core::{Corner3d, Piece3d, Point3d};

        let state = card(true).unwrap();
        let mut renderer = Renderer::new(&state.device);
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.2,
            distance: 600.0,
        };
        let area = Area {
            west: -1_000.0,
            south: -1_000.0,
            east: 1_000.0,
            north: 1_000.0,
        };
        upload(
            &state,
            &mut renderer,
            1,
            &plain(GREEN),
            &heights(area, |_, _| 0.0),
        );
        // All of it counts from a place away from the one the camera looks at.
        let origin = (10.0, 20.0);
        let at = |x: f64, y: f64, height: f64| {
            [(x - origin.0) as f32, (y - origin.1) as f32, height as f32]
        };
        // A wall facing the camera, 80 high; a line 40 up, from behind the camera to before it; a square point 30 up.
        let wall = [
            at(-50.0, 100.0, 0.0),
            at(50.0, 100.0, 0.0),
            at(50.0, 100.0, 80.0),
            at(-50.0, 100.0, 80.0),
        ];
        let triangles = [0, 1, 2, 0, 2, 3].map(|index| Corner3d {
            at: wall[index],
            colour: ORANGE,
        });
        let shapes = Shapes3d {
            origin,
            triangles: triangles.to_vec(),
            opaque: 6,
            pieces: vec![
                Piece3d {
                    from: at(0.0, -3_000.0, 40.0),
                    to: at(0.0, 0.0, 40.0),
                    colour: RED,
                    width: 4.0,
                },
                // From behind the camera on the left, across.
                Piece3d {
                    from: at(-3_000.0, -3_000.0, 40.0),
                    to: at(300.0, 300.0, 40.0),
                    colour: PURPLE,
                    width: 4.0,
                },
            ],
            points: vec![Point3d {
                at: at(150.0, 0.0, 30.0),
                colour: BLUE,
                size: 12.0,
            }],
            shape: PointShape::Square,
            lifted: vec![true],
            anchors: Vec::new(),
            heights: Some((0.0, 80.0)),
        };
        renderer.upload_shapes(&state.device, &state.queue, 7, &shapes);
        assert!(
            renderer.has(&Held::Shapes(7))
                && renderer
                    .on_card()
                    .lock()
                    .unwrap()
                    .contains(&Held::Shapes(7))
        );
        let lifted = |opacity: f32| Lifted {
            shapes: 7,
            shift: [origin.0 - camera.target.0, origin.1 - camera.target.1],
            metres_per_unit: [1.0, 1.0],
            opacity,
        };
        let tiles = [placed(&camera, 1, area)];
        let picture = draw_all(
            &state,
            &mut renderer,
            &camera,
            &tiles,
            &[lifted(1.0)],
            SIZE,
            None,
        );
        keep("lifted", &picture, SIZE);
        let wall = pixel(&camera, [0.0, 100.0, 40.0], SIZE);
        assert_eq!(at_pixel(&picture, wall), ORANGE);
        // The line, where it lies before the camera, and nothing of it behind.
        let line = pixel(&camera, [0.0, -300.0, 40.0], SIZE);
        assert_eq!(at_pixel(&picture, line), RED);
        // It ends 40 up over the place the camera looks at, a little above the middle: what lies behind the camera would
        // reach the top.
        let upper = &picture[..(SIZE.0 * 60) as usize];
        assert!(!upper.contains(&RED));
        // The one across is as wide where it is seen as it should be: four pixels, and a little more down a column, which
        // it crosses at a slant.
        let (column, row) = pixel(&camera, [100.0, 100.0, 40.0], SIZE);
        let down = (row.saturating_sub(15)..row + 15)
            .filter(|&row| at_pixel(&picture, (column, row)) == PURPLE)
            .count();
        assert!((4..=6).contains(&down), "{down}");
        assert!(is_sky(at_pixel(&picture, (5, 2))));
        // The point, as a square of 12 pixels.
        let (column, row) = pixel(&camera, [150.0, 0.0, 30.0], SIZE);
        assert_eq!(at_pixel(&picture, (column, row)), BLUE);
        assert_eq!(at_pixel(&picture, (column + 5, row + 5)), BLUE);
        assert_ne!(at_pixel(&picture, (column + 9, row)), BLUE);
        // Half see-through, the ground shows through the wall.
        let picture = draw_all(
            &state,
            &mut renderer,
            &camera,
            &tiles,
            &[lifted(0.5)],
            SIZE,
            None,
        );
        let seen = at_pixel(&picture, wall);
        let half = [135, 170, 25];
        assert!(
            (0..3).all(|index| seen[index].abs_diff(half[index]) <= 6),
            "{seen:?}"
        );
        // A frame without the layer lets it go, and then there is only the ground.
        let picture = draw_all(&state, &mut renderer, &camera, &tiles, &[], SIZE, None);
        assert!(
            !renderer.has(&Held::Shapes(7))
                && !renderer
                    .on_card()
                    .lock()
                    .unwrap()
                    .contains(&Held::Shapes(7))
        );
        assert_eq!(at_pixel(&picture, wall), GREEN);
        let picture = draw_all(
            &state,
            &mut renderer,
            &camera,
            &tiles,
            &[lifted(1.0)],
            SIZE,
            None,
        );
        assert_eq!(at_pixel(&picture, wall), GREEN);
    }

    #[test]
    fn a_frame_drawn_in_parts_is_the_one_drawn_whole_with_each_background_and_lines_as_wide_in_pixels()
     {
        use geotiffy_core::{Piece3d, Point3d};

        let state = card(true).unwrap();
        let (device, queue) = (&state.device, &state.queue);
        let mut renderer = Renderer::new(device);
        let (camera, area) = looking_north();
        upload(
            &state,
            &mut renderer,
            1,
            &plain(GREEN),
            &heights(area, |x, _| x / 10.0),
        );
        let shapes = Shapes3d {
            origin: (0.0, 0.0),
            triangles: Vec::new(),
            opaque: 0,
            pieces: vec![Piece3d {
                from: [-400.0, -100.0, 30.0],
                to: [400.0, 300.0, 30.0],
                colour: RED,
                width: 5.0,
            }],
            points: vec![Point3d {
                at: [60.0, 50.0, 30.0],
                colour: BLUE,
                size: 14.0,
            }],
            shape: PointShape::Square,
            lifted: vec![true, true],
            anchors: Vec::new(),
            heights: Some((0.0, 30.0)),
        };
        renderer.upload_shapes(device, queue, 7, &shapes);
        let lifted = [Lifted {
            shapes: 7,
            shift: [0.0, 0.0],
            metres_per_unit: [1.0, 1.0],
            opacity: 1.0,
        }];
        let tiles = [placed(&camera, 1, area)];
        let size = SIZE;
        let sight = camera.sight(f64::from(size.0) / f64::from(size.1));
        for backdrop in [Backdrop::Sky, DARK_GRID, Backdrop::Space] {
            let view = |size, part| View {
                sight: &sight,
                base: camera.height,
                exaggeration: GROUND.exaggeration,
                light: None,
                backdrop,
                size,
                part,
                tiles: &tiles,
                lifted: &lifted,
            };
            let mut encoder = device.create_command_encoder(&Default::default());
            renderer.draw(device, queue, &mut encoder, &view(size, Part::WHOLE));
            let whole = renderer.read(device, queue, encoder).unwrap();
            // Parts of 128 pixels at most: 3 across and 2 down.
            let mut parts = vec![[0; 4]; (size.0 * size.1) as usize];
            for top in (0..size.1).step_by(128) {
                for left in (0..size.0).step_by(128) {
                    let (across, down) = (128.min(size.0 - left), 128.min(size.1 - top));
                    let part = Part {
                        corner: (
                            f64::from(left) / f64::from(size.0),
                            f64::from(top) / f64::from(size.1),
                        ),
                        size: (
                            f64::from(across) / f64::from(size.0),
                            f64::from(down) / f64::from(size.1),
                        ),
                    };
                    let mut encoder = device.create_command_encoder(&Default::default());
                    renderer.draw(device, queue, &mut encoder, &view((across, down), part));
                    let drawn = renderer.read(device, queue, encoder).unwrap();
                    for (row, line) in drawn
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .chunks_exact(across as usize)
                        .enumerate()
                    {
                        let start = ((top as usize + row) * size.0 as usize) + left as usize;
                        parts[start..start + across as usize].copy_from_slice(line);
                    }
                }
            }
            let whole = whole.rgba.as_chunks::<4>().0.to_vec();
            keep("whole", &whole, size);
            keep("parts", &parts, size);
            let far = (whole.iter().zip(&parts))
                .filter(|(one, other)| {
                    (0..4).any(|channel| one[channel].abs_diff(other[channel]) > 1)
                })
                .count();
            assert_eq!(far, 0, "{backdrop:?}");
            assert!(
                whole.contains(&RED) && whole.contains(&BLUE),
                "{backdrop:?}"
            );
        }
    }

    fn at_pixel(picture: &[[u8; 4]], place: (usize, usize)) -> [u8; 4] {
        at(picture, place)
    }

    const BLUE: [u8; 4] = [30, 30, 220, 255];
    const PURPLE: [u8; 4] = [160, 30, 160, 255];
}
