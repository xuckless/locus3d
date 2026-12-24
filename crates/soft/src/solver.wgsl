// The solver's steps, for all things at once. `cpu.rs` does the same in the same order; what is changed here is changed
// there.

struct Step {
    seconds: f32,
    // How much of the tick is over before it, and after it.
    start: f32,
    end: f32,
}

struct State {
    was: vec3f,
    // The thing that it is a particle of.
    owner: u32,
    velocity: vec3f,
    // Where it is in the shape.
    rest: vec3f,
    // Out of the others that are too near.
    push: vec3f,
    // Where it was at the end of the tick before, and which way it faces.
    before: vec3f,
    face: vec3f,
}

struct Thing {
    turn: vec4f,
    by: vec3f,
    start: u32,
    gravity: vec3f,
    drag: f32,
    wind: vec3f,
    calm: f32,
    gains: vec3f,
    corner: vec3f,
    cell: f32,
    friction: f32,
    thick: f32,
    apart: f32,
    tears: f32,
    // Where its own begin and end.
    blocks: vec2u,
    heights: u32,
}

struct Goal {
    start: vec3f,
    room: f32,
    end: vec3f,
    pull: f32,
}

struct Block {
    start: vec3f,
    radius: f32,
    start_turn: vec4f,
    end: vec3f,
    end_turn: vec4f,
    half: vec3f,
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
@group(0) @binding(2) var<storage, read_write> states: array<State>;
// For each particle where its pairs begin, one more for where the last ones end, and then the pairs.
@group(0) @binding(3) var<storage, read> fans: array<u32>;
@group(0) @binding(4) var<storage, read> goals: array<Goal>;
@group(0) @binding(5) var<storage, read> things: array<Thing>;
@group(0) @binding(6) var<storage, read> blocks: array<Block>;
@group(0) @binding(7) var<storage, read> heights: array<f32>;
// Who is where, for those that keep apart: buckets of `ROOM` particles each, by the cell of space they were in when the
// tick began.
@group(0) @binding(8) var<storage, read_write> table: array<atomic<u32>>;

// Of one group.
@group(1) @binding(0) var<storage, read_write> links: array<Link>;
@group(1) @binding(0) var<storage, read_write> cells: array<Cell>;

const ASLEEP = 0u;
const ANEW = 2u;
const PATCH = 16u;
const NONE = 0xffffffffu;
const ROOM = 8u;
// How much wider than `apart` the cells are: so far two may come nearer to each other in a tick and still be found.
const MARGIN = 0.02;

override SLOT = 0u;

fn turned(turn: vec4f, way: vec3f) -> vec3f {
    let across = 2.0 * cross(turn.xyz, way);
    return way + turn.w * across + cross(turn.xyz, across);
}

fn is_asleep(particle: u32) -> bool {
    return things[states[particle].owner].start == ASLEEP;
}

@compute @workgroup_size(64)
fn begin(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) || is_asleep(id.x) {
        return;
    }
    let thing = things[states[id.x].owner];
    let light = places[id.x].w;
    var place = turned(thing.turn, places[id.x].xyz) + thing.by;
    var velocity = turned(thing.turn, states[id.x].velocity) + thing.gains;
    if thing.start == ANEW {
        place = goals[id.x].end;
        velocity = vec3f(0.0);
    }
    places[id.x] = vec4f(place, light);
    states[id.x].before = place;
    states[id.x].velocity = velocity;
}

fn cell_of(particle: u32) -> vec3i {
    return vec3i(floor(states[particle].before / (things[states[particle].owner].apart + MARGIN)));
}

fn bucket(owner: u32, cell: vec3i) -> u32 {
    let mixed = vec3u(cell) * vec3u(73856093u, 19349663u, 83492791u);
    return (mixed.x ^ mixed.y ^ mixed.z ^ owner * 2654435761u) % (arrayLength(&table) / ROOM) * ROOM;
}

@compute @workgroup_size(64)
fn clear(@builtin(global_invocation_id) id: vec3u) {
    if id.x < arrayLength(&table) {
        atomicStore(&table[id.x], NONE);
    }
}

// Of those that are in no slot yet, the first gets this one. So the table is the same whichever comes first.
@compute @workgroup_size(64)
fn enter(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) || is_asleep(id.x) || things[states[id.x].owner].apart == 0.0 {
        return;
    }
    let first = bucket(states[id.x].owner, cell_of(id.x));
    for (var slot = 0u; slot < SLOT; slot++) {
        if atomicLoad(&table[first + slot]) == id.x {
            return;
        }
    }
    atomicMin(&table[first + SLOT], id.x);
}

@compute @workgroup_size(64)
fn go(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) || is_asleep(id.x) {
        return;
    }
    let thing = things[states[id.x].owner];
    let place = places[id.x];
    states[id.x].was = place.xyz;
    states[id.x].push = vec3f(0.0);
    if place.w == 0.0 {
        return;
    }
    var velocity = states[id.x].velocity;
    let face = states[id.x].face;
    // As air does, by the square of how fast it comes, but it takes nothing farther than along.
    let against = dot(face, thing.wind - velocity);
    var blown = face * against * min(thing.drag * abs(against), 1.0 / step.seconds);
    if fans[id.x] == fans[id.x + 1u] {
        blown = (thing.wind - velocity) * thing.drag;
    }
    velocity += (thing.gravity + blown) * step.seconds;
    velocity *= max(1.0 - thing.calm * step.seconds, 0.0);
    places[id.x] = vec4f(place.xyz + velocity * step.seconds, place.w);
}

@compute @workgroup_size(64)
fn hold_links(@builtin(global_invocation_id) id: vec3u) {
    // What is behind the last one of a group has no length.
    if id.x >= arrayLength(&links) || links[id.x].length <= 0.0 {
        return;
    }
    let link = links[id.x];
    let thing = things[states[link.ends.x].owner];
    let a = places[link.ends.x];
    let b = places[link.ends.y];
    let way = a.xyz - b.xyz;
    let far = length(way);
    let light = a.w + b.w;
    if light == 0.0 || far < 1e-9 || thing.start == ASLEEP {
        return;
    }
    if thing.tears > 0.0 && far > link.length * thing.tears {
        links[id.x].length = -1.0;
        return;
    }
    let push = way / far * (link.length - far) / (light + link.give / (step.seconds * step.seconds));
    places[link.ends.x] = vec4f(a.xyz + push * a.w, a.w);
    places[link.ends.y] = vec4f(b.xyz - push * b.w, b.w);
}

@compute @workgroup_size(64)
fn hold_cells(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&cells) || is_asleep(cells[id.x].corners.x) {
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

// Particles that are too near to each other go apart, all at once.
@compute @workgroup_size(64)
fn part(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) || is_asleep(id.x) {
        return;
    }
    let owner = states[id.x].owner;
    let apart = things[owner].apart;
    let own = places[id.x];
    if apart == 0.0 || own.w == 0.0 {
        return;
    }
    let rest = states[id.x].rest;
    let middle = cell_of(id.x);
    var whole = vec3f(0.0);
    var count = 0.0;
    for (var side = 0; side < 27; side++) {
        let cell = middle + vec3i(side % 3, side / 3 % 3, side / 9) - 1;
        let first = bucket(owner, cell);
        for (var slot = 0u; slot < ROOM; slot++) {
            let other = atomicLoad(&table[first + slot]);
            if other == NONE {
                break;
            }
            // Others may have come into the same bucket.
            if other == id.x || states[other].owner != owner || any(cell_of(other) != cell) {
                continue;
            }
            let there = places[other];
            let way = own.xyz - there.xyz;
            let far = length(way);
            let near = min(apart, distance(rest, states[other].rest));
            if far < near && far > 1e-9 {
                whole += way / far * (near - far) * own.w / (own.w + there.w);
                count += 1.0;
            }
        }
    }
    states[id.x].push = whole / max(count, 1.0);
}

fn out_of(block: Block, thing: Thing, at: vec3f, was: vec3f) -> vec3f {
    let turn = normalize(mix(block.start_turn, block.end_turn, step.end));
    let middle = mix(block.start, block.end, step.end);
    let own = turned(vec4f(-turn.xyz, turn.w), at - middle);
    let way = own - clamp(own, -block.half, block.half);
    let far = length(way);
    let near = block.radius + thing.thick;
    if far >= near {
        return at;
    }
    var out = way / max(far, 1e-9);
    var deep = near - far;
    if far <= 1e-9 {
        // In the box itself: out by the nearest side.
        let left = block.half - abs(own);
        var side = vec3f(0.0, 0.0, 1.0);
        if left.x <= left.y && left.x <= left.z {
            side = vec3f(1.0, 0.0, 0.0);
        } else if left.y <= left.z {
            side = vec3f(0.0, 1.0, 0.0);
        }
        out = side * select(1.0, -1.0, dot(own, side) < 0.0);
        deep = near + dot(left, side);
    }
    out = turned(turn, out);
    // How the place that it touches has gone on in this step.
    let turn_was = normalize(mix(block.start_turn, block.end_turn, step.start));
    let middle_was = mix(block.start, block.end, step.start);
    let moved = turned(turn, own) + middle - (turned(turn_was, own) + middle_was);
    let there = at + out * deep;
    let slid = there - was - moved;
    return there - (slid - out * dot(slid, out)) * thing.friction;
}

// Deeper than this it is not in the ground but under it, as below a table.
const DEEP = 0.3;

fn above(thing: Thing, at: vec3f, was: vec3f) -> vec3f {
    let own = at - thing.corner;
    let cell = clamp(own.xz / thing.cell - 0.5, vec2f(0.0), vec2f(f32(PATCH) - 1.001));
    let share = fract(cell);
    let first = vec2u(floor(cell));
    let index = thing.heights + first.y * PATCH + first.x;
    let a = heights[index];
    let b = heights[index + 1u];
    let c = heights[index + PATCH];
    let d = heights[index + PATCH + 1u];
    let level = mix(mix(a, b, share.x), mix(c, d, share.x), share.y);
    let slope = vec2f(mix(b - a, d - c, share.y), mix(c - a, d - b, share.x)) / thing.cell;
    let out = normalize(vec3f(-slope.x, 1.0, -slope.y));
    let deep = (level - own.y) * out.y + thing.thick;
    if deep <= 0.0 || deep > DEEP {
        return at;
    }
    let there = at + out * deep;
    let slid = there - was;
    return there - (slid - out * dot(slid, out)) * thing.friction;
}

@compute @workgroup_size(64)
fn keep(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= arrayLength(&places) || is_asleep(id.x) {
        return;
    }
    let thing = things[states[id.x].owner];
    let light = places[id.x].w;
    let was = states[id.x].was;
    var place = places[id.x].xyz + states[id.x].push;
    if light != 0.0 {
        for (var index = thing.blocks.x; index < thing.blocks.y; index++) {
            place = out_of(blocks[index], thing, place, was);
        }
        if thing.heights != NONE {
            place = above(thing, place, was);
        }
    }
    let goal = goals[id.x];
    let to = mix(goal.start, goal.end, step.end);
    place = mix(place, to, min(goal.pull * step.seconds * step.seconds, 1.0));
    let far = distance(place, to);
    if far > goal.room {
        place = to + (place - to) * (goal.room / far);
    }
    places[id.x] = vec4f(place, light);
    states[id.x].velocity = (place - was) / step.seconds;
}

@compute @workgroup_size(64)
fn face(@builtin(global_invocation_id) id: vec3u) {
    let count = arrayLength(&places);
    if id.x >= count || is_asleep(id.x) {
        return;
    }
    let place = places[id.x].xyz;
    var whole = vec3f(0.0);
    for (var pair = fans[id.x]; pair < fans[id.x + 1u]; pair++) {
        let two = count + 1u + 2u * pair;
        whole += cross(places[fans[two]].xyz - place, places[fans[two + 1u]].xyz - place);
    }
    let long = length(whole);
    states[id.x].face = select(vec3f(0.0), whole / long, long > 0.0);
}
