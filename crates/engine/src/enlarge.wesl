// Makes a picture large that was drawn into the corner of its texture: Catmull and Rom's curve through the pixels around.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Enlarged {
    share: f32,
}

@group(0) @binding(0) var drawn: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var<uniform> enlarged: Enlarged;

fn weights(part: vec2<f32>) -> array<vec2<f32>, 4> {
    let square = part * part;
    let cube = square * part;
    return array(
        -0.5 * cube + square - 0.5 * part,
        1.5 * cube - 2.5 * square + 1.0,
        -1.5 * cube + 2.0 * square + 0.5 * part,
        0.5 * cube - 0.5 * square,
    );
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // As `shrink` has it.
    let size = max(round(vec2<f32>(textureDimensions(drawn)) * enlarged.share), vec2(1.0));
    let exact = in.uv * size - 0.5;
    let corner = floor(exact);
    var weight = weights(exact - corner);
    var sum = vec4(0.0);
    var least = vec4(1.0);
    var most = vec4(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let at = clamp(corner + vec2(f32(x), f32(y)) - 1.0, vec2(0.0), size - 1.0);
            let seen = max(textureLoad(drawn, vec2<i32>(at), 0), vec4(0.0));
            // As bright as a screen shows it, else one bright pixel would outweigh all beside it.
            let color = vec4(seen.rgb / (1.0 + max(seen.r, max(seen.g, seen.b))), saturate(seen.a));
            sum += color * weight[x].x * weight[y].y;
            if x == 1 || x == 2 {
                if y == 1 || y == 2 {
                    least = min(least, color);
                    most = max(most, color);
                }
            }
        }
    }
    // Not beyond the four nearest: the curve overshoots at edges.
    let color = clamp(sum, least, most);
    return vec4(color.rgb / max(1.0 - max(color.r, max(color.g, color.b)), 0.0001), color.a);
}
