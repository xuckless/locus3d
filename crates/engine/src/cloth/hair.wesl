// The light on a strand of hair: along it, as a thread shines, twice, after Kajiya and Kay (1989) with the shifted second
// highlight of Marschner and others (2003); and some that comes through from behind.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, lights},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    shadows::fetch_directional_shadow,
};
import bevy_render::maths::PI;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> shine: f32;

// How the light runs along a thread that is turned a little toward its root or its end.
fn along(thread: vec3<f32>, normal: vec3<f32>, middle: vec3<f32>, turn: f32, sharp: f32) -> f32 {
    let part = dot(normalize(thread + normal * turn), middle);
    let across = sqrt(max(1.0 - part * part, 0.0));
    return smoothstep(-1.0, 0.0, part) * pow(across, sharp);
}

// How far toward the light it looks for more hair, in metres.
const DEPTHS = vec3(0.012, 0.03, 0.06);

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, true);
    // A ribbon has no back: its corners say how it is round.
    let normal = normalize(in.world_normal);
    pbr.world_normal = normal;
    pbr.N = normal;
    // Light gets through the topmost strands, so that each is not in the full shadow of the next.
    pbr.world_position += vec4(normal * 0.012, 0.0);
    var color = apply_pbr_lighting(pbr);
    let thread = normalize(in.world_tangent.xyz);
    let view_z = dot(vec4<f32>(
        view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z,
    ), in.world_position);
    let own = pbr.material.base_color.rgb;
    for (var index = 0u; index < lights.n_directional_lights; index++) {
        let light = &lights.directional_lights[index];
        let to_light = (*light).direction_to_light.xyz;
        var shadow = 1.0;
        var hard = 1.0;
        if ((*light).flags & 1u) != 0u {
            // Through a little hair more light gets than through much.
            hard = fetch_directional_shadow(index, pbr.world_position, normal, view_z, in.position.xy);
            shadow = hard;
            for (var step = 0u; step < 3u; step++) {
                let nearer = pbr.world_position + vec4(to_light * DEPTHS[step], 0.0);
                shadow += fetch_directional_shadow(index, nearer, normal, view_z, in.position.xy);
            }
            shadow /= 4.0;
        }
        let middle = normalize(to_light + pbr.V);
        let first = along(thread, normal, middle, -0.12, 90.0) * 0.06;
        let second = along(thread, normal, middle, 0.16, 18.0) * 0.35;
        let through = pow(max(dot(-to_light, pbr.V), 0.0), 6.0) * 0.5;
        // The light that is there already has the one hard shadow.
        let softer = own * max(dot(normal, to_light), 0.0) * (shadow - hard) / PI;
        let light_on_it = (vec3(first) + own * (second + through)) * shine * shadow + softer;
        color += vec4(light_on_it * (*light).color.rgb * view.exposure, 0.0);
    }
    color = max(color, vec4(0.0));
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
