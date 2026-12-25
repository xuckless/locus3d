//! What both solvers make of the same things: each comes to rest where it has to, and the one on the GPU goes as the plain
//! one does. Needs a GPU, or a Vulkan driver that stands in for one, such as lavapipe.

use std::ops::Range;

use glam::{Mat4, Quat, UVec2, Vec2, Vec3, Vec4Swizzles, vec3};
use locus_soft::{
    Around, Block, Cell, Goal, Ground, Link, PATCH, POINTS, Pose, Shape, Start, Tick, cpu, gpu,
};
use wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, MapMode, PollType, Queue};

struct Gpu {
    device: Device,
    queue: Queue,
    solver: gpu::Solver,
}

impl Gpu {
    fn new() -> Self {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let adapter = adapter.expect("a GPU, or lavapipe");
        let asked = wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&asked)).unwrap();
        Self {
            solver: gpu::Solver::new(&device),
            device,
            queue,
        }
    }

    fn read(&self, (places, range): (&Buffer, Range<u64>)) -> Vec<Vec3> {
        let size = range.end - range.start;
        let copy = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(places, range.start, &copy, 0, size);
        self.queue.submit([encoder.finish()]);
        copy.slice(..)
            .map_async(MapMode::Read, |done| done.unwrap());
        self.device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = copy.slice(..).get_mapped_range().unwrap();
        let places: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
        places.iter().map(|[x, y, z, _]| vec3(*x, *y, *z)).collect()
    }
}

/// What is around it and what its goals are.
type Moves = (Around, Vec<Goal>);

struct Scene {
    name: &'static str,
    shape: Shape,
    /// At a tick.
    moves: fn(&Shape, u32) -> Moves,
    /// How far the two may be apart after each of `LOOKS`: roundings differ, and cloth makes much of little.
    most: [f32; 4],
    /// What is true once it is still.
    ends: fn(&Shape, &[Vec3]),
}

/// After ten seconds all of it is still.
const LOOKS: [u32; 4] = [1, 5, 20, 600];
const CLOSE: [f32; 4] = [1e-5, 1e-4, 2e-3, 0.02];
/// For what folds one way or the other.
const FOLDS: [f32; 4] = [1e-5, 1e-4, 4e-3, f32::MAX];

const SIDE: u32 = 24;

/// A square metre and a half of cloth, level, with a corner in the middle of the world.
fn sheet(is_pinned: fn(u32, u32) -> bool) -> Shape {
    let corners = || (0..SIDE * SIDE).map(|index| (index % SIDE, index / SIDE));
    let places: Vec<Vec3> = corners()
        .map(|(x, z)| vec3(x as f32, 0.0, z as f32) * 1.5 / (SIDE - 1) as f32)
        .collect();
    let light: Vec<f32> = corners()
        .map(|(x, z)| if is_pinned(x, z) { 0.0 } else { 1500.0 })
        .collect();
    let squares = corners().filter(|(x, z)| x + 1 < SIDE && z + 1 < SIDE);
    let triangles: Vec<[u32; 3]> = squares
        .flat_map(|(x, z)| {
            let at = z * SIDE + x;
            [[at, at + SIDE, at + 1], [at + 1, at + SIDE, at + SIDE + 1]]
        })
        .collect();
    Shape::cloth(&places, &light, &triangles, [0.0, 1e-3]).unwrap()
}

fn pinned(shape: &Shape, by: Vec3, before: Vec3) -> Vec<Goal> {
    let goal = |one: &glam::Vec4| match one.w == 0.0 {
        true => Goal {
            from: one.xyz() + before,
            to: one.xyz() + by,
            ..Default::default()
        },
        false => Goal::NONE,
    };
    shape.particles.iter().map(goal).collect()
}

fn calm() -> Around {
    Around {
        calm: 1.0,
        ..Default::default()
    }
}

fn still(shape: &Shape, _: u32) -> Moves {
    (calm(), pinned(shape, Vec3::ZERO, Vec3::ZERO))
}

fn at(at: Vec3) -> Pose {
    Pose {
        at,
        turn: Quat::IDENTITY,
    }
}

fn corners(x: u32, z: u32) -> bool {
    (x == 0 || x == SIDE - 1) && (z == 0 || z == SIDE - 1)
}

/// A ball that comes up from below.
fn ball(shape: &Shape, tick: u32) -> Moves {
    let up = |tick: u32| at(vec3(0.75, (tick.min(120) as f32 / 120.0) * 1.2 - 1.6, 0.75));
    let ball = Block::new([up(tick), up(tick + 1)], Vec3::ZERO, 0.3);
    let around = Around {
        blocks: vec![ball],
        ..calm()
    };
    (around, still(shape, tick).1)
}

fn nearest(at: &[Vec3], to: Vec3) -> f32 {
    at.iter()
        .map(|place| place.distance(to))
        .fold(f32::MAX, f32::min)
}

/// How near the two nearest are to each other, that were not from the beginning.
fn closest(shape: &Shape, at: &[Vec3]) -> f32 {
    let far = |a: usize, b: usize| {
        (shape.particles[a] - shape.particles[b])
            .truncate()
            .length()
    };
    let mut near = f32::MAX;
    for a in 0..at.len() {
        for b in (a + 1..at.len()).filter(|b| far(a, *b) > 0.1) {
            near = near.min(at[a].distance(at[b]));
        }
    }
    near
}

/// How much longer or shorter the worst link is than it should be.
fn stretch(shape: &Shape, at: &[Vec3]) -> f32 {
    let tight = shape.links.all.iter().filter(|link| link.give == 0.0);
    let off = tight.map(|link| {
        let [a, b] = link.ends.map(|end| at[end as usize]);
        (a.distance(b) / link.length - 1.0).abs()
    });
    off.fold(0.0, f32::max)
}

fn volume(shape: &Shape, at: &[Vec3]) -> f32 {
    let of = |cell: &Cell| {
        let [a, b, c, d] = cell.corners.map(|corner| at[corner as usize]);
        (b - a).cross(c - a).dot(d - a).abs() / 6.0
    };
    shape.cells.all.iter().map(of).sum()
}

/// A cube of jelly with sides of 0.4, cut into five to each small cube, whose top is held.
fn jelly() -> Shape {
    const MANY: u32 = 4;
    const EDGE: u32 = MANY + 1;
    let corners =
        || (0..EDGE.pow(3)).map(|index| [index % EDGE, index / EDGE % EDGE, index / EDGE / EDGE]);
    let at = |[x, y, z]: [u32; 3]| x + EDGE * (y + EDGE * z);
    let particles: Vec<glam::Vec4> = corners()
        .map(|[x, y, z]| {
            let light = if y == MANY { 0.0 } else { 20.0 };
            (vec3(x as f32, y as f32, z as f32) * 0.1).extend(light)
        })
        .collect();
    let mut cells = Vec::new();
    for [x, y, z] in corners().filter(|corner| corner.iter().all(|one| *one < MANY)) {
        // Cubes beside each other are cut the other way, so that their cuts meet.
        let flip = (x + y + z) % 2;
        let corner = |bits: u32| {
            let bits = bits ^ flip;
            at([x + (bits & 1), y + (bits >> 1 & 1), z + (bits >> 2 & 1)])
        };
        let cut = [
            [0, 3, 5, 6],
            [1, 0, 3, 5],
            [2, 0, 3, 6],
            [4, 0, 5, 6],
            [7, 3, 5, 6],
        ];
        cells.extend(cut.map(|four| four.map(corner)));
    }
    let place = |corner: u32| particles[corner as usize].xyz();
    let cells: Vec<Cell> = cells
        .into_iter()
        .map(|corners| {
            let [a, b, c, d] = corners.map(place);
            Cell {
                corners,
                volume: (b - a).cross(c - a).dot(d - a) / 6.0,
                give: 0.0,
                unused: [0.0; 2],
            }
        })
        .collect();
    let mut links: Vec<Link> = Vec::new();
    for cell in &cells {
        for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
            let [a, b] = [cell.corners[a], cell.corners[b]];
            let ends = [a.min(b), a.max(b)];
            if links.iter().all(|link| link.ends != ends) {
                links.push(Link {
                    ends,
                    length: place(a).distance(place(b)),
                    give: 3e-3,
                });
            }
        }
    }
    Shape::new(particles, &links, &cells, &[]).unwrap()
}

const FLOOR: f32 = -0.5;

fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            name: "a flag that hangs",
            shape: sheet(|x, _| x == 0),
            moves: still,
            most: CLOSE,
            ends: |shape, at| {
                assert!(stretch(shape, at) < 0.03, "{}", stretch(shape, at));
                let edge = (0..SIDE).map(|z| at[(z * SIDE + SIDE - 1) as usize].y);
                let lowest = edge.fold(0.0, f32::min);
                assert!((-1.56..-1.4).contains(&lowest), "{lowest}");
            },
        },
        Scene {
            name: "a flag in the wind",
            shape: sheet(|x, _| x == 0),
            moves: |shape, tick| {
                let around = Around {
                    wind: vec3(12.0, 0.0, 4.0),
                    drag: 4.0,
                    ..calm()
                };
                (around, still(shape, tick).1)
            },
            most: FOLDS,
            ends: |_, at| {
                let end: Vec3 = (0..SIDE).map(|z| at[(z * SIDE + SIDE - 1) as usize]).sum();
                let end = end / SIDE as f32;
                assert!(end.x > 0.7 && end.y > -1.2, "{end}");
            },
        },
        Scene {
            name: "a sheet over a ball that comes up from below",
            shape: sheet(corners),
            moves: ball,
            most: CLOSE,
            ends: |_, at| {
                let nearest = nearest(at, vec3(0.75, -0.4, 0.75));
                assert!((0.3..0.32).contains(&nearest), "{nearest}");
            },
        },
        Scene {
            name: "a sheet that the ball tears",
            shape: sheet(corners),
            moves: |shape, tick| {
                let (mut around, goals) = ball(shape, tick);
                around.tears = 1.05;
                (around, goals)
            },
            most: [1e-5, 1e-4, f32::MAX, f32::MAX],
            ends: |shape, at| assert!(stretch(shape, at) > 0.5, "{}", stretch(shape, at)),
        },
        Scene {
            name: "a sheet that falls over a crate and onto the ground, and lies on itself",
            shape: sheet(|_, _| false),
            moves: |shape, _| {
                let crate_at = Pose {
                    at: vec3(0.6, FLOOR + 0.15, 0.7),
                    turn: Quat::from_rotation_y(0.5),
                };
                let around = Around {
                    blocks: vec![Block::new([crate_at; 2], vec3(0.2, 0.15, 0.1), 0.0)],
                    ground: Some(Ground {
                        corner: vec3(-1.0, FLOOR, -1.0),
                        cell: 0.25,
                        heights: vec![0.0; PATCH * PATCH],
                    }),
                    thick: 0.01,
                    apart: 0.03,
                    friction: 0.6,
                    ..calm()
                };
                (around, vec![Goal::NONE; shape.particles.len()])
            },
            most: FOLDS,
            ends: |shape, at| {
                let lowest = at.iter().map(|at| at.y).fold(f32::MAX, f32::min);
                assert!((FLOOR..FLOOR + 0.02).contains(&lowest), "{lowest}");
                let highest = at.iter().map(|at| at.y).fold(f32::MIN, f32::max);
                assert!((FLOOR + 0.3..FLOOR + 0.36).contains(&highest), "{highest}");
                assert!(closest(shape, at) > 0.015, "{}", closest(shape, at));
            },
        },
        Scene {
            name: "a cape on a back that walks off and stops, and may go no farther than so far from it",
            // It begins where it hangs. Begun level, its first step threw it two metres, at 1000 m/s and more, and so
            // much makes of the last bit of a number what drivers give differently: the plain solver moved by a millionth
            // of a metre then went 0.2 mm from itself in 5 ticks.
            shape: {
                let mut cape = sheet(|_, z| z == 0);
                for one in &mut cape.particles {
                    (one.y, one.z) = (-one.z, 0.0);
                }
                cape
            },
            moves: |shape, tick| {
                let gone = |tick: u32| Vec3::X * tick.min(90) as f32 * 0.03;
                let mut goals = pinned(shape, gone(tick + 1), gone(tick));
                for (goal, one) in goals.iter_mut().zip(&shape.particles) {
                    if one.w != 0.0 {
                        (goal.from, goal.to, goal.room) =
                            (one.xyz() + gone(tick), one.xyz() + gone(tick + 1), 0.3);
                    }
                }
                (calm(), goals)
            },
            most: CLOSE,
            ends: |shape, at| {
                for (one, at) in shape.particles.iter().zip(at) {
                    let hangs = vec3(one.x + 2.7, one.y, 0.0);
                    assert!(at.distance(hangs) < 0.31, "{at} for {hangs}");
                }
            },
        },
        Scene {
            name: "a flag that is put somewhere else, turned, and sleeps for a while",
            shape: sheet(|x, _| x == 0),
            moves: |shape, tick| {
                const AWAY: Vec3 = vec3(50.0, 3.0, 0.0);
                let turn = Quat::from_rotation_y(1.0);
                let there = |one: Vec3| turn * one + AWAY;
                let mut goals = still(shape, tick).1;
                for goal in goals
                    .iter_mut()
                    .filter(|goal| tick >= 300 && goal.room == 0.0)
                {
                    (goal.from, goal.to) = (there(goal.from), there(goal.to));
                }
                let mut around = calm();
                around.start = if (280..300).contains(&tick) {
                    Start::Asleep
                } else {
                    Start::Goes
                };
                if tick == 300 {
                    around.carried = Pose { at: AWAY, turn };
                }
                (around, goals)
            },
            most: CLOSE,
            ends: |shape, at| {
                assert!(stretch(shape, at) < 0.03, "{}", stretch(shape, at));
                assert!(at[0].distance(vec3(50.0, 3.0, 0.0)) < 1e-3, "{}", at[0]);
            },
        },
        Scene {
            name: "a strand in the wind that is drawn to where it was",
            shape: Shape::new(vec![Vec3::X.extend(1.0)], &[], &[], &[]).unwrap(),
            moves: |_, tick| {
                let mut around = Around {
                    wind: Vec3::X * 5.0,
                    drag: 4.0,
                    ..calm()
                };
                // At first it is carried along in part.
                if tick < 10 {
                    around.carried.turn = Quat::from_rotation_y(0.02);
                    around.gains = Vec3::Z * 0.1;
                }
                let goal = Goal {
                    from: Vec3::X,
                    to: Vec3::X,
                    pull: 100.0,
                    ..Goal::NONE
                };
                (around, vec![goal])
            },
            most: CLOSE,
            ends: |_, at| {
                let right = vec3(1.2, -0.0981, 0.0);
                assert!(at[0].distance(right) < 2e-3, "{}, not {right}", at[0]);
            },
        },
        Scene {
            name: "a jelly that hangs",
            shape: jelly(),
            moves: still,
            most: CLOSE,
            ends: |shape, at| {
                let begun: Vec<Vec3> = shape.particles.iter().map(|one| one.xyz()).collect();
                let share = volume(shape, at) / volume(shape, &begun);
                assert!((0.97..1.03).contains(&share), "{share}");
                assert!(at[0].y < -0.003, "it gives way: {}", at[0]);
            },
        },
    ]
}

const TICK: Tick = Tick {
    seconds: 1.0 / 60.0,
    steps: 16,
};

/// All scenes at once on the GPU, and where their particles are after each of `looks`. At `change` another crowd takes
/// over, with one more thing.
fn crowd(gpu: &Gpu, scenes: &[Scene], looks: &[u32], change: u32) -> Vec<Vec<Vec<Vec3>>> {
    let (device, solver) = (&gpu.device, &gpu.solver);
    let mut shapes: Vec<&Shape> = scenes.iter().map(|scene| &scene.shape).collect();
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut crowd = gpu::Crowd::new(device, solver, &mut encoder, &shapes, None);
    let further = sheet(|_, _| true);
    let mut seen = Vec::new();
    for index in 0..*looks.last().unwrap() {
        if index == change {
            let kept = vec![true; shapes.len()];
            shapes.push(&further);
            let before = Some((&crowd, &kept[..]));
            crowd = gpu::Crowd::new(device, solver, &mut encoder, &shapes, before);
        }
        let of = scenes
            .iter()
            .map(|scene| (scene.moves)(&scene.shape, index));
        let mut all: Vec<Moves> = of.collect();
        if index >= change {
            all.push(still(&further, index));
        }
        let all: Vec<(&Around, &[Goal])> = all
            .iter()
            .map(|(around, goals)| (around, &goals[..]))
            .collect();
        crowd.tick(device, solver, &mut encoder, &TICK, &all);
        let done = std::mem::replace(
            &mut encoder,
            gpu.device.create_command_encoder(&Default::default()),
        );
        gpu.queue.submit([done.finish()]);
        if looks.contains(&(index + 1)) {
            seen.push(
                (0..scenes.len())
                    .map(|thing| gpu.read(crowd.places(thing)))
                    .collect(),
            );
        }
    }
    seen
}

#[test]
fn both_solvers_go_the_same_way() {
    let gpu = Gpu::new();
    let scenes = scenes();
    let fast = crowd(&gpu, &scenes, &LOOKS, 10);
    for (thing, scene) in scenes.iter().enumerate() {
        let mut plain = cpu::Soft::new(scene.shape.clone());
        for index in 0..LOOKS[3] {
            let (around, goals) = (scene.moves)(&scene.shape, index);
            plain.tick(&TICK, &around, &goals);
            let Some(look) = LOOKS.iter().position(|look| *look == index + 1) else {
                continue;
            };
            let apart = plain.at.iter().zip(&fast[look][thing]);
            let apart = apart.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
            println!("{}, tick {}: {apart}", scene.name, index + 1);
            assert!(apart <= scene.most[look]);
        }
        (scene.ends)(&scene.shape, &plain.at);
        (scene.ends)(&scene.shape, &fast[3][thing]);
    }
    let again = crowd(&gpu, &scenes, &[90], 10);
    assert!(
        again == crowd(&gpu, &scenes, &[90], 50),
        "the same again, whenever another one comes"
    );
}

#[test]
fn a_mesh_shows_the_particles_and_no_torn_triangle() {
    let gpu = Gpu::new();
    let square = [Vec3::ZERO, Vec3::Z, Vec3::X, Vec3::X + Vec3::Z];
    let triangles = [[0, 1, 2], [2, 1, 3]];
    let light = [0.0, 0.0, 0.0, 1000.0];
    let shape = Shape::cloth(&square, &light, &triangles, [0.0; 2]).unwrap();
    let before = sheet(corners);
    let (device, solver) = (&gpu.device, &gpu.solver);
    let mut encoder = device.create_command_encoder(&Default::default());
    // It is not the first, neither among the particles nor in the buffers of the mesh.
    let crowd = gpu::Crowd::new(device, solver, &mut encoder, &[&before, &shape], None);
    let mut around = still(&shape, 0).0;
    // The last one is thrown away, and with it goes the second triangle.
    (around.tears, around.gravity) = (1.5, Vec3::Y * 1e6);
    let first = still(&before, 0);
    let goals = still(&shape, 0).1;
    crowd.tick(
        device,
        solver,
        &mut encoder,
        &TICK,
        &[(&first.0, &first.1), (&around, &goals)],
    );
    let mesh = |label| {
        device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: 512,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    };
    let (vertices, indices) = (mesh("vertices"), mesh("indices"));
    let corner = |particle| {
        let mut corner = gpu::Corner::new(particle);
        corner.sides = UVec2::splat(if particle == 0 { 2 } else { 0 });
        corner.along = Vec2::X;
        corner
    };
    let draw = gpu::Draw {
        thing: 1,
        dress: &crowd.dress(device, 1, &shape, &[0, 1, 2, 3].map(corner), &triangles),
        local: Mat4::from_translation(Vec3::Y),
        share: 1.0,
        vertices: &vertices,
        first_corner: 1,
        layout: gpu::Layout {
            stride: 12,
            place: 0,
            normal: 4,
            tangent: 8,
        },
        indices: &indices,
        first_index: 4,
        tears: true,
    };
    let mut pass = encoder.begin_compute_pass(&Default::default());
    crowd.draw(device, solver, &mut pass, &draw);
    drop(pass);
    gpu.queue.submit([encoder.finish()]);
    let numbers = gpu.read((&vertices, 0..512));
    let rows = [
        ("places", numbers[3], Vec3::Y),
        ("of others", numbers[9], Vec3::X + Vec3::Y),
        ("normals", numbers[4], Vec3::Y),
        ("tangents", numbers[5], Vec3::X),
    ];
    for (what, found, right) in rows {
        assert!(found.distance(right) < 1e-3, "{what}: {found}, not {right}");
    }
    let indices = gpu.read((&indices, 0..48));
    let bits: Vec<u32> = indices
        .iter()
        .flat_map(|three| three.to_array().map(f32::to_bits))
        .collect();
    // They begin at the fifth, and of each four numbers it reads three.
    assert_eq!(bits[3..], [0, 1, 2, 2, 2, 0]);
}

#[test]
fn a_strand_goes_with_its_bone_and_its_guides() {
    let gpu = Gpu::new();
    let (device, solver) = (&gpu.device, &gpu.solver);
    let line: Vec<Vec3> = (0..POINTS).map(|at| Vec3::Y * at as f32).collect();
    let shape = Shape::new(
        line.iter().map(|at| at.extend(0.0)).collect(),
        &[],
        &[],
        &[],
    )
    .unwrap();
    let before = sheet(corners);
    let mut encoder = device.create_command_encoder(&Default::default());
    let crowd = gpu::Crowd::new(device, solver, &mut encoder, &[&before, &shape], None);
    // The guide is not where its bones have it.
    let mut goals = vec![Goal::NONE; POINTS];
    for (goal, at) in goals.iter_mut().zip(&line) {
        (goal.from, goal.to) = (*at - Vec3::X * 2.0, *at - Vec3::X);
    }
    let (first, asleep) = (
        still(&before, 0),
        Around {
            start: Start::Asleep,
            ..calm()
        },
    );
    let all: [(&Around, &[Goal]); 2] = [(&first.0, &first.1), (&asleep, &goals)];
    crowd.tick(device, solver, &mut encoder, &TICK, &all);
    gpu.queue.submit([encoder.finish()]);
    let guides = [(0, 0.5), (0, 0.25), (0, 0.25)];
    let strand = gpu::Strand::new(guides, [1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
    let grown: Vec<Vec3> = line.iter().map(|at| *at + Vec3::Z).collect();
    let tress = gpu::Tress::new(device, &[strand], &grown);
    let size = (1 + 2 * POINTS as u64) * 48;
    let rows = [
        // A guide that was in no tick moves nothing.
        (None, 0.0, Vec3::Y * 5.0),
        (Some(1.0), 0.0, Vec3::Y * 5.0 + Vec3::X),
        // Thinner than a pixel, it is a pixel wide.
        (None, 0.01, Vec3::Y * 5.0),
    ];
    for (share, pixel, moved) in rows {
        let vertices = device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let draw = gpu::DrawStrands {
            thing: 1,
            tress: &tress,
            local: Mat4::IDENTITY,
            bones: &[Mat4::ZERO, Mat4::from_translation(Vec3::Y * 5.0)],
            share,
            eye: vec3(0.0, 5.0, 100.0),
            pixel,
            width: 0.5,
            vertices: &vertices,
            first_corner: 1,
            layout: gpu::Layout {
                stride: 12,
                place: 0,
                normal: 4,
                tangent: 8,
            },
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_compute_pass(&Default::default());
        crowd.draw_strands(device, solver, &mut pass, &draw);
        drop(pass);
        gpu.queue.submit([encoder.finish()]);
        let numbers = gpu.read((&vertices, 0..size));
        for (point, at) in grown.iter().enumerate() {
            let [left, right] = [0, 1].map(|edge| numbers[3 * (1 + 2 * point + edge)]);
            let found = left.midpoint(right);
            assert!(
                found.distance(*at + moved) < 1e-3,
                "{found}, not {}",
                *at + moved
            );
            assert!(numbers[3 * (1 + 2 * point) + 2].distance(Vec3::Y) < 1e-3);
        }
        let wide = numbers[3].distance(numbers[6]);
        let right = (pixel * grown[0].distance(draw.eye - Vec3::Y * 5.0)).max(0.5);
        assert!((wide - right).abs() < 1e-2, "{wide}, not {right}");
    }
}

#[test]
fn a_shape_is_made_of_what_is_there() {
    let square = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z, Vec3::Z];
    let error =
        Shape::cloth(&square, &[1.0; 4], &[[0, 1, 2]], [0.0; 2]).map(|shape| shape.fans[3].len());
    assert_eq!(error, Ok(0));
    let link = Link {
        ends: [0, 4],
        length: 1.0,
        give: 0.0,
    };
    let error = Shape::new(square.map(|at| at.extend(1.0)).to_vec(), &[link], &[], &[]);
    assert_eq!(error.unwrap_err(), "there is no particle 4, only 4");

    let shape = sheet(|_, _| false);
    for group in &shape.links.groups {
        let mut ends: Vec<u32> = shape.links.all[group.clone()]
            .iter()
            .flat_map(|link| link.ends)
            .collect();
        let all = ends.len();
        ends.sort_unstable();
        ends.dedup();
        assert_eq!(ends.len(), all, "no two of a group share a particle");
    }
    let (places, of) = locus_soft::weld(&[Vec3::X, Vec3::Y, Vec3::X, Vec3::Z]);
    assert_eq!((places.len(), of), (3, vec![0, 1, 0, 2]));
}
