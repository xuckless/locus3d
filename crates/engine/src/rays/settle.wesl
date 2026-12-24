// Evens out over time what the rays brought: each spot takes along what it had where it was in the last frame.

@group(0) @binding(0) var sides: texture_2d<f32>;
@group(0) @binding(1) var mirrored: texture_2d<f32>;
@group(0) @binding(2) var ground: texture_2d<f32>;
@group(0) @binding(3) var last_ground: texture_2d<f32>;
@group(0) @binding(4) var last_sides: texture_2d<f32>;
@group(0) @binding(5) var last_mirrored: texture_2d<f32>;
@group(0) @binding(6) var last_moments: texture_2d<f32>;
@group(0) @binding(7) var motions: texture_2d<f32>;
@group(0) @binding(8) var next_sides: texture_storage_2d<rgba16float, write>;
@group(0) @binding(9) var next_mirrored: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var next_moments: texture_storage_2d<rgba16float, write>;
// With how much they vary beside them.
@group(0) @binding(11) var out_sides: texture_storage_2d<rgba16float, write>;
@group(0) @binding(12) var out_mirrored: texture_storage_2d<rgba16float, write>;

// The frames that count at most. More would be steadier, and slower where the light changes.
const MOST = 48.0;
// Fewer for what is mirrored, as it moves otherwise than the surface.
const MOST_MIRRORED = 16.0;

fn bright(color: vec3<f32>) -> f32 {
    return dot(color, vec3(0.2126, 0.7152, 0.0722));
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(sides);
    if any(id.xy >= size) {
        return;
    }
    let here = textureLoad(ground, id.xy, 0);
    let side = textureLoad(sides, id.xy, 0).rgb;
    let mirror = textureLoad(mirrored, id.xy, 0);
    let motion = textureLoad(motions, id.xy * 2u, 0).xy;
    let exact = vec2<f32>(id.xy) - motion * vec2<f32>(textureDimensions(motions)) / 2.0;
    let corner = floor(exact);
    let part = exact - corner;

    var old_side = vec4(0.0);
    var old_mirror = vec3(0.0);
    var old_moments = vec4(0.0);
    var all = 0.0;
    for (var i = 0; i < 4; i++) {
        let by = vec2(i & 1, i >> 1u);
        let at = vec2<i32>(corner) + by;
        if any(at < vec2(0)) || any(at >= vec2<i32>(size)) {
            continue;
        }
        let there = textureLoad(last_ground, at, 0);
        let is_same = dot(there.xyz, here.xyz) > 0.8 && abs(there.w - here.w) < 0.05 * here.w + 0.02;
        if !is_same || here.w == 0.0 {
            continue;
        }
        let share = mix(1.0 - part, part, vec2<f32>(by));
        let weight = share.x * share.y;
        old_side += textureLoad(last_sides, at, 0) * weight;
        old_mirror += textureLoad(last_mirrored, at, 0).rgb * weight;
        old_moments += textureLoad(last_moments, at, 0) * weight;
        all += weight;
    }
    var count = 0.0;
    if all > 0.01 {
        old_side /= all;
        old_mirror /= all;
        old_moments /= all;
        count = old_side.a;
    }
    count += 1.0;
    let part_side = 1.0 / min(count, MOST);
    let part_mirror = 1.0 / min(count, MOST_MIRRORED);
    let light = vec2(bright(side), bright(mirror.rgb));
    let new_side = mix(old_side.rgb, side, part_side);
    let new_mirror = mix(old_mirror, mirror.rgb, part_mirror);
    let moments = vec4(mix(old_moments.xy, vec2(light.x, light.x * light.x), part_side),
        mix(old_moments.zw, vec2(light.y, light.y * light.y), part_mirror));
    textureStore(next_sides, id.xy, vec4(new_side, min(count, MOST)));
    textureStore(next_mirrored, id.xy, vec4(new_mirror, 1.0));
    textureStore(next_moments, id.xy, moments);

    // Of the mean of so many frames. With few of them nobody can tell yet: a ray that found nothing looks the same as a dark
    // corner, so all that is found around counts as noise.
    var spread = sqrt(max(moments.yw - moments.xz * moments.xz, vec2(0.0)));
    if count < 8.0 {
        var around = vec2(0.0);
        for (var y = -2; y <= 2; y++) {
            for (var x = -2; x <= 2; x++) {
                let at = clamp(vec2<i32>(id.xy) + vec2(x, y), vec2(0), vec2<i32>(size) - 1);
                around += vec2(bright(textureLoad(sides, at, 0).rgb), bright(textureLoad(mirrored, at, 0).rgb));
            }
        }
        spread = max(spread, around / 25.0 * 1.5);
    }
    let noise = spread / sqrt(vec2(min(count, MOST), min(count, MOST_MIRRORED)));
    textureStore(out_sides, id.xy, vec4(new_side, noise.x));
    // A mirror stays sharp: the smoother, the less it takes from beside.
    let clear = smoothstep(0.02, 0.35, mirror.a);
    textureStore(out_mirrored, id.xy, vec4(new_mirror, noise.y * clear));
}
