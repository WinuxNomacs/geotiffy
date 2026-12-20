// Shows what the 3D view drew in its panel of the window.

@group(0) @binding(0) var drawn: texture_2d<f32>;
@group(0) @binding(1) var drawn_sampler: sampler;

struct Whole {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
}

@vertex
fn vs_whole(@builtin(vertex_index) index: u32) -> Whole {
    let at = vec2(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    return Whole(vec4(at, 0.0, 1.0), at);
}

@fragment
fn fs_show(whole: Whole) -> @location(0) vec4<f32> {
    let uv = vec2(whole.at.x * 0.5 + 0.5, 0.5 - whole.at.y * 0.5);
    return textureSample(drawn, drawn_sampler, uv);
}
