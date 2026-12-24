// Puts the light on what was drawn: lamps and sun as Bevy does it, and in place of its light from all sides what the rays
// brought. After deferred_lighting.wesl and environment_map.wesl of bevy_pbr 0.20.1, MIT or Apache-2.0.

import bevy_pbr::deferred::functions::pbr_input_from_deferred_gbuffer;
import bevy_pbr::prepass::utils as prepass_utils;
import bevy_pbr::render::{
    mesh_view_bindings::{deferred_prepass_texture, view},
    pbr_functions,
    pbr_lighting as lighting,
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
};

@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::render::mesh_view_bindings::screen_space_ambient_occlusion_texture;
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::ssao::utils::ssao_multibounce;

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(3) @binding(0) var sides: texture_2d<f32>;
@group(3) @binding(1) var mirrored: texture_2d<f32>;
@group(3) @binding(2) var ground: texture_2d<f32>;

struct Bounced {
    side: vec3<f32>,
    mirror: vec3<f32>,
}

// From the pixels around that rays went out from, those that are of the same surface.
fn bounced(pixel: vec2<f32>, normal: vec3<f32>, away: f32) -> Bounced {
    let exact = (pixel - 0.5) / round(view.main_pass_viewport.zw / vec2<f32>(textureDimensions(sides)));
    let corner = floor(exact);
    let part = exact - corner;
    let last = vec2<i32>(textureDimensions(sides)) - 1;
    var sum = Bounced(vec3(0.0), vec3(0.0));
    var all = 0.0;
    for (var i = 0; i < 4; i++) {
        let by = vec2(i & 1, i >> 1u);
        let at = min(vec2<i32>(corner) + by, last);
        let there = textureLoad(ground, at, 0);
        let share = mix(1.0 - part, part, vec2<f32>(by)) + 0.01;
        let same = pow(max(dot(there.xyz, normal), 0.0), 8.0) * exp(-abs(there.w - away) / (away * 0.01 + 0.005));
        // If none is, still the nearest.
        let weight = share.x * share.y * (same + 0.00001) * f32(there.w > 0.0);
        sum.side += textureLoad(sides, at, 0).rgb * weight;
        sum.mirror += textureLoad(mirrored, at, 0).rgb * weight;
        all += weight;
    }
    all = max(all, 0.0000001);
    return Bounced(sum.side / all, sum.mirror / all);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var frag_coord = vec4(in.position.xy, 0.0, 0.0);
    let look = textureLoad(deferred_prepass_texture, vec2<i32>(frag_coord.xy), 0);
    frag_coord.z = prepass_utils::prepass_depth(in.position, 0u);
    // Bevy works out the place and the lamps from where the pixel is in the whole picture, and this can be a smaller one.
    let whole = vec4((frag_coord.xy - view.viewport.xy) * view.viewport.zw / view.main_pass_viewport.zw + view.viewport.xy, frag_coord.zw);
    var pbr = pbr_input_from_deferred_gbuffer(whole, look);
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u {
        return pbr_functions::main_pass_post_lighting_processing(pbr, pbr.material.base_color);
    }
    // Figures are met by no ray, and what is small not by enough of them: the picture itself still darkens corners.
    @if(SCREEN_SPACE_AMBIENT_OCCLUSION) {
        let ssao = textureLoad(screen_space_ambient_occlusion_texture, vec2<i32>(in.position.xy - view.viewport.xy), 0i).r;
        pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, ssao_multibounce(ssao, pbr.material.base_color.rgb));
    }
    var color = pbr_functions::apply_pbr_lighting(pbr);

    let light = bounced(in.position.xy, pbr.N, distance(pbr.world_position.xyz, view.world_position));
    let base = pbr.material.base_color.rgb;
    let diffuse = pbr_functions::calculate_diffuse_color(base, pbr.material.metallic, 0.0, 0.0);
    let F0 = pbr_functions::calculate_F0(base, pbr.material.metallic, pbr.material.reflectance);
    let F_ab = lighting::F_AB(pbr.material.perceptual_roughness, max(dot(pbr.N, pbr.V), 0.0001));
    // Fdez-Agüera (2019), as Bevy has it for the light of the sky.
    let once = F0 * F_ab.x + F_ab.y;
    let rest = 1.0 - (F_ab.x + F_ab.y);
    let mean = F0 + (1.0 - F0) / 21.0;
    let more = once * mean / (1.0 - rest * mean) * rest;
    let sent = (more + diffuse * (1.0 - once - more)) * light.side + once * light.mirror;
    color = vec4(color.rgb + sent * pbr.diffuse_occlusion, color.a);
    return pbr_functions::main_pass_post_lighting_processing(pbr, color);
}
