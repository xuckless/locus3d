// A particle after a stretch of time.

fn swirl(at: vec3<f32>) -> vec3<f32> {
    return vec3(
        sin(1.7 * at.y + 2.0 * sin(1.1 * at.z)),
        sin(1.3 * at.z + 2.0 * sin(1.9 * at.x)),
        sin(1.5 * at.x + 2.0 * sin(1.2 * at.y)),
    );
}

/// Its square in a picture that all effects share.
fn own_square() -> vec2<i32> {
    let square = i32(properties[properties_array_index].square);
    return vec2(square % SQUARES, square / SQUARES) * PATCH;
}

/// The wall that was seen in the direction of a place: the way out of it, and how far the eye is before it, below zero.
fn wall(away: vec3<f32>) -> vec4<f32> {
    let part = away / max(abs(away.x) + abs(away.y) + abs(away.z), 0.0001);
    let folded = (1.0 - abs(part.zx)) * select(vec2(-1.0), vec2(1.0), part.xz >= vec2(0.0));
    let at = select(folded, part.xz, part.y >= 0.0);
    let texel = clamp(vec2<i32>((at * 0.5 + 0.5) * f32(PATCH)), vec2(0), vec2(PATCH - 1));
    return textureLoad(material_texture_2, texel + own_square(), 0);
}

/// How high the ground is there.
fn ground(at: vec2<f32>) -> f32 {
    let ask = properties[properties_array_index];
    let texel = vec2<i32>(floor((at - ask.patch_from.xz) / ask.patch_cell));
    if ask.patch_cell == 0.0 || any(texel < vec2(0)) || any(texel >= vec2(PATCH)) {
        return NOWHERE;
    }
    return ask.patch_from.y + textureLoad(material_texture_0, texel + own_square(), 0).x;
}

fn moved(old: Particle) -> Particle {
    let ask = properties[properties_array_index];
    let dt = sim_params.delta_time;
    var it = old;
    it.position += ask.shifted;
    // For the drawing, which can't ask for them. Also while time stands still, as the effect may be moved then.
    it.f32x4_0 = ask.room;
    it.f32_3 = ask.square;
    if LOOK == TRAIL {
        // Its other end.
        it.velocity += ask.shifted;
        return it;
    }
    it.axis_y = ask.sky;
    if dt == 0.0 {
        return it;
    }
    it.velocity.y -= 9.81 * GRAVITY * dt;
    it.velocity *= exp(-DRAG * dt);
    // Counted from its emitter, as the engine's zero moves now and then.
    it.velocity += SWIRL * dt * swirl((it.position - ask.at) * 1.5 + ask.clock * 0.7);
    let start = it.position;
    it.position += it.velocity * dt;
    if FOLLOWS {
        it.position += ask.at - ask.before;
    }
    if BOUNCE >= 0.0 {
        // Twice, as there are corners.
        for (var i = 0; i < 2; i++) {
            let away = it.position - ask.eye;
            let plane = wall(away);
            let deep = dot(plane.xyz, away) - plane.w;
            // One that was already behind it is somewhere that the eye does not see. Floors are the ground's matter.
            let was = dot(plane.xyz, start - ask.eye) - plane.w;
            if any(plane.xyz != vec3(0.0)) && plane.y < 0.7 && deep < 0.0 && was > -0.05 {
                it.position -= plane.xyz * deep;
                it.velocity -= plane.xyz * min(0.0, dot(it.velocity, plane.xyz)) * (1.0 + BOUNCE);
            }
        }
        // More than this between two ticks is a wall and not a slope.
        const STEP: f32 = 0.12;
        let was = ground(start.xz);
        let now = ground(it.position.xz);
        if it.position.y < now {
            if now - was > STEP && start.y >= was - STEP {
                it.position = vec3(start.x, max(it.position.y, was), start.z);
                it.velocity = vec3(-BOUNCE * it.velocity.x, it.velocity.y, -BOUNCE * it.velocity.z);
            } else {
                it.position.y = now;
                let up = abs(it.velocity.y) * BOUNCE;
                // What hardly leaves the ground lies still on it.
                it.velocity = vec3(it.velocity.x * 0.7, select(0.0, up, up > 0.3), it.velocity.z * 0.7);
            }
        }
    }
    it.f32_2 = ground(it.position.xz);
    return it;
}
