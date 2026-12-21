// The 3D view: a sky behind, and tiles of heights with the pictures of the layers of the 2D map laid over them, from the
// bottom up. Colours stay as the pictures have them, as egui's do, so that the 3D view shows the colours of the 2D map.

struct Frame {
    view_projection: mat4x4<f32>,
    // xyz: the camera's axes around the place it looks at. forward.w: the tangent of half the field of view;
    // right.w: width over height.
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // xyz: towards the light. w: 1 when the surface is lit by it, 0 when colours are shown as they are.
    light: vec4<f32>,
}

// One drawing of a tile: the ground under the layers, or the picture of one of them.
struct Draw {
    // The north-west corner and the south-east one, in metres around the place the camera looks at. The tile beside starts
    // at the same numbers, so the edges between them are the same to the last bit, and no sky shows through.
    corner: vec2<f32>,
    far: vec2<f32>,
    // The height of that place, and how much heights are raised.
    base: f32,
    exaggeration: f32,
    // How far the edges hang down, in metres, over what rounding leaves open between tiles.
    skirt: f32,
    cells: u32,
    // The part of the picture that lies over the tile: its corner and size, from 0 to 1. A coarser picture stands in
    // for a missing one with a part of it.
    within: vec4<f32>,
    opacity: f32,
    // Whether a skirt hangs from the north, east, south and west edges: only where the tile beside is of another level.
    // Tiles of the same level have the same heights there.
    skirts: vec4<f32>,
    // For each corner of cells along the edges, from the west or the north, the heights of the north, east, south and
    // west edge there that a coarser tile beside has, which the edge takes, so that the two meet without a crack. Below
    // MISSING where it keeps its own.
    edges: array<vec4<f32>, 65>,
}

// Below this, a height is missing.
const MISSING: f32 = -1.0e37;

// Under the layers, where none of them has colours.
const GROUND: vec3<f32> = vec3(0.80, 0.79, 0.75);

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(0) var heights: texture_2d<f32>;
@group(2) @binding(0) var<uniform> drawing: Draw;
@group(3) @binding(0) var picture: texture_2d<f32>;

struct Whole {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
}

// One triangle over the whole target, with the point of the window from -1 to 1.
@vertex
fn vs_whole(@builtin(vertex_index) index: u32) -> Whole {
    let at = vec2(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    return Whole(vec4(at, 0.0, 1.0), at);
}

@fragment
fn fs_sky(whole: Whole) -> @location(0) vec4<f32> {
    let half = frame.forward.w;
    let towards = normalize(frame.forward.xyz + whole.at.x * half * frame.right.w * frame.right.xyz
        + whole.at.y * half * frame.up.xyz);
    let zenith = vec3(0.22, 0.40, 0.68);
    let horizon = vec3(0.80, 0.86, 0.92);
    let below = vec3(0.52, 0.55, 0.58);
    let rise = towards.z;
    var colour = mix(horizon, zenith, pow(clamp(rise, 0.0, 1.0), 0.55));
    if rise < 0.0 {
        colour = mix(horizon, below, clamp(-rise * 6.0, 0.0, 1.0));
    }
    return vec4(colour, 1.0);
}

struct Ground {
    // The same for the ground and each picture over it, which are drawn where the ground is.
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
    // Above 0 near a missing height.
    @location(2) missing: f32,
}

fn height(column: i32, row: i32) -> f32 {
    return textureLoad(heights, vec2(column, row), 0).r;
}

// The height beside, or this one where that is missing.
fn or_here(other: f32, here: f32) -> f32 {
    return select(other, here, other < MISSING);
}

@vertex
fn vs_ground(@builtin(vertex_index) index: u32) -> Ground {
    let cells = i32(drawing.cells);
    let side = drawing.cells + 3u;
    let a = i32(index % side);
    let b = i32(index / side);
    // The outer ring repeats the edge, lowered by the skirt.
    let column = clamp(a - 1, 0, cells);
    let row = clamp(b - 1, 0, cells);
    let sides = vec4(b == 0, a == cells + 2, b == cells + 2, a == 0);
    let hangs = any(sides & (drawing.skirts > vec4(0.5)));
    let uv = vec2(f32(column), f32(row)) / f32(cells);
    let own = height(column + 1, row + 1);
    let along = drawing.edges[select(row, column, row == 0 || row == cells)];
    var coarser = MISSING * 2.0;
    coarser = select(coarser, along.x, row == 0 && along.x > MISSING);
    coarser = select(coarser, along.z, row == cells && along.z > MISSING);
    let across = drawing.edges[row];
    coarser = select(coarser, across.w, column == 0 && across.w > MISSING);
    coarser = select(coarser, across.y, column == cells && across.y > MISSING);
    let here = select(own, coarser, own > MISSING && coarser > MISSING);
    // A skirt covers the crack between two pieces of ground. Where the cell on either side of the edge has no ground,
    // there is no crack, and the skirt would hang there alone. The cell outside reaches the border, and the one inside
    // as far in from the edge.
    let inside = vec2(2 * (column + 1) - a, 2 * (row + 1) - b);
    let is_open = height(a, b) < MISSING || height(inside.x, inside.y) < MISSING;
    let is_missing = here < MISSING || (hangs && is_open);
    let level = select(here, drawing.base, here < MISSING);
    let west = or_here(height(column, row + 1), level);
    let east = or_here(height(column + 2, row + 1), level);
    let north = or_here(height(column + 1, row), level);
    let south = or_here(height(column + 1, row + 2), level);
    let size = vec2(drawing.far.x - drawing.corner.x, drawing.corner.y - drawing.far.y);
    let cell = size / f32(cells);
    let slope = vec2((east - west) / (2.0 * cell.x), (north - south) / (2.0 * cell.y)) * drawing.exaggeration;
    let up = (level - drawing.base) * drawing.exaggeration - select(0.0, drawing.skirt, hangs);
    let x = select(drawing.corner.x + uv.x * size.x, drawing.far.x, column == cells);
    let y = select(drawing.corner.y - uv.y * size.y, drawing.far.y, row == cells);
    let place = vec3(x, y, up);
    var ground: Ground;
    ground.position = frame.view_projection * vec4(place, 1.0);
    ground.uv = uv;
    ground.normal = vec3(-slope.x, -slope.y, 1.0);
    ground.missing = select(0.0, 1.0, is_missing);
    return ground;
}

// How much brighter or darker the light makes a colour: 1 on level ground, and on any ground without the light.
fn lit(normal: vec3<f32>) -> f32 {
    if frame.light.w < 0.5 {
        return 1.0;
    }
    let towards = frame.light.xyz;
    let shade = max(dot(normalize(normal), towards), 0.0) / max(towards.z, 0.1);
    return clamp(mix(1.0, shade, 0.7), 0.3, 1.3);
}

@fragment
fn fs_ground(ground: Ground) -> @location(0) vec4<f32> {
    if ground.missing > 0.001 {
        discard;
    }
    return vec4(GROUND * lit(ground.normal), 1.0);
}

@fragment
fn fs_picture(ground: Ground) -> @location(0) vec4<f32> {
    // Before the discard, where every fragment still samples.
    let colour = textureSample(picture, smooth_sampler, drawing.within.xy + ground.uv * drawing.within.zw);
    if ground.missing > 0.001 {
        discard;
    }
    return vec4(colour.rgb * lit(ground.normal), colour.a * drawing.opacity);
}
