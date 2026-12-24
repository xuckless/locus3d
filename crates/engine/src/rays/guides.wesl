// What DLSS wants to know of each pixel to make a clear picture of the light that rays brought.

import bevy_pbr::deferred::types::unpack_24bit_normal;
import bevy_pbr::render::pbr_functions::{calculate_diffuse_color, calculate_F0};
import bevy_pbr::render::pbr_lighting::F_AB;
import bevy_render::utils::octahedral_decode;
import bevy_render::view::View;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var depths: texture_depth_2d;
@group(0) @binding(2) var looks: texture_2d<u32>;
@group(0) @binding(3) var motions: texture_2d<f32>;
@group(0) @binding(4) var diffuse: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(5) var mirrored: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(6) var normals: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var depth_out: texture_storage_2d<r32float, write>;
@group(0) @binding(8) var mirrored_motions: texture_storage_2d<rg16float, write>;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = view.main_pass_viewport.zw;
    if any(vec2<f32>(id.xy) >= size) {
        return;
    }
    let depth = textureLoad(depths, id.xy, 0);
    // That of the surface: what is in a mirror moves otherwise, which is not told.
    textureStore(mirrored_motions, id.xy, textureLoad(motions, id.xy, 0));
    textureStore(depth_out, id.xy, vec4(depth));
    if depth == 0.0 {
        textureStore(diffuse, id.xy, vec4(0.0));
        textureStore(mirrored, id.xy, vec4(0.5));
        textureStore(normals, id.xy, vec4(0.0, 0.0, 1.0, 0.0));
        return;
    }
    let look = textureLoad(looks, id.xy, 0);
    let painted = unpack4x8unorm(look.r);
    let more = unpack4x8unorm(look.b);
    let base = pow(painted.rgb, vec3(2.2));
    let normal = octahedral_decode(unpack_24bit_normal(look.a));
    let flat = (vec2<f32>(id.xy) + 0.5) / size * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let at = view.world_from_clip * vec4(flat, depth, 1.0);
    let to_eye = normalize(view.world_position - at.xyz / at.w);
    let share = F_AB(painted.a, max(dot(normal, to_eye), 0.0001));
    let F0 = calculate_F0(base, more.g, vec3(more.r));
    textureStore(diffuse, id.xy, vec4(calculate_diffuse_color(base, more.g, 0.0, 0.0), 0.0));
    textureStore(mirrored, id.xy, vec4(F0 * share.x + share.y, 0.0));
    textureStore(normals, id.xy, vec4(normal, painted.a));
}
