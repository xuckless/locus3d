// Makes a picture large that was drawn into the corner of its texture, along its edges and not across them. This is EASU of
// AMD's FidelityFX Super Resolution 1.0, copyright 2021 Advanced Micro Devices, Inc., MIT (THIRD_PARTY_NOTICES.md). Its
// other half, RCAS, is Bevy's ContrastAdaptiveSharpening.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Enlarged {
    share: f32,
}

@group(0) @binding(0) var drawn: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var<uniform> enlarged: Enlarged;

// The pixels that count, around the place between (0, 0) and (1, 1).
const TAPS = array(
    vec2(0, -1), vec2(1, -1),
    vec2(-1, 0), vec2(0, 0), vec2(1, 0), vec2(2, 0),
    vec2(-1, 1), vec2(0, 1), vec2(1, 1), vec2(2, 1),
    vec2(0, 2), vec2(1, 2),
);
// For each of the four nearest, itself and what is above, left, right and below, as places in TAPS.
const CROSSES = array(
    array(3, 0, 2, 4, 7),
    array(4, 1, 3, 5, 8),
    array(7, 3, 6, 8, 10),
    array(8, 4, 7, 9, 11),
);

// How much it goes one way from `before` over `here` to `after`: 1 at an edge, 0 where it turns around.
fn is_edge(before: f32, here: f32, after: f32) -> f32 {
    let steps = max(abs(after - here), abs(here - before));
    let share = saturate(abs(after - before) / max(steps, 0.00001));
    return share * share;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // As `shrink` has it.
    let size = max(round(vec2<f32>(textureDimensions(drawn)) * enlarged.share), vec2(1.0));
    let exact = in.uv * size - 0.5;
    let corner = floor(exact);
    let part = exact - corner;

    // At the right and below, smoothing over time mixes in what lies beside the picture.
    let last = max(size - 2.0, vec2(0.0));

    var colors: array<vec4<f32>, 12>;
    var lights: array<f32, 12>;
    for (var i = 0; i < 12; i++) {
        let at = clamp(corner + vec2<f32>(TAPS[i]), vec2(0.0), last);
        let seen = max(textureLoad(drawn, vec2<i32>(at), 0), vec4(0.0));
        // As bright as a screen shows it, else one bright pixel would outweigh all beside it.
        colors[i] = vec4(sqrt(seen.rgb / (1.0 + max(seen.r, max(seen.g, seen.b)))), saturate(seen.a));
        lights[i] = colors[i].g + 0.5 * (colors[i].r + colors[i].b);
    }

    // Which way the picture changes here, and how much like an edge.
    var way = vec2(0.0);
    var edge = 0.0;
    for (var i = 0; i < 4; i++) {
        let by = vec2(f32(i & 1), f32(i >> 1u));
        let shares = mix(1.0 - part, part, by);
        let share = shares.x * shares.y;
        let cross = CROSSES[i];
        let here = lights[cross[0]];
        let above = lights[cross[1]];
        let left = lights[cross[2]];
        let right = lights[cross[3]];
        let below = lights[cross[4]];
        way += vec2(right - left, below - above) * share;
        edge += (is_edge(left, here, right) + is_edge(above, here, below)) * share;
    }
    let long = dot(way, way);
    way = select(way * inverseSqrt(max(long, 0.00001)), vec2(1.0, 0.0), long < 1.0 / 32768.0);
    edge = edge * edge * 0.25;
    // The filter is long along the edge and narrow across it.
    let slanted = dot(way, way) / max(abs(way.x), abs(way.y));
    let stretch = vec2(1.0 + (slanted - 1.0) * edge, 1.0 - 0.5 * edge);
    let lobe = 0.5 - 0.29 * edge;

    var sum = vec4(0.0);
    var all = 0.0;
    for (var i = 0; i < 12; i++) {
        let off = vec2<f32>(TAPS[i]) - part;
        let turned = vec2(dot(off, way), dot(off, vec2(-way.y, way.x))) * stretch;
        let far = min(dot(turned, turned), 1.0 / lobe);
        let inner = 0.4 * far - 1.0;
        let outer = lobe * far - 1.0;
        let weight = (1.5625 * inner * inner - 0.5625) * outer * outer;
        sum += colors[i] * weight;
        all += weight;
    }
    // Not beyond the four nearest: the curve overshoots at edges.
    let least = min(min(colors[3], colors[4]), min(colors[7], colors[8]));
    let most = max(max(colors[3], colors[4]), max(colors[7], colors[8]));
    let color = clamp(sum / all, least, most);
    let light = color.rgb * color.rgb;
    return vec4(light / max(1.0 - max(light.r, max(light.g, light.b)), 0.0001), color.a);
}
