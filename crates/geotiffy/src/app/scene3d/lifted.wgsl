// Points, lines and polygons of the 3D view at their heights: triangles lit as the ground is, and pieces of lines and
// symbols of points that face the camera, as wide on the screen wherever they lie. Colours stay as the layer has them,
// as those of the pictures over the ground do.

// The first part of that of scene.wgsl.
struct Frame {
    view_projection: mat4x4<f32>,
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    light: vec4<f32>,
}

// One layer.
struct Lift {
    // From the place the camera looks at to the origin of the shapes, in the units of the map, and how many metres each of
    // those is long, across and up.
    shift: vec2<f32>,
    metres: vec2<f32>,
    // The height of that place, and how much heights are raised.
    base: f32,
    exaggeration: f32,
    // Of the layer, from 0 to 1.
    opacity: f32,
    // What points are drawn as: 0 a circle, 1 a square, 2 a triangle, 3 a diamond, 4 a cross.
    shape: u32,
    // Of the frame, in pixels.
    size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> lift: Lift;

// Where a corner lies around the place the camera looks at, in metres.
fn placed(at: vec3<f32>) -> vec3<f32> {
    return vec3((at.xy + lift.shift) * lift.metres, (at.z - lift.base) * lift.exaggeration);
}

// A little nearer than it is: depth falls with the distance, so this is as much nearer anywhere on the screen. A line
// along the edge of a roof is drawn over the roof.
fn nearer(position: vec4<f32>) -> vec4<f32> {
    return vec4(position.xy, position.z * 1.0005, position.w);
}

// Outside what is drawn, so that a triangle with all its corners there is not drawn.
const NOWHERE: vec4<f32> = vec4(0.0, 0.0, -1.0, 1.0);

// As in scene.wgsl: how much brighter or darker the light makes a colour.
fn lit(normal: vec3<f32>) -> f32 {
    if frame.light.w < 0.5 {
        return 1.0;
    }
    let towards = frame.light.xyz;
    let shade = max(dot(normalize(normal), towards), 0.0) / max(towards.z, 0.1);
    return clamp(mix(1.0, shade, 0.7), 0.3, 1.3);
}

struct Solid {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec3<f32>,
    @location(1) colour: vec4<f32>,
}

@vertex
fn vs_solid(@location(0) at: vec3<f32>, @location(1) colour: vec4<f32>) -> Solid {
    let place = placed(at);
    return Solid(frame.view_projection * vec4(place, 1.0), place, colour);
}

@fragment
fn fs_solid(solid: Solid) -> @location(0) vec4<f32> {
    // The side of the triangle that faces the camera, whichever way its corners go round.
    var normal = cross(dpdx(solid.place), dpdy(solid.place));
    if dot(normal, normal) < 1e-20 {
        normal = vec3(0.0, 0.0, 1.0);
    }
    if dot(normal, frame.forward.xyz) > 0.0 {
        normal = -normal;
    }
    return vec4(solid.colour.rgb * lit(normal), solid.colour.a * lift.opacity);
}

struct Flat {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    // Across a point, from -1 to 1 each way, with the top at 1.
    @location(1) within: vec2<f32>,
    // How wide the arms of a cross are, in that.
    @location(2) arm: f32,
}

// A piece of a line, as two triangles from one end to the other, half its width to each side of it and beyond each end,
// so that the pieces of a line meet at its corners.
@vertex
fn vs_piece(
    @builtin(vertex_index) index: u32,
    @location(0) first: vec3<f32>,
    @location(1) last: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) width: f32,
) -> Flat {
    var a = nearer(frame.view_projection * vec4(placed(first), 1.0));
    var b = nearer(frame.view_projection * vec4(placed(last), 1.0));
    var out: Flat;
    out.colour = vec4(colour.rgb, colour.a * lift.opacity);
    out.within = vec2(0.0);
    out.arm = 0.0;
    // Every point has its depth as z, the same before it is divided: nearer than that, it lies behind the camera.
    let near = frame.view_projection[3][2] * 0.5;
    if a.w < near && b.w < near {
        out.position = NOWHERE;
        return out;
    }
    // Cut where it passes behind the camera, so that no end is divided by a number near 0 below. The card cuts what it
    // draws there anyway.
    if a.w < near {
        a = mix(a, b, (near - a.w) / (b.w - a.w));
    }
    if b.w < near {
        b = mix(b, a, (near - b.w) / (a.w - b.w));
    }
    var ends = array(vec2(0.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(0.0, -1.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    let corner = ends[index];
    let half = lift.size * 0.5;
    var along = b.xy / b.w * half - a.xy / a.w * half;
    if dot(along, along) < 1e-12 {
        along = vec2(1.0, 0.0);
    }
    along = normalize(along);
    let across = vec2(-along.y, along.x);
    let offset = (across * corner.y + along * (corner.x * 2.0 - 1.0)) * width * 0.5;
    let end = select(a, b, corner.x > 0.5);
    out.position = vec4(end.xy + offset / half * end.w, end.zw);
    return out;
}

@fragment
fn fs_flat(flat: Flat) -> @location(0) vec4<f32> {
    return flat.colour;
}

// A point, as a square around it on the screen that its symbol is cut from.
@vertex
fn vs_point(
    @builtin(vertex_index) index: u32,
    @location(0) at: vec3<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) size: f32,
) -> Flat {
    var corners = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = corners[index];
    let middle = nearer(frame.view_projection * vec4(placed(at), 1.0));
    var out: Flat;
    out.colour = vec4(colour.rgb, colour.a * lift.opacity);
    out.within = corner;
    // As the 2D map draws the arms: a quarter of the size wide, and at least a pixel.
    out.arm = clamp(max(size / 4.0, 1.0) / max(size, 1e-6), 0.0, 1.0);
    if middle.w < frame.view_projection[3][2] * 0.5 {
        out.position = NOWHERE;
        return out;
    }
    let offset = corner * size * 0.5 / (lift.size * 0.5);
    out.position = vec4(middle.xy + offset * middle.w, middle.zw);
    return out;
}

@fragment
fn fs_point(flat: Flat) -> @location(0) vec4<f32> {
    let at = flat.within;
    var inside = true;
    switch lift.shape {
        case 0u: {
            inside = dot(at, at) <= 1.0;
        }
        case 2u: {
            // The point at the top, as on the 2D map.
            inside = at.y <= 1.0 - 2.0 * abs(at.x);
        }
        case 3u: {
            inside = abs(at.x) + abs(at.y) <= 1.0;
        }
        case 4u: {
            inside = abs(at.x) <= flat.arm || abs(at.y) <= flat.arm;
        }
        default: {}
    }
    if !inside {
        discard;
    }
    return flat.colour;
}
