// A particle after a stretch of time.

fn swirl(at: vec3<f32>) -> vec3<f32> {
    return vec3(
        sin(1.7 * at.y + 2.0 * sin(1.1 * at.z)),
        sin(1.3 * at.z + 2.0 * sin(1.9 * at.x)),
        sin(1.5 * at.x + 2.0 * sin(1.2 * at.y)),
    );
}

/// How high the ground is there. It lies in a square of the picture that all effects share.
fn ground(at: vec2<f32>) -> f32 {
    let ask = properties[properties_array_index];
    let texel = vec2<i32>(floor((at - ask.patch_from.xz) / ask.patch_cell));
    if ask.patch_cell == 0.0 || any(texel < vec2(0)) || any(texel >= vec2(PATCH)) {
        return NOWHERE;
    }
    return ask.patch_from.y + textureLoad(material_texture_0, texel + vec2<i32>(ask.patch_at), 0).x;
}

fn moved(old: Particle) -> Particle {
    let ask = properties[properties_array_index];
    let dt = sim_params.delta_time;
    var it = old;
    it.position += ask.shifted;
    if LOOK == TRAIL {
        // Its other end.
        it.velocity += ask.shifted;
        return it;
    }
    // For the drawing, which can't ask for them. Also while time stands still, as the sun may be moved then.
    it.axis_x = ask.sun;
    it.axis_y = ask.sky;
    it.axis_z = ask.to_sun;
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
