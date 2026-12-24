// Evens out what lies beside each other on the same surface, as far as it differs by noise. Run some times, each with
// neighbours twice as far away: an a-trous wavelet filter.

@group(0) @binding(0) var sides: texture_2d<f32>;
@group(0) @binding(1) var mirrored: texture_2d<f32>;
@group(0) @binding(2) var ground: texture_2d<f32>;
@group(0) @binding(3) var out_sides: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var out_mirrored: texture_storage_2d<rgba16float, write>;

fn bright(color: vec3<f32>) -> f32 {
    return dot(color, vec3(0.2126, 0.7152, 0.0722));
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    const WIDE = array<f32, 3>(0.375, 0.25, 0.0625);
    // So many times its noise something may differ.
    const APART = 3.0;
    let size = vec2<i32>(textureDimensions(sides));
    let at = vec2<i32>(id.xy);
    if any(at >= size) {
        return;
    }
    let here = textureLoad(ground, at, 0);
    let side = textureLoad(sides, at, 0);
    let mirror = textureLoad(mirrored, at, 0);
    if here.w == 0.0 {
        textureStore(out_sides, at, side);
        textureStore(out_mirrored, at, mirror);
        return;
    }
    let light = vec2(bright(side.rgb), bright(mirror.rgb));
    let noise = vec2(side.a, mirror.a) * APART + vec2(0.0005);
    var sum_side = vec4(0.0);
    var sum_mirror = vec4(0.0);
    var all = vec2(0.0);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let there = at + vec2(x, y) * constants::STEP;
            if any(there < vec2(0)) || any(there >= size) {
                continue;
            }
            let ground_there = textureLoad(ground, there, 0);
            if ground_there.w == 0.0 {
                continue;
            }
            let far = f32(constants::STEP) * length(vec2(f32(x), f32(y)));
            let same_way = pow(max(dot(here.xyz, ground_there.xyz), 0.0), 32.0);
            // A slope is as much farther away as a pixel is wide, times how it leans.
            let same_depth = exp(-abs(here.w - ground_there.w) / (here.w * 0.006 * max(far, 1.0) + 0.005));
            let wide = WIDE[abs(x)] * WIDE[abs(y)] * same_way * same_depth;
            let side_there = textureLoad(sides, there, 0);
            let mirror_there = textureLoad(mirrored, there, 0);
            let apart = abs(light - vec2(bright(side_there.rgb), bright(mirror_there.rgb)));
            let weight = wide * exp(-apart / noise);
            sum_side += vec4(side_there.rgb * weight.x, side_there.a * side_there.a * weight.x * weight.x);
            sum_mirror += vec4(mirror_there.rgb * weight.y, mirror_there.a * mirror_there.a * weight.y * weight.y);
            all += weight;
        }
    }
    all = max(all, vec2(0.00001));
    textureStore(out_sides, at, vec4(sum_side.rgb / all.x, sqrt(sum_side.a) / all.x));
    textureStore(out_mirrored, at, vec4(sum_mirror.rgb / all.y, sqrt(sum_mirror.a) / all.y));
}
