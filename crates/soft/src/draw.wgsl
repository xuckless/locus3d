// Puts the particles of one thing into the corners of the mesh that shows it, between the last two ticks.

struct Draw {
    // From where the particles are to where the mesh is.
    local: mat4x4f,
    share: f32,
    // Of the thing among all particles.
    first: u32,
    // Of the mesh among all corners in the buffer and all indices, and how many numbers a corner has.
    corner: u32,
    index: u32,
    stride: u32,
    // Where these are among them.
    place: u32,
    normal: u32,
    tangent: u32,
}

struct Corner {
    particle: u32,
    // Two particles beside it, and how much of the way to each makes up its tangent.
    sides: vec2u,
    hand: f32,
    along: vec2f,
}

struct Triangle {
    corners: array<u32, 3>,
    // Those of its sides, among all.
    links: array<u32, 3>,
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

struct Link {
    ends: vec2u,
    length: f32,
    give: f32,
}

const NONE = 0xffffffffu;

@group(0) @binding(0) var<uniform> draw: Draw;
@group(0) @binding(1) var<storage, read> places: array<vec4f>;
@group(0) @binding(2) var<storage, read> states: array<State>;
@group(0) @binding(3) var<storage, read> corners: array<Corner>;
@group(0) @binding(4) var<storage, read_write> vertices: array<f32>;
@group(0) @binding(5) var<storage, read> links: array<Link>;
@group(0) @binding(6) var<storage, read> triangles: array<Triangle>;
@group(0) @binding(7) var<storage, read_write> indices: array<u32>;

fn place_of(particle: u32) -> vec3f {
    let index = draw.first + particle;
    return (draw.local * vec4f(mix(states[index].before, places[index].xyz, draw.share), 1.0)).xyz;
}

fn put(at: u32, value: vec3f) {
    vertices[at] = value.x;
    vertices[at + 1u] = value.y;
    vertices[at + 2u] = value.z;
}

@compute @workgroup_size(64)
fn dress(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&corners) {
        return;
    }
    let corner = corners[id.x];
    let at = (draw.corner + id.x) * draw.stride;
    let place = place_of(corner.particle);
    put(at + draw.place, place);
    let way = (draw.local * vec4f(states[draw.first + corner.particle].face, 0.0)).xyz;
    let normal = way / max(length(way), 1e-9);
    if draw.normal != NONE {
        put(at + draw.normal, normal);
    }
    if draw.tangent != NONE {
        let sides = (place_of(corner.sides.x) - place) * corner.along.x + (place_of(corner.sides.y) - place) * corner.along.y;
        let flat = sides - normal * dot(sides, normal);
        put(at + draw.tangent, flat / max(length(flat), 1e-9));
        vertices[at + draw.tangent + 3u] = corner.hand;
    }
}

// A triangle with a torn side is not drawn.
@compute @workgroup_size(64)
fn tear(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&triangles) {
        return;
    }
    var corners = triangles[id.x].corners;
    let sides = triangles[id.x].links;
    for (var side = 0; side < 3; side++) {
        if links[sides[side]].length < 0.0 {
            corners = array(corners[0], corners[0], corners[0]);
        }
    }
    let at = draw.index + 3u * id.x;
    indices[at] = corners[0];
    indices[at + 1u] = corners[1];
    indices[at + 2u] = corners[2];
}
