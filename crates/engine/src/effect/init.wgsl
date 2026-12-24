// A new particle. The constants in capitals come from the effect's file, `ask` from its emitter.

fn turned(by: vec4<f32>, what: vec3<f32>) -> vec3<f32> {
    return what + 2.0 * cross(by.xyz, cross(by.xyz, what) + by.w * what);
}

fn any_way() -> vec3<f32> {
    let up = 2.0 * frand() - 1.0;
    let around = 6.2831853 * frand();
    return vec3(sqrt(max(0.0, 1.0 - up * up)) * vec2(cos(around), sin(around)), up).xzy;
}

/// Where it begins, for the emitter.
fn begin() -> vec3<f32> {
    if FROM == IN_BALL {
        return any_way() * FROM_SIZE.x * pow(frand(), 1.0 / 3.0);
    } else if FROM == IN_BOX {
        return (frand3() - 0.5) * FROM_SIZE;
    } else if FROM == ON_RING {
        let around = 6.2831853 * frand();
        return vec3(cos(around), 0.0, sin(around)) * FROM_SIZE.x;
    }
    return vec3(0.0);
}

/// What is added to all particles after this is `middle`.
fn born(number: u32, middle: vec3<f32>) -> Particle {
    let ask = properties[properties_array_index];
    // By its number and not by its place in memory, which differs from run to run.
    seed = pcg_hash(number ^ pcg_hash(ask.seed));
    var it = Particle();
    it.age = 0.0;
    it.lifetime = mix(LIFE.x, LIFE.y, frand());
    it.f32_0 = frand();
    it.f32_1 = 1.0 + VARY * (2.0 * frand() - 1.0);
    it.f32_2 = NOWHERE;
    if LOOK == TRAIL {
        // The piece between two frames.
        it.position = ask.at - middle;
        it.velocity = ask.before - ask.shifted;
        it.axis_x = turned(ask.turn_before, vec3(0.0, 1.0, 0.0));
        it.axis_y = turned(ask.turn, vec3(0.0, 1.0, 0.0));
        return it;
    }
    // A cone about the emitter's Y.
    let up = mix(cos(SPREAD), 1.0, frand());
    let around = 6.2831853 * frand();
    let out = vec3(cos(around), 0.0, sin(around)) * sqrt(max(0.0, 1.0 - up * up)) + vec3(0.0, up, 0.0);
    // On its way too, or a fast emitter would leave heaps.
    it.position = mix(ask.before, ask.at, frand()) + turned(ask.turn, begin()) - middle;
    it.velocity = turned(ask.turn, out) * mix(SPEED.x, SPEED.y, frand());
    return it;
}
