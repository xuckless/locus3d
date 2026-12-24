// A particle as it is seen: a flat square that faces the camera, a streak along its way, or a piece of a trail.

struct Drawn {
    position: vec3<f32>,
    size: vec3<f32>,
    axis_x: vec3<f32>,
    axis_y: vec3<f32>,
    axis_z: vec3<f32>,
    color: vec4<f32>,
}

fn size_at(part: f32) -> f32 {
    var keys = SIZES;
    let place = clamp(part, 0.0, 1.0) * f32(SIZE_COUNT - 1u);
    let key = min(u32(place), SIZE_COUNT - 2u);
    return mix(keys[key], keys[key + 1u], place - f32(key));
}

fn color_at(part: f32) -> vec4<f32> {
    var keys = COLORS;
    let place = clamp(part, 0.0, 1.0) * f32(COLOR_COUNT - 1u);
    let key = min(u32(place), COLOR_COUNT - 2u);
    return mix(keys[key], keys[key + 1u], place - f32(key));
}

/// The square's own right and up, turned about the line to the camera.
fn sides(one: Particle) -> mat3x3<f32> {
    let to_right = view.world_from_view[0].xyz;
    let to_top = view.world_from_view[1].xyz;
    var angle = 0.0;
    if LOOK == SMOKE || (LOOK == PICTURE && TURNED) {
        angle = 6.2831853 * one.f32_0 + (one.f32_0 - 0.5) * one.age;
    }
    let right = to_right * cos(angle) + to_top * sin(angle);
    let top = to_top * cos(angle) - to_right * sin(angle);
    return mat3x3(right, top, view.world_from_view[2].xyz);
}

fn drawn(one: Particle, corner: vec3<f32>) -> Drawn {
    let part = one.age / one.lifetime;
    let size = size_at(part) * one.f32_1;
    var out: Drawn;
    out.position = one.position;
    out.color = color_at(part);
    let own = sides(one);
    out.axis_x = own[0];
    out.axis_y = own[1];
    out.axis_z = own[2];
    out.size = vec3(size);
    if LOOK == SPARK {
        let speed = length(one.velocity);
        if speed > 0.01 {
            let away = one.position - view.world_from_view[3].xyz;
            out.axis_x = one.velocity / speed;
            out.axis_y = normalize(cross(away, out.axis_x) + 1e-6 * own[1]);
            out.axis_z = cross(out.axis_x, out.axis_y);
        }
        // As long as its way in this time, as an eye sees it.
        out.size = vec3(max(size, speed * STREAK), size, 1.0);
    } else if LOOK == TRAIL {
        let is_new = corner.x > 0.0;
        let edge = select(one.axis_x, one.axis_y, is_new);
        // Its older end is a frame ahead, so that the pieces fade as one.
        let older = select(1.0 / 60.0, 0.0, is_new);
        let at = (one.age + older) / one.lifetime;
        out.position = select(one.velocity, one.position, is_new) + edge * corner.y * size_at(at);
        out.color = color_at(at);
        out.size = vec3(0.0);
    }
    out.color = vec4(out.color.rgb * GLOW, out.color.a);
    return out;
}

struct Air {
    light: vec3<f32>,
    /// From where the light comes: the longer, the more from one side.
    lean: vec3<f32>,
    haze: vec3<f32>,
    /// How much is seen through the haze.
    clear: f32,
}

/// The light and the haze at a place, from the cells around the effect. `light.wesl` fills them.
fn air_at(one: Particle, at: vec3<f32>) -> Air {
    let room = one.f32x4_0;
    if room.w == 0.0 {
        return Air(vec3(0.0), vec3(0.0), vec3(0.0), 1.0);
    }
    let cell = clamp((at - room.xyz) / room.w, vec3(0.5), vec3(CELLS - 0.5));
    let square = i32(one.f32_3);
    let tile = vec2(ACROSS, ceil(CELLS / ACROSS)) * CELLS;
    let begin = vec2<f32>(vec2(square % SQUARES, square / SQUARES)) * tile + cell.xy;
    let whole = tile * f32(SQUARES);
    let layer = floor(cell.z - 0.5);
    let next = min(layer + 1.0, CELLS - 1.0);
    let a = (begin + vec2(layer % ACROSS, floor(layer / ACROSS)) * CELLS) / whole;
    let b = (begin + vec2(next % ACROSS, floor(next / ACROSS)) * CELLS) / whole;
    let part = cell.z - 0.5 - layer;
    var air: Air;
    let light = mix(textureSampleLevel(material_texture_3, material_sampler_3, a, 0.0), textureSampleLevel(material_texture_3, material_sampler_3, b, 0.0), part);
    air.light = light.rgb;
    air.clear = light.a;
    air.haze = mix(textureSampleLevel(material_texture_5, material_sampler_5, a, 0.0), textureSampleLevel(material_texture_5, material_sampler_5, b, 0.0), part).rgb;
    if LIT > 0.0 {
        air.lean = mix(textureSampleLevel(material_texture_4, material_sampler_4, a, 0.0), textureSampleLevel(material_texture_4, material_sampler_4, b, 0.0), part).xyz;
    }
    return air;
}

fn hash(at: vec2<f32>) -> f32 {
    return to_float01(pcg_hash(bitcast<u32>(i32(at.x)) + pcg_hash(bitcast<u32>(i32(at.y)))));
}

fn noise(at: vec2<f32>) -> f32 {
    let base = floor(at);
    let part = smoothstep(vec2(0.0), vec2(1.0), at - base);
    let low = mix(hash(base), hash(base + vec2(1.0, 0.0)), part.x);
    let high = mix(hash(base + vec2(0.0, 1.0)), hash(base + vec2(1.0, 1.0)), part.x);
    return mix(low, high, part.y);
}

fn shade(one: Particle, given: vec4<f32>, uv: vec2<f32>, pixel: vec4<f32>) -> vec4<f32> {
    var color = given;
    let at = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = length(at);
    if LOOK == SOFT {
        let there = max(0.0, 1.0 - far);
        color.a *= there * there * (3.0 - 2.0 * there);
    } else if LOOK == SMOKE {
        let place = at * 1.7 + 100.0 * one.f32_0 + one.age * 0.25;
        let cloud = 0.55 * noise(place) + 0.3 * noise(place * 2.1) + 0.15 * noise(place * 4.3);
        color.a *= smoothstep(1.0, 0.25, far + (0.5 - cloud) * 0.9) * smoothstep(1.0, 0.8, far);
    } else if LOOK == SPARK {
        let across = 1.0 - abs(at.y);
        color.a *= across * across * smoothstep(1.0, 0.7, abs(at.x));
    } else if LOOK == TRAIL {
        color.a *= smoothstep(1.0, 0.8, abs(at.y));
    } else {
        // Its pictures one after the other over its life, in rows from the top left.
        let count = FRAMES.x * FRAMES.y;
        let frame = min(u32(one.age / one.lifetime * f32(count)), count - 1u);
        let cell = vec2(f32(frame % FRAMES.x), f32(frame / FRAMES.x));
        color *= textureSampleLevel(material_texture_1, material_sampler_1, (cell + uv) / vec2<f32>(FRAMES), 0.0);
    }
    let clip = vec4((pixel.xy - view.viewport.xy) / view.viewport.zw * vec2(2.0, -2.0) + vec2(-1.0, 1.0), pixel.z, 1.0);
    let place = view.world_from_clip * clip;
    let there = place.xyz / place.w;
    let air = air_at(one, there);
    if LIT > 0.0 && LOOK != TRAIL {
        // As if it were a ball, that light goes some way into.
        let own = sides(one);
        let out = normalize(own[0] * at.x + own[1] * at.y + own[2] * sqrt(max(0.05, 1.0 - far * far)));
        let light = one.axis_y * view.exposure + air.light * (0.5 + 0.5 * dot(out, air.lean));
        color = vec4(color.rgb * mix(vec3(1.0), light, LIT), color.a);
    }
    if one.f32_2 > NOWHERE && LOOK != SPARK {
        // Fades out where the ground cuts it, which would else show as a line.
        let deep = max(0.02, 0.4 * size_at(one.age / one.lifetime));
        color.a *= smoothstep(0.0, deep, there.y - one.f32_2);
    }
    let haze = select(air.haze, vec3(0.0), ADDS);
    return vec4(color.rgb * air.clear + haze, color.a);
}
