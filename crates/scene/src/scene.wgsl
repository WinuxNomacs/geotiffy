// The 3D view: a background, and tiles of heights with the pictures of the layers of the 2D map laid over them, from the
// bottom up. Colours stay as the pictures have them, as egui's do, so that the 3D view shows the colours of the 2D map.

struct Frame {
    view_projection: mat4x4<f32>,
    // xyz: the camera's axes around the place it looks at. forward.w: the tangent of half the field of view;
    // right.w: width over height. up.w: half the width of the part of the whole picture in the target, from -1 to 1
    // across the whole picture.
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // xyz: towards the light. w: 1 when the surface is lit by it, 0 when colours are shown as they are.
    light: vec4<f32>,
    // What lies behind the ground. x: 0 the sky, 1 a floor of squares under the sky, 2 deep space, 3 one colour, 4 none.
    // y: the height of the floor, as those of the ground are drawn. zw: the middle of the part in the target.
    background: vec4<f32>,
    // The one colour, or that of the floor.
    paint: vec4<f32>,
    // The colours of the lines of the floor: those of the smaller squares, and of the larger ones.
    lines: vec4<f32>,
    strong: vec4<f32>,
    // xyz: the eye, in metres around the place the camera looks at. w: half the height of the part.
    eye: vec4<f32>,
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

const ZENITH: vec3<f32> = vec3(0.22, 0.40, 0.68);
const HORIZON: vec3<f32> = vec3(0.80, 0.86, 0.92);
const BELOW: vec3<f32> = vec3(0.52, 0.55, 0.58);
// Of deep space, as on the 2D map.
const SPACE: vec3<f32> = vec3(4.0, 5.0, 12.0) / 255.0;
// Squares of each side of a cube around the eye, each of which holds a star or none.
const STAR_CELLS: f32 = 40.0;

fn sky(towards: vec3<f32>) -> vec3<f32> {
    let rise = towards.z;
    if rise < 0.0 {
        return mix(HORIZON, BELOW, clamp(-rise * 6.0, 0.0, 1.0));
    }
    return mix(HORIZON, ZENITH, pow(clamp(rise, 0.0, 1.0), 0.55));
}

// From 1 on the lines between squares of a size to 0 between them, a pixel wide, and gone where the lines would crowd.
fn squares(place: vec2<f32>, size: f32) -> f32 {
    let at = place / size;
    let width = max(fwidth(at), vec2(1.0e-6));
    let off = abs(fract(at - 0.5) - 0.5) / width;
    let line = 1.0 - min(min(off.x, off.y), 1.0);
    return line * (1.0 - smoothstep(0.1, 0.35, max(width.x, width.y)));
}

// Four numbers from 0 to 1 that look random, the same each time for a square of a side of the cube.
fn random(cell: vec2<f32>, side: f32) -> vec4<f32> {
    var value = vec3<u32>(vec3<i32>(vec3(cell, side))) * 1664525u + 1013904223u;
    value.x += value.y * value.z;
    value.y += value.z * value.x;
    value.z += value.x * value.y;
    value ^= value >> vec3(16u);
    value.x += value.y * value.z;
    value.y += value.z * value.x;
    value.z += value.x * value.y;
    return vec4<f32>(vec4(value, value.x ^ (value.y >> 7u))) / 4294967296.0;
}

@fragment
fn fs_sky(whole: Whole) -> @location(0) vec4<f32> {
    let half = frame.forward.w;
    let at = frame.background.zw + whole.at * vec2(frame.up.w, frame.eye.w);
    let towards = normalize(frame.forward.xyz + at.x * half * frame.right.w * frame.right.xyz
        + at.y * half * frame.up.xyz);
    let kind = u32(frame.background.x + 0.5);
    if kind == 4u {
        return vec4(0.0);
    }

    // Everything that takes the change from pixel to pixel is worked out for every pixel, as derivatives need.
    // The floor: where the ray of this pixel meets it, with squares of a power of 10 that suits the height of the eye
    // above it, and the next smaller ones fading in as the eye comes down.
    let above = frame.eye.z - frame.background.y;
    let reach = max(above, 0.0) / max(-towards.z, 1.0e-6);
    let place = frame.eye.xy + towards.xy * reach;
    let level = log2(max(above, 1.0)) / log2(10.0) - 1.0;
    let larger = pow(10.0, floor(level) + 1.0);
    let small = squares(place, larger / 10.0) * (1.0 - fract(level));
    let large = squares(place, larger);
    var on_floor = mix(frame.paint.rgb, frame.lines.rgb, small);
    on_floor = mix(on_floor, frame.strong.rgb, large);
    // Towards the horizon it fades into the sky's.
    on_floor = mix(on_floor, HORIZON, 1.0 - smoothstep(0.0, 0.12, -towards.z));

    // Deep space: a star in some squares of a cube around the eye, and a faint band along a great circle.
    let size = abs(towards);
    let on_x = size.x >= size.y && size.x >= size.z;
    let on_y = !on_x && size.y >= size.z;
    let across = select(select(towards.xy / size.z, towards.xz / size.y, on_y), towards.yz / size.x, on_x);
    let along = select(select(towards.z, towards.y, on_y), towards.x, on_x);
    let side = select(select(4.0, 2.0, on_y), 0.0, on_x) + select(1.0, 0.0, along > 0.0);
    let cells = (across * 0.5 + 0.5) * STAR_CELLS;
    // How many squares a pixel is wide. Where two sides meet it is large, and no star is drawn.
    let pixel = max(fwidth(cells), vec2(1.0e-6));
    let chance = random(floor(cells), side);
    let band = 1.0 - smoothstep(0.0, 0.3, abs(dot(towards, normalize(vec3(0.35, -0.55, 0.76)))));
    let is_star = chance.x < 0.3 + 0.35 * band && max(pixel.x, pixel.y) < 0.5;
    let centre = 0.2 + 0.6 * chance.yz;
    let off_centre = length((fract(cells) - centre) / pixel);
    let radius = 0.7 + 1.3 * pow(chance.w, 8.0);
    let light = clamp(radius + 0.5 - off_centre, 0.0, 1.0) * (0.5 + 0.5 * pow(chance.w, 3.0));
    let tint = select(select(vec3(1.0), vec3(0.8, 0.88, 1.0), chance.y < 0.33), vec3(1.0, 0.9, 0.8), chance.z < 0.33);
    var space = SPACE + band * vec3(0.06, 0.065, 0.09);
    space = select(space, max(space, tint * light), is_star);

    var colour = sky(towards);
    switch kind {
        case 1u: {
            if towards.z < 0.0 && above > 0.0 {
                colour = on_floor;
            }
        }
        case 2u: {
            colour = space;
        }
        case 3u: {
            colour = frame.paint.rgb;
        }
        default: {}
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
