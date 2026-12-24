// What light gets to each cell of the boxes around effects, and how much haze is before it. The lights are gone through as in
// volumetric_fog.wesl and pbr_lighting.wesl of bevy_pbr 0.20.1, MIT or Apache-2.0.

import bevy_pbr::render::{
    clustered_forward as clustering,
    mesh_view_bindings::{clustered_lights, lights, view},
    mesh_view_types::{
        DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
        POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
        POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE,
    },
    pbr_lighting as lighting,
    shadows,
    view_transformations::{ndc_to_uv, position_world_to_clip, position_world_to_view},
};

@if(DISTANCE_FOG) import bevy_pbr::render::{mesh_view_bindings::fog, pbr_functions::apply_fog};
@if(ATMOSPHERE) import bevy_pbr::render::mesh_view_bindings::atmosphere;
@if(ATMOSPHERE) import bevy_pbr::atmosphere::functions::{calculate_visible_sun_ratio, clamp_to_surface};

const CELLS = 12u;
const ACROSS = 4u;

struct Room {
    from: vec3<f32>,
    cell: f32,
    tile: vec2<u32>,
}

@group(2) @binding(0) var<uniform> rooms: array<Room, 256>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) room: u32,
}

@vertex
fn vertex(@builtin(vertex_index) corner: u32, @builtin(instance_index) room: u32) -> Corner {
    let tile = vec2<f32>(vec2(CELLS * ACROSS, CELLS * CELLS / ACROSS));
    let part = vec2<f32>(vec2(0x32u >> corner, 0x2cu >> corner) & vec2(1u));
    // Sixteen tiles to a side.
    let uv = (vec2<f32>(rooms[room].tile) + part * tile) / (tile * 16.0);
    return Corner(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), room);
}

struct Told {
    /// On something white there, from all sides, as the camera takes it in; and how much is seen through the haze.
    @location(0) light: vec4<f32>,
    /// From where it comes: the longer, the more from one side.
    @location(1) lean: vec4<f32>,
    @location(2) haze: vec4<f32>,
}

@fragment
fn fragment(in: Corner) -> Told {
    let room = rooms[in.room];
    let texel = vec2<u32>(in.position.xy) - room.tile;
    let layer = texel / CELLS;
    let cell = vec3(texel % CELLS, layer.y * ACROSS + layer.x);
    let at = room.from + (vec3<f32>(cell) + 0.5) * room.cell;
    let place = vec4(at, 1.0);

    // Where the picture has it. Beside the picture the lights at its edge are as good as any.
    let clip = position_world_to_clip(at);
    let seen = clamp(clip.xy / max(clip.w, 0.0001), vec2(-1.0), vec2(1.0));
    let pixel = ndc_to_uv(seen) * view.viewport.zw + view.viewport.xy;
    let away = min(position_world_to_view(at).z, -0.01);

    var sum = vec3(0.0);
    var lean = vec3(0.0);
    let grey = vec3(0.2126, 0.7152, 0.0722);
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let sun = &lights.directional_lights[i];
        let towards = (*sun).direction_to_light.xyz;
        var light = (*sun).color.rgb;
        if ((*sun).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            light *= shadows::fetch_directional_shadow(i, place, towards, away, pixel);
        }
        @if(ATMOSPHERE) {
            let up = clamp_to_surface(atmosphere, (atmosphere.world_to_atmosphere * place).xyz);
            let height = dot(towards, normalize(up));
            light *= lighting::sample_transmittance_lut(length(up), height)
                * calculate_visible_sun_ratio(atmosphere, length(up), height, (*sun).sun_disk_angular_size);
        }
        sum += light;
        lean += towards * dot(light, grey);
    }
    let cluster = clustering::view_fragment_cluster_index(pixel, away, view.clip_from_view[3].w == 1.0);
    let ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    for (var i = ranges.first_point_light_index_offset; i < ranges.first_rect_light_index_offset; i++) {
        let id = clustering::get_clusterable_object_id(i);
        let lamp = &clustered_lights.data[id];
        let to_lamp = (*lamp).position_radius.xyz - at;
        let far = dot(to_lamp, to_lamp);
        // No nearer than a cell knows, or one that has a lamp in it would be all white.
        let near = 0.25 * room.cell * room.cell;
        let towards = to_lamp / sqrt(max(far, 0.0001));
        var light = (*lamp).color_inverse_square_range.rgb
            * lighting::getDistanceAttenuation(max(far, near), (*lamp).color_inverse_square_range.w);
        let has_shadows = ((*lamp).flags & POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u;
        if i < ranges.first_spot_light_index_offset {
            if has_shadows {
                light *= shadows::fetch_point_shadow(id, place, towards, pixel);
            }
        } else {
            let about = (*lamp).light_custom_data;
            var along = vec3(about.x, sqrt(max(0.0, 1.0 - dot(about.xy, about.xy))), about.y);
            if ((*lamp).flags & POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE) != 0u {
                along.y = -along.y;
            }
            let inside = saturate(dot(-along, towards) * about.z + about.w);
            light *= inside * inside;
            if has_shadows {
                light *= shadows::fetch_spot_shadow(id, place, towards, (*lamp).shadow_map_near_z, pixel);
            }
        }
        sum += light;
        lean += towards * dot(light, grey);
    }

    var told: Told;
    told.light = vec4(sum * view.exposure / 3.14159265, 1.0);
    told.lean = vec4(lean / max(dot(sum, grey), 0.000001), 0.0);
    told.haze = vec4(0.0);
    @if(DISTANCE_FOG) {
        // What it makes of black and of white says all of it.
        let black = apply_fog(fog, vec4(0.0, 0.0, 0.0, 1.0), at, view.world_position.xyz, pixel);
        let white = apply_fog(fog, vec4(1.0), at, view.world_position.xyz, pixel);
        told.haze = vec4(black.rgb, 0.0);
        told.light.a = saturate(white.g - black.g);
    }
    return told;
}
