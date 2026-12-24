// The solver's steps. `cpu.rs` does the same in the same order; what is changed here is changed there.

struct Step {
    gravity: vec3f,
    seconds: f32,
    wind: vec3f,
    drag: f32,
    calm: f32,
    friction: f32,
    thick: f32,
    // How much of the tick is over before it, and after it.
    start: f32,
    end: f32,
    capsules: u32,
}

struct Motion {
    was: vec4f,
    velocity: vec4f,
}

struct Shown {
    // Where it was at the end of the tick before, and which way it faces.
    before: vec4f,
    face: vec4f,
}

struct Goal {
    start: vec3f,
    room: f32,
    end: vec3f,
}

struct Capsule {
    start: array<vec4f, 2>,
    end: array<vec4f, 2>,
}

struct Link {
    ends: vec2u,
    length: f32,
    give: f32,
}

struct Cell {
    corners: vec4u,
    volume: f32,
    give: f32,
}

@group(0) @binding(0) var<uniform> step: Step;
// With how light it is.
@group(0) @binding(1) var<storage, read_write> places: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> motions: array<Motion>;
@group(0) @binding(3) var<storage, read_write> shown: array<Shown>;
@group(0) @binding(4) var<storage, read> goals: array<Goal>;
@group(0) @binding(5) var<storage, read> capsules: array<Capsule>;
// For each particle where its pairs begin, one more for where the last ones end, and then the pairs.
@group(0) @binding(6) var<storage, read> fans: array<u32>;

// Of one group.
@group(1) @binding(0) var<storage, read> links: array<Link>;
@group(1) @binding(0) var<storage, read> cells: array<Cell>;

@compute @workgroup_size(64)
fn begin(@builtin(global_invocation_id) id: vec3u) {
    if id.x < arrayLength(&places) {
        shown[id.x].before = places[id.x];
    }
}

@compute @workgroup_size(64)
fn go(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) {
        return;
    }
    let place = places[id.x];
    motions[id.x].was = place;
    if place.w == 0.0 {
        return;
    }
    var velocity = motions[id.x].velocity.xyz;
    let face = shown[id.x].face.xyz;
    let blown = face * dot(face, step.wind - velocity) * step.drag;
    velocity += (step.gravity + blown) * step.seconds;
    velocity *= max(1.0 - step.calm * step.seconds, 0.0);
    places[id.x] = vec4f(place.xyz + velocity * step.seconds, place.w);
}

@compute @workgroup_size(64)
fn hold_links(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&links) {
        return;
    }
    let link = links[id.x];
    let a = places[link.ends.x];
    let b = places[link.ends.y];
    let way = a.xyz - b.xyz;
    let far = length(way);
    let light = a.w + b.w;
    if light == 0.0 || far < 1e-9 {
        return;
    }
    let push = way / far * (link.length - far) / (light + link.give / (step.seconds * step.seconds));
    places[link.ends.x] = vec4f(a.xyz + push * a.w, a.w);
    places[link.ends.y] = vec4f(b.xyz - push * b.w, b.w);
}

@compute @workgroup_size(64)
fn hold_cells(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&cells) {
        return;
    }
    let cell = cells[id.x];
    let a = places[cell.corners.x];
    let b = places[cell.corners.y];
    let c = places[cell.corners.z];
    let d = places[cell.corners.w];
    let way_a = cross(d.xyz - b.xyz, c.xyz - b.xyz) / 6.0;
    let way_b = cross(c.xyz - a.xyz, d.xyz - a.xyz) / 6.0;
    let way_c = cross(d.xyz - a.xyz, b.xyz - a.xyz) / 6.0;
    let way_d = cross(b.xyz - a.xyz, c.xyz - a.xyz) / 6.0;
    let light = dot(way_a, way_a) * a.w + dot(way_b, way_b) * b.w + dot(way_c, way_c) * c.w + dot(way_d, way_d) * d.w;
    if light == 0.0 {
        return;
    }
    let volume = dot(cross(b.xyz - a.xyz, c.xyz - a.xyz), d.xyz - a.xyz) / 6.0;
    let push = (cell.volume - volume) / (light + cell.give / (step.seconds * step.seconds));
    places[cell.corners.x] = vec4f(a.xyz + way_a * push * a.w, a.w);
    places[cell.corners.y] = vec4f(b.xyz + way_b * push * b.w, b.w);
    places[cell.corners.z] = vec4f(c.xyz + way_c * push * c.w, c.w);
    places[cell.corners.w] = vec4f(d.xyz + way_d * push * d.w, d.w);
}

@compute @workgroup_size(64)
fn keep(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) {
        return;
    }
    let light = places[id.x].w;
    let was = motions[id.x].was.xyz;
    var place = places[id.x].xyz;
    for (var index = 0u; index < step.capsules && light != 0.0; index++) {
        let capsule = capsules[index];
        let a = mix(capsule.start[0], capsule.end[0], step.end);
        let b = mix(capsule.start[1], capsule.end[1], step.end);
        let along = b.xyz - a.xyz;
        let share = clamp(dot(place - a.xyz, along) / max(dot(along, along), 1e-12), 0.0, 1.0);
        let middle = mix(a, b, share);
        let away = place - middle.xyz;
        let far = length(away);
        let near = middle.w + step.thick;
        if far >= near || far < 1e-9 {
            continue;
        }
        let out = away / far;
        place += out * (near - far);
        // How the place that it touches has gone on in this step.
        let earlier_a = mix(capsule.start[0], capsule.end[0], step.start);
        let earlier_b = mix(capsule.start[1], capsule.end[1], step.start);
        let earlier = mix(earlier_a, earlier_b, share);
        let slid = place - was - (middle.xyz - earlier.xyz);
        place -= (slid - out * dot(slid, out)) * step.friction;
    }
    let goal = goals[id.x];
    let aim = mix(goal.start, goal.end, step.end);
    let far = distance(place, aim);
    if far > goal.room {
        place = aim + (place - aim) * (goal.room / far);
    }
    places[id.x] = vec4f(place, light);
    motions[id.x].velocity = vec4f((place - was) / step.seconds, 0.0);
}

@compute @workgroup_size(64)
fn face(@builtin(global_invocation_id) id: vec3u) {
    let count = arrayLength(&places);
    if id.x >= count {
        return;
    }
    let place = places[id.x].xyz;
    var whole = vec3f(0.0);
    for (var pair = fans[id.x]; pair < fans[id.x + 1u]; pair++) {
        let two = count + 1u + 2u * pair;
        whole += cross(places[fans[two]].xyz - place, places[fans[two + 1u]].xyz - place);
    }
    let long = length(whole);
    shown[id.x].face = vec4f(select(vec3f(0.0), whole / long, long > 0.0), 0.0);
}
