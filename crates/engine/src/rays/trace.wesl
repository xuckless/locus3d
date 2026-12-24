// From every pixel or every second one both ways, by how large its pictures are: what light comes to it from a random side, and what it mirrors if it is smooth.
// `rays.rs` says what is there to be met.

import bevy_pbr::deferred::types::unpack_24bit_normal;
import bevy_pbr::render::utils::{rand_f, sample_cosine_hemisphere};
import bevy_render::maths::{PI, orthonormalize};
import bevy_render::utils::octahedral_decode;
import bevy_render::view::View;
import bevy_solari::scene::bindings::{directional_lights, light_sources, resolve_ray_hit_full, ResolvedRayHitFull, trace_ray, LIGHT_SOURCE_KIND_DIRECTIONAL, RAY_T_MAX, RAY_T_MIN};
import bevy_solari::scene::sampling::{sample_environment_map_light, sample_ggx_vndf};

enable wgpu_ray_query;

struct Lamp {
    place: vec3<f32>,
    range: f32,
    color: vec3<f32>,
    inner: f32,
    towards: vec3<f32>,
    outer: f32,
}

struct Numbers {
    frame: u32,
    lamps: u32,
    all: array<Lamp, 64>,
}

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<uniform> numbers: Numbers;
@group(1) @binding(2) var depths: texture_depth_2d;
@group(1) @binding(3) var looks: texture_2d<u32>;
@group(1) @binding(4) var sides: texture_storage_2d<rgba16float, write>;
@group(1) @binding(5) var mirrored: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6) var ground: texture_storage_2d<rgba16float, write>;

// How often light goes on from what it meets.
const BOUNCES = 3u;
// Rougher than this, a surface mirrors about what comes from all sides.
const ROUGH = 0.5;
// The most that a ray brings, as the camera is set. A brighter one would stay as a spot.
const MOST = 12.0;

struct Met {
    is_met: bool,
    hit: ResolvedRayHitFull,
}

// What a ray meets. The meshes that it meets can be simpler than those that are seen: what is met from behind right at the
// start, and faces the same way, is the surface that it came from.
fn meet(origin: vec3<f32>, facing: vec3<f32>, towards: vec3<f32>) -> Met {
    const THICK = 1.0;
    var met: Met;
    var start = RAY_T_MIN;
    for (var i = 0u; i < 3u; i++) {
        let ray = trace_ray(origin, towards, start, RAY_T_MAX, RAY_FLAG_NONE);
        if ray.kind == RAY_QUERY_INTERSECTION_NONE {
            break;
        }
        met.hit = resolve_ray_hit_full(ray);
        met.is_met = true;
        let normal = met.hit.geometric_world_normal;
        if ray.t > THICK || dot(normal, towards) < 0.0 || dot(normal, facing) < 0.5 {
            break;
        }
        met.is_met = false;
        start = ray.t + 0.001;
    }
    return met;
}

fn is_open(origin: vec3<f32>, towards: vec3<f32>, far: f32) -> bool {
    let ray = trace_ray(origin, towards, RAY_T_MIN, far, RAY_FLAG_TERMINATE_ON_FIRST_HIT);
    return ray.kind == RAY_QUERY_INTERSECTION_NONE;
}

// What a lamp gives to a place, without what stands between.
fn shine(lamp: Lamp, place: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let way = lamp.place - place;
    let square = max(dot(way, way), 0.0001);
    let towards = way * inverseSqrt(square);
    let part = square / (lamp.range * lamp.range);
    let fades = saturate(1.0 - part * part);
    let cone = saturate((dot(-towards, lamp.towards) - lamp.outer) / max(lamp.inner - lamp.outer, 0.0001));
    return lamp.color * saturate(dot(normal, towards)) * fades * fades * cone * cone / square;
}

// The light of the sun and of one of the lamps on a place, in lux.
fn lit(origin: vec3<f32>, normal: vec3<f32>, rng: ptr<function, u32>) -> vec3<f32> {
    var sum = vec3(0.0);
    let count = min(arrayLength(&light_sources), 64u);
    for (var i = 0u; i < count; i++) {
        let light = light_sources[i];
        if (light.kind & 1u) != LIGHT_SOURCE_KIND_DIRECTIONAL {
            continue;
        }
        let sun = directional_lights[light.id];
        let facing = dot(sun.direction_to_light, normal);
        if facing > 0.0 && is_open(origin, sun.direction_to_light, RAY_T_MAX) {
            sum += sun.luminance * sun.inverse_pdf * facing;
        }
    }
    // The stronger it is there, the likelier it is the one.
    var all = 0.0;
    var chosen = 0u;
    var chosen_light = vec3(0.0);
    var chosen_weight = 0.0;
    for (var i = 0u; i < numbers.lamps; i++) {
        let light = shine(numbers.all[i], origin, normal);
        let weight = light.x + light.y + light.z;
        all += weight;
        if weight > 0.0 && rand_f(rng) * all <= weight {
            chosen = i;
            chosen_light = light;
            chosen_weight = weight;
        }
    }
    if chosen_weight > 0.0 {
        let way = numbers.all[chosen].place - origin;
        let far = length(way);
        // Not the lamp's own glass, which is around it.
        if is_open(origin, way / far, max(far - 0.15, 0.002)) {
            sum += chosen_light * all / chosen_weight;
        }
    }
    return sum;
}

// The light that comes from one side.
fn follow(start: vec3<f32>, facing: vec3<f32>, side: vec3<f32>, rng: ptr<function, u32>) -> vec3<f32> {
    var origin = start;
    var towards = side;
    var surface = facing;
    var share = vec3(1.0);
    var sum = vec3(0.0);
    for (var i = 0u; i < BOUNCES; i++) {
        let met = meet(origin, surface, towards);
        if !met.is_met {
            sum += share * sample_environment_map_light(towards);
            break;
        }
        // Of a sheet, that side which it came to.
        let is_behind = dot(met.hit.geometric_world_normal, towards) > 0.0;
        let normal = select(met.hit.geometric_world_normal, -met.hit.geometric_world_normal, is_behind);
        origin = met.hit.world_position + normal * 0.004;
        sum += share * met.hit.material.emissive;
        share *= met.hit.material.base_color;
        sum += share * lit(origin, normal, rng) / PI;
        surface = normal;
        towards = sample_cosine_hemisphere(normal, rng);
    }
    return sum;
}

fn bounded(light: vec3<f32>) -> vec3<f32> {
    let seen = light * view.exposure;
    let most = max(seen.x, max(seen.y, seen.z));
    // Also for what is no number.
    if !(most >= 0.0) {
        return vec3(0.0);
    }
    return seen * min(1.0, MOST / max(most, 0.0001));
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<u32>(view.main_pass_viewport.zw);
    let every = vec2<u32>(round(vec2<f32>(size) / vec2<f32>(textureDimensions(sides))));
    let pixel = id.xy * every;
    if any(pixel >= size) {
        return;
    }
    let depth = textureLoad(depths, pixel, 0);
    if depth == 0.0 {
        textureStore(sides, id.xy, vec4(0.0));
        textureStore(mirrored, id.xy, vec4(0.0));
        textureStore(ground, id.xy, vec4(0.0));
        return;
    }
    let look = textureLoad(looks, pixel, 0);
    let normal = octahedral_decode(unpack_24bit_normal(look.a));
    let rough = unpack4x8unorm(look.r).a;
    let flat = (vec2<f32>(pixel) + 0.5) / vec2<f32>(size) * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let at = view.world_from_clip * vec4(flat, depth, 1.0);
    let place = at.xyz / at.w;
    let away = distance(place, view.world_position);
    let to_eye = (view.world_position - place) / away;
    let origin = place + normal * (0.005 + 0.002 * away);
    var rng = (pixel.y * size.x + pixel.x) * 1973u + numbers.frame * 5782582u;

    let from_sides = bounded(follow(origin, normal, sample_cosine_hemisphere(normal, &rng), &rng));
    var mirror = from_sides;
    if rough < ROUGH {
        let around = orthonormalize(normal);
        let eye = vec3(dot(to_eye, around[0]), dot(to_eye, around[1]), dot(to_eye, around[2]));
        let side = around * sample_ggx_vndf(eye, max(rough * rough, 0.0001), &rng);
        if dot(side, normal) > 0.0 {
            mirror = bounded(follow(origin, normal, side, &rng));
        }
    }
    textureStore(sides, id.xy, vec4(from_sides, 1.0));
    // How rough it is says how far beside it may be evened out.
    textureStore(mirrored, id.xy, vec4(mirror, rough));
    textureStore(ground, id.xy, vec4(normal, away));
}
