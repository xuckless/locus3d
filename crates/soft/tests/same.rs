//! What both solvers make of the same things: each comes to rest where it has to, and the one on the GPU goes as the plain
//! one does. Needs a GPU, or a Vulkan driver that stands in for one, such as lavapipe.

use glam::{Vec3, Vec4Swizzles, vec3};
use locus_soft::{Capsule, Cell, Goal, Link, Shape, Tick, cpu, gpu};
use wgpu::{BufferDescriptor, BufferUsages, Device, MapMode, PollType, Queue};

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

    fn read(&self, soft: &gpu::Soft) -> Vec<Vec3> {
        let size = soft.places.size();
        let copy = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&soft.places, 0, &copy, 0, size);
        self.queue.submit([encoder.finish()]);
        copy.slice(..)
            .map_async(MapMode::Read, |done| done.unwrap());
        self.device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = copy.slice(..).get_mapped_range().unwrap();
        let places: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
        places.iter().map(|[x, y, z, _]| vec3(*x, *y, *z)).collect()
    }
}

/// Goals and capsules.
type Moves = (Vec<Goal>, Vec<Capsule>);

struct Scene {
    name: &'static str,
    shape: Shape,
    tick: Tick,
    /// Where things are at a tick.
    moves: fn(&Shape, u32) -> Moves,
    /// What is true once it is still.
    ends: fn(&Shape, &[Vec3]),
}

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

fn still(shape: &Shape, _: u32) -> Moves {
    (pinned(shape, Vec3::ZERO, Vec3::ZERO), Vec::new())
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

fn scenes() -> Vec<Scene> {
    let tick = Tick {
        calm: 1.0,
        ..Default::default()
    };
    vec![
        Scene {
            name: "a flag that hangs",
            shape: sheet(|x, _| x == 0),
            tick: Tick { steps: 16, ..tick },
            moves: still,
            ends: |shape, at| {
                assert!(stretch(shape, at) < 0.03, "{}", stretch(shape, at));
                let edge = (0..SIDE).map(|z| at[(z * SIDE + SIDE - 1) as usize].y);
                let lowest = edge.fold(0.0, f32::min);
                assert!((-1.56..-1.4).contains(&lowest), "{lowest}");
            },
        },
        Scene {
            name: "a sheet over a ball that comes up from below",
            shape: sheet(|x, z| (x == 0 || x == SIDE - 1) && (z == 0 || z == SIDE - 1)),
            tick,
            moves: |shape, tick| {
                let ball = |tick: u32| {
                    let up = (tick.min(120) as f32 / 120.0) * 1.2 - 1.6;
                    [vec3(0.75, up, 0.75).extend(0.3); 2]
                };
                let ball = Capsule {
                    from: ball(tick),
                    to: ball(tick + 1),
                };
                (still(shape, tick).0, vec![ball])
            },
            ends: |_, at| {
                let ball = vec3(0.75, -0.4, 0.75);
                let nearest = at
                    .iter()
                    .map(|place| place.distance(ball))
                    .fold(f32::MAX, f32::min);
                assert!((0.3..0.32).contains(&nearest), "{nearest}");
            },
        },
        Scene {
            name: "a cape on a back that walks off and stops, and may go no farther than so far from it",
            shape: sheet(|_, z| z == 0),
            tick,
            moves: |shape, tick| {
                let gone = |tick: u32| Vec3::X * tick.min(90) as f32 * 0.03;
                let mut goals = pinned(shape, gone(tick + 1), gone(tick));
                for (goal, one) in goals.iter_mut().zip(&shape.particles) {
                    if one.w != 0.0 {
                        let hangs = vec3(one.x, -one.z, 0.0);
                        (goal.from, goal.to, goal.room) =
                            (hangs + gone(tick), hangs + gone(tick + 1), 0.3);
                    }
                }
                (goals, Vec::new())
            },
            ends: |shape, at| {
                for (one, at) in shape.particles.iter().zip(at) {
                    let hangs = vec3(one.x + 2.7, -one.z, 0.0);
                    assert!(at.distance(hangs) < 0.31, "{at} for {hangs}");
                }
            },
        },
        Scene {
            name: "a jelly that hangs",
            shape: jelly(),
            tick,
            moves: still,
            ends: |shape, at| {
                let begun: Vec<Vec3> = shape.particles.iter().map(|one| one.xyz()).collect();
                let share = volume(shape, at) / volume(shape, &begun);
                assert!((0.97..1.03).contains(&share), "{share}");
                assert!(at[0].y < -0.003, "it gives way: {}", at[0]);
            },
        },
    ]
}

#[test]
fn both_solvers_go_the_same_way() {
    /// Ten seconds, by then all of it is still.
    const TICKS: u32 = 600;
    let gpu = Gpu::new();
    for scene in scenes() {
        let Scene {
            name, shape, tick, ..
        } = &scene;
        let run = |looks: &[u32]| {
            let mut plain = cpu::Soft::new(shape.clone());
            let mut fast = gpu::Soft::new(&gpu.device, &gpu.solver, shape);
            let mut seen = Vec::new();
            for index in 0..*looks.last().unwrap() {
                let (goals, capsules) = (scene.moves)(shape, index);
                plain.tick(tick, &goals, &capsules);
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                fast.tick(
                    &gpu.device,
                    &gpu.solver,
                    &mut encoder,
                    tick,
                    Some(&goals),
                    &capsules,
                );
                gpu.queue.submit([encoder.finish()]);
                if looks.contains(&(index + 1)) {
                    seen.push((plain.at.clone(), gpu.read(&fast)));
                }
            }
            seen
        };
        let looks = [1, 5, 20, TICKS];
        // After so many ticks no farther apart than this: roundings differ, and cloth makes much of little.
        let most = [1e-5, 1e-4, 2e-3, 0.02];
        let seen = run(&looks);
        for (((plain, fast), tick), most) in seen.iter().zip(looks).zip(most) {
            let apart = plain.iter().zip(fast).map(|(a, b)| a.distance(*b));
            let apart = apart.fold(0.0, f32::max);
            assert!(apart <= most, "{name}, tick {tick}: {apart}");
        }
        let (plain, fast) = seen.last().unwrap();
        println!("{name}");
        (scene.ends)(shape, plain);
        (scene.ends)(shape, fast);
        assert_eq!(run(&[20])[0], seen[2], "{name}: the same again");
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
