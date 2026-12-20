// The 3D view: a sky behind, and tiles of heights with the pictures of the 2D map laid over them. Colours stay as the
// pictures have them, as egui's do, so that the 3D view shows the colours of the 2D map.

struct Frame {
    view_projection: mat4x4<f32>,
    // xyz: the camera's axes around the place it looks at. forward.w: the tangent of half the field of view;
    // right.w: width over height.
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // Towards the light.
    light: vec4<f32>,
}

struct Tile {
    // The north-west corner, and the width and height, in metres around the place the camera looks at.
    corner: vec2<f32>,
    size: vec2<f32>,
    // The height of that place, and how much heights are raised.
    base: f32,
    exaggeration: f32,
    // How far the edges hang down, in metres, over the cracks between tiles.
    skirt: f32,
    cells: u32,
}

// Below this, a height is missing.
const MISSING: f32 = -1.0e37;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(0) var heights: texture_2d<f32>;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(2) @binding(0) var<uniform> tile: Tile;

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
    @builtin(position) position: vec4<f32>,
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
    let cells = i32(tile.cells);
    let side = tile.cells + 3u;
    let a = i32(index % side);
    let b = i32(index / side);
    // The outer ring repeats the edge, lowered by the skirt.
    let column = clamp(a - 1, 0, cells);
    let row = clamp(b - 1, 0, cells);
    let is_skirt = a == 0 || b == 0 || a == cells + 2 || b == cells + 2;
    let uv = vec2(f32(column), f32(row)) / f32(cells);
    let here = height(column + 1, row + 1);
    let is_missing = here < MISSING;
    let level = select(here, tile.base, is_missing);
    let west = or_here(height(column, row + 1), level);
    let east = or_here(height(column + 2, row + 1), level);
    let north = or_here(height(column + 1, row), level);
    let south = or_here(height(column + 1, row + 2), level);
    let cell = tile.size / f32(cells);
    let slope = vec2((east - west) / (2.0 * cell.x), (north - south) / (2.0 * cell.y)) * tile.exaggeration;
    let up = (level - tile.base) * tile.exaggeration - select(0.0, tile.skirt, is_skirt);
    let place = vec3(tile.corner.x + uv.x * tile.size.x, tile.corner.y - uv.y * tile.size.y, up);
    var ground: Ground;
    ground.position = frame.view_projection * vec4(place, 1.0);
    ground.uv = uv;
    ground.normal = vec3(-slope.x, -slope.y, 1.0);
    ground.missing = select(0.0, 1.0, is_missing);
    return ground;
}

@fragment
fn fs_ground(ground: Ground) -> @location(0) vec4<f32> {
    let colour = textureSample(picture, smooth_sampler, ground.uv);
    if ground.missing > 0.001 || colour.a < 0.5 {
        discard;
    }
    let lit = 0.6 + 0.4 * max(dot(normalize(ground.normal), frame.light.xyz), 0.0);
    return vec4(colour.rgb * lit, 1.0);
}
