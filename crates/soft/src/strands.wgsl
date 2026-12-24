// Draws hair: every strand goes with its bones, and with the few that were solved near it, its guides. Each becomes a ribbon
// that faces the eye.

struct Draw {
    // From where the particles are to where the mesh is. All else is as the mesh has it.
    local: mat4x4f,
    eye: vec3f,
    share: f32,
    // Of the thing among all particles.
    first: u32,
    // Of the mesh among all corners in the buffer, and how many numbers a corner has.
    corner: u32,
    stride: u32,
    place: u32,
    normal: u32,
    tangent: u32,
    // How much of what the guides do is seen: none before they were ever solved.
    free: f32,
    width: f32,
    // How wide a pixel is, a metre away.
    pixel: f32,
}

struct Strand {
    guides: vec3u,
    shares: vec3f,
    bones: vec4u,
    weights: vec4f,
}

struct State {
    was: vec3f,
    owner: u32,
    velocity: vec3f,
    rest: vec3f,
    push: vec3f,
    before: vec3f,
    face: vec3f,
}

struct Goal {
    start: vec3f,
    room: f32,
    end: vec3f,
    pull: f32,
}

// As `POINTS` in lib.rs.
const POINTS = 12u;
// How thin the end is, as a share of the root.
const TIP = 0.3;
// At least this share of the strands is drawn.
const LEAST = 0.1;

@group(0) @binding(0) var<uniform> draw: Draw;
@group(0) @binding(1) var<storage, read> places: array<vec4f>;
@group(0) @binding(2) var<storage, read> states: array<State>;
@group(0) @binding(3) var<storage, read> goals: array<Goal>;
@group(0) @binding(4) var<storage, read> strands: array<Strand>;
@group(0) @binding(5) var<storage, read> points: array<vec4f>;
@group(0) @binding(6) var<storage, read> bones: array<mat4x4f>;
@group(0) @binding(7) var<storage, read_write> vertices: array<f32>;

fn put(at: u32, value: vec3f) {
    vertices[at] = value.x;
    vertices[at + 1u] = value.y;
    vertices[at + 2u] = value.z;
}

// How far a guide is from where its bones have it.
fn swung(guide: u32, point: u32) -> vec3f {
    let index = draw.first + guide * POINTS + point;
    let before = states[index].before - goals[index].start;
    let now = places[index].xyz - goals[index].end;
    return mix(before, now, draw.share);
}

@compute @workgroup_size(64)
fn strand(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&strands) {
        return;
    }
    let own = strands[id.x];
    let bone = bones[own.bones.x] * own.weights.x + bones[own.bones.y] * own.weights.y
        + bones[own.bones.z] * own.weights.z + bones[own.bones.w] * own.weights.w;
    var line: array<vec3f, 12>;
    for (var point = 0u; point < POINTS; point++) {
        var place = (bone * vec4f(points[id.x * POINTS + point].xyz, 1.0)).xyz;
        if draw.free > 0.0 {
            var way = vec3f(0.0);
            for (var guide = 0; guide < 3; guide++) {
                way += swung(own.guides[guide], point) * own.shares[guide];
            }
            place += (draw.local * vec4f(way, 0.0)).xyz * draw.free;
        }
        line[point] = place;
    }
    // Where a strand is thinner than a pixel fewer are drawn, each a pixel wide.
    let pixel = draw.pixel * distance(draw.eye, line[0]);
    let kept = clamp(draw.width / pixel, LEAST, 1.0);
    let is_kept = fract(f32(id.x) * 0.61803399) < kept;
    for (var point = 0u; point < POINTS; point++) {
        let along = normalize(line[min(point + 1u, POINTS - 1u)] - line[max(point, 1u) - 1u] + vec3f(0.0, 1e-9, 0.0));
        let eye = normalize(draw.eye - line[point]);
        let side = normalize(cross(along, eye) + vec3f(1e-9, 0.0, 0.0));
        let up = cross(side, along);
        let thin = mix(1.0, TIP, f32(point) / f32(POINTS - 1u));
        let half = select(0.0, 0.5 * max(draw.width * thin, pixel), is_kept);
        for (var edge = 0u; edge < 2u; edge++) {
            let to = f32(edge) * 2.0 - 1.0;
            let at = (draw.corner + (id.x * POINTS + point) * 2u + edge) * draw.stride;
            put(at + draw.place, select(line[0], line[point] + side * half * to, is_kept));
            // As if it were a little round. Quite round, it would be half dark, and the hair full of black lines.
            put(at + draw.normal, normalize(up + side * to * 0.4));
            put(at + draw.tangent, along);
            vertices[at + draw.tangent + 3u] = 1.0;
        }
    }
}
