// Draws a terrain: tiles of a flat grid that take their heights from a picture, and up to four surfaces mixed on them.
//
// A tile far away has fewer squares. Before it changes to them, its corners slide to where they are on the wider grid,
// each by its own distance to the camera, so that tiles always meet without a gap: at the distance at which any tile can
// change, all corners have arrived (`ranges` in terrain.rs). Continuous distance-dependent level of detail, after Strugar.

import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput};
@else
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

// Drawn with `rays`, it only says what it is, and the light comes later.
@if(PREPASS_PIPELINE && DEFERRED_PREPASS)
import bevy_pbr::{deferred::functions::deferred_output, prepass::io::FragmentOutput};

@if(!PREPASS_PIPELINE || DEFERRED_PREPASS)
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;

struct Ground {
    // Colour, and what the roughness is multiplied by.
    tints: array<vec4<f32>, 4>,
    // Where in its pictures a tile of a land begins, along X and Z: as they are, and as the large ones over them.
    starts: array<vec4<f32>, 4>,
    // Metres that a picture covers.
    tiles: vec4<f32>,
    // Of the whole, in metres.
    size: vec2<f32>,
    // Squares to a side, of the whole and of a tile.
    cells: u32,
    cells_of_tile: u32,
    // The nearest tiles change at this distance, those of each following level at twice that of the one before.
    reach: f32,
    // How far a corner can be from the middle of its tile.
    room: f32,
    levels: u32,
    layers: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ground: Ground;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var heights: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var slopes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var slopes_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var weights: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var weights_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var colors: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var colors_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var normals: texture_2d_array<f32>;

fn height_at(at: vec2<i32>) -> f32 {
    return textureLoad(heights, clamp(at, vec2(0), vec2(i32(ground.cells))), 0).r;
}

fn in_world(world_from_local: mat4x4<f32>, place: vec2<f32>, height: f32) -> vec4<f32> {
    let flat_place = (place / f32(ground.cells) - 0.5) * ground.size;
    return mesh_functions::mesh_position_local_to_world(
        world_from_local, vec4(flat_place.x, height, flat_place.y, 1.0));
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let tag = mesh_functions::get_tag(in.instance_index);
    let tile = vec2(i32(tag & 0xffu), i32((tag >> 8u) & 0xffu));
    let level = tag >> 16u;
    let step = i32(1u << level);
    let at = tile * i32(ground.cells_of_tile) + vec2<i32>(in.position.xz);

    var place = vec2<f32>(at);
    var height = height_at(at);
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    let seen = in_world(world_from_local, place, height);

    // Light measures from the camera too, or the ground that throws a shadow would lie above the ground that is seen. The
    // sun is told where that is in place of colours, which it has no use for (`sun.rs`).
    let sun = view.color_grading;
    let eye = select(view.lod_view_world_position, sun.saturation, sun.gamma.x < 0.0);
    if level + 1u < ground.levels {
        let end = ground.reach * f32(step) - ground.room;
        let start = select(0.5 * ground.reach * f32(step) + ground.room, end * 0.5, level == 0u);
        let part = saturate((distance(eye, seen.xyz) - start) / (end - start));
        // Corners that the wider grid has not go all the way to one that it has. In the middle of its edges they would, by
        // rounding, leave holes of a pixel.
        let goal = at - ((at / step) & vec2(1)) * step;
        let goal_height = height_at(goal);
        // Not left to `mix`: it must be the same number to the last digit.
        let has_arrived = part >= 1.0;
        place = select(mix(place, vec2<f32>(goal), part), vec2<f32>(goal), has_arrived);
        height = select(mix(height, goal_height, part), goal_height, has_arrived);
    }

    out.world_position = in_world(world_from_local, place, height);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.uv = place / f32(ground.cells);

    let rise = textureSampleLevel(slopes, slopes_sampler, (place + 0.5) / f32(ground.cells + 1u), f32(level)).xy;
    let normal = mesh_functions::mesh_normal_local_to_world(
        normalize(vec3(-rise.x, 1.0, -rise.y)), in.instance_index);
@if(!PREPASS_PIPELINE)
    out.world_normal = normal;
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = normal;
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
    return out;
}

@if(!PREPASS_PIPELINE || DEFERRED_PREPASS)
struct Look {
    color: vec3<f32>,
    roughness: f32,
    normal: vec3<f32>,
    // How much of the light from all sides gets there.
    open: f32,
}

// A surface's pictures laid on from one side. `up` and `right` are where theirs point.
@if(!PREPASS_PIPELINE || DEFERRED_PREPASS)
fn side(
    layer: u32, at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, far: f32,
    right: vec3<f32>, up: vec3<f32>, normal: vec3<f32>, start: vec2<f32>, wide_start: vec2<f32>,
) -> Look {
    let own = at + start;
    let near_color = textureSampleGrad(colors, colors_sampler, own, layer, dx, dy);
    // From afar one sees that a picture repeats. A larger one of the same over it hides that.
    let turned = vec2(at.y, -at.x) * 0.137 + wide_start;
    let wide = textureSampleGrad(colors, colors_sampler, turned, layer, dx * 0.137, dy * 0.137);
    let color = mix(near_color, wide, far * 0.5);
    let read = textureSampleGrad(normals, colors_sampler, own, layer, dx, dy);
    let bent = read.xyz * 2.0 - 1.0;
    var look: Look;
    look.color = color.rgb;
    look.roughness = color.a;
    look.open = read.a;
    look.normal = right * bent.x + up * bent.y + normal * bent.z;
    return look;
}

@if(!PREPASS_PIPELINE || DEFERRED_PREPASS)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let texel = (in.uv * f32(ground.cells) + 0.5) / f32(ground.cells + 1u);
    let rise = textureSample(slopes, slopes_sampler, texel).xy;
    let normal = normalize(vec3(-rise.x, 1.0, -rise.y));
    let flat_place = (in.uv - 0.5) * ground.size;
    let place = vec3(flat_place.x, in.world_position.y, flat_place.y);
    let dx = dpdx(place);
    let dy = dpdy(place);
    let far = smoothstep(15.0, 150.0, distance(view.world_position, in.world_position.xyz));

    // How much is seen from above and from the sides. Only what is steep is laid on from the sides.
    var sides = pow(abs(normal), vec3(6.0));
    sides = max(sides / (sides.x + sides.y + sides.z) - 0.02, vec3(0.0));
    sides /= sides.x + sides.y + sides.z;

    // As heights, the first and the last lie on the border, where the tile beside has the same.
    let count = vec2<f32>(textureDimensions(weights));
    var parts = textureSample(weights, weights_sampler, (in.uv * (count - 1.0) + 0.5) / count);
    var color = vec3(0.0);
    var roughness = 0.0;
    var bent = vec3(0.0);
    var open = 0.0;
    var all = 0.0;
    for (var layer = 0u; layer < ground.layers; layer++) {
        let part = parts[layer];
        if part < 0.004 {
            continue;
        }
        let scale = 1.0 / ground.tiles[layer];
        let start = ground.starts[layer];
        var look: Look;
        if sides.y > 0.0 {
            let above = side(layer, place.xz * scale, dx.xz * scale, dy.xz * scale, far,
                vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, -1.0), normal,
                start.xy, vec2(start.w, -start.z));
            look.color += above.color * sides.y;
            look.roughness += above.roughness * sides.y;
            look.open += above.open * sides.y;
            look.normal += above.normal * sides.y;
        }
        if sides.x > 0.0 {
            let flip = vec2(scale, -scale);
            let beside = side(layer, place.zy * flip, dx.zy * flip, dy.zy * flip, far,
                vec3(0.0, 0.0, 1.0), vec3(0.0, 1.0, 0.0), normal,
                vec2(start.y, 0.0), vec2(0.0, -start.w));
            look.color += beside.color * sides.x;
            look.roughness += beside.roughness * sides.x;
            look.open += beside.open * sides.x;
            look.normal += beside.normal * sides.x;
        }
        if sides.z > 0.0 {
            let flip = vec2(scale, -scale);
            let ahead = side(layer, place.xy * flip, dx.xy * flip, dy.xy * flip, far,
                vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), normal,
                vec2(start.x, 0.0), vec2(0.0, -start.z));
            look.color += ahead.color * sides.z;
            look.roughness += ahead.roughness * sides.z;
            look.open += ahead.open * sides.z;
            look.normal += ahead.normal * sides.z;
        }
        let tint = ground.tints[layer];
        color += look.color * tint.rgb * part;
        roughness += look.roughness * tint.a * part;
        bent += look.normal * part;
        open += look.open * part;
        all += part;
    }
    all = max(all, 0.0001);

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(color / all, 1.0);
    pbr.material.perceptual_roughness = clamp(roughness / all, 0.05, 1.0);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(open / all));
    pbr.world_normal = mesh_functions::mesh_normal_local_to_world(normal, in.instance_index);
    pbr.N = mesh_functions::mesh_normal_local_to_world(normalize(bent / all), in.instance_index);

    @if(PREPASS_PIPELINE) {
        return deferred_output(in, pbr);
    } @else {
        var out: FragmentOutput;
        out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
        return out;
    }
}
