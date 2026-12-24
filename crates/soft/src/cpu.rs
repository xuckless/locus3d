//! The solver without a GPU: the measure of the other one, step by step the same as `solver.wgsl`.

use glam::{Quat, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles};

use crate::{Around, Block, Goal, Ground, PATCH, Shape, Start, Tick};

#[derive(Clone, Debug)]
pub struct Soft {
    shape: Shape,
    /// Where the particles are, and at the end of the tick before.
    pub at: Vec<Vec3>,
    pub before: Vec<Vec3>,
    velocity: Vec<Vec3>,
    /// Which way each faces.
    pub faces: Vec<Vec3>,
}

/// One of the small steps: how long it is, and how much of the tick is over before it and after it.
struct Step {
    seconds: f32,
    from: f32,
    to: f32,
}

impl Soft {
    pub fn new(shape: Shape) -> Self {
        let at: Vec<Vec3> = shape.particles.iter().map(|one| one.xyz()).collect();
        Self {
            before: at.clone(),
            velocity: vec![Vec3::ZERO; at.len()],
            faces: vec![Vec3::ZERO; at.len()],
            at,
            shape,
        }
    }

    /// `goals` are one for each particle.
    pub fn tick(&mut self, tick: &Tick, around: &Around, goals: &[Goal]) {
        let carried = around.carried;
        match around.start {
            Start::Asleep => return,
            Start::Goes => {
                for (at, velocity) in self.at.iter_mut().zip(&mut self.velocity) {
                    *at = carried.turn * *at + carried.at;
                    *velocity = carried.turn * *velocity + around.gains;
                }
            }
            Start::Anew => {
                self.at = goals.iter().map(|goal| goal.to).collect();
                self.velocity.fill(Vec3::ZERO);
            }
        }
        self.before.clone_from(&self.at);
        self.face();
        let part = 1.0 / tick.steps as f32;
        for index in 0..tick.steps {
            let step = Step {
                seconds: tick.seconds * part,
                from: index as f32 * part,
                to: (index + 1) as f32 * part,
            };
            let was = self.at.clone();
            self.go(&step, around);
            self.hold(&step, around);
            self.part(around);
            self.keep(&step, around, goals, &was);
        }
        self.face();
    }

    fn light(&self, index: u32) -> f32 {
        self.shape.particles[index as usize].w
    }

    fn go(&mut self, step: &Step, around: &Around) {
        for (index, at) in self.at.iter_mut().enumerate() {
            if self.shape.particles[index].w == 0.0 {
                continue;
            }
            let velocity = &mut self.velocity[index];
            let face = self.faces[index];
            // As air does, by the square of how fast it comes, but it takes nothing farther than along.
            let against = face.dot(around.wind - *velocity);
            let blown = match self.shape.fans[index].is_empty() {
                true => (around.wind - *velocity) * around.drag,
                false => face * against * (around.drag * against.abs()).min(1.0 / step.seconds),
            };
            *velocity += (around.gravity + blown) * step.seconds;
            *velocity *= (1.0 - around.calm * step.seconds).max(0.0);
            *at += *velocity * step.seconds;
        }
    }

    fn hold(&mut self, step: &Step, around: &Around) {
        let square = step.seconds * step.seconds;
        for index in 0..self.shape.links.all.len() {
            let link = self.shape.links.all[index];
            let [a, b] = link.ends;
            let (light_a, light_b) = (self.light(a), self.light(b));
            let way = self.at[a as usize] - self.at[b as usize];
            let far = way.length();
            let light = light_a + light_b;
            if light == 0.0 || far < 1e-9 || link.length < 0.0 {
                continue;
            }
            if around.tears > 0.0 && far > link.length * around.tears {
                self.shape.links.all[index].length = -1.0;
                continue;
            }
            let push = way / far * (link.length - far) / (light + link.give / square);
            self.at[a as usize] += push * light_a;
            self.at[b as usize] -= push * light_b;
        }
        for cell in &self.shape.cells.all {
            let [a, b, c, d] = cell.corners.map(|corner| self.at[corner as usize]);
            let ways = [
                (d - b).cross(c - b),
                (c - a).cross(d - a),
                (d - a).cross(b - a),
                (b - a).cross(c - a),
            ]
            .map(|way| way / 6.0);
            let lights = cell.corners.map(|corner| self.light(corner));
            let each = ways.iter().zip(lights);
            let light: f32 = each.map(|(way, light)| way.length_squared() * light).sum();
            if light == 0.0 {
                continue;
            }
            let volume = (b - a).cross(c - a).dot(d - a) / 6.0;
            let push = (cell.volume - volume) / (light + cell.give / square);
            for ((corner, way), light) in cell.corners.iter().zip(ways).zip(lights) {
                self.at[*corner as usize] += way * push * light;
            }
        }
    }

    /// Particles that are too near to each other go apart, all at once.
    fn part(&mut self, around: &Around) {
        if around.apart == 0.0 {
            return;
        }
        let now = self.at.clone();
        for (index, at) in self.at.iter_mut().enumerate() {
            let own = self.shape.particles[index];
            let (mut whole, mut count) = (Vec3::ZERO, 0);
            for (other, there) in now.iter().enumerate() {
                let way = now[index] - there;
                let far = way.length();
                let near =
                    (around.apart).min(own.xyz().distance(self.shape.particles[other].xyz()));
                let light = own.w + self.shape.particles[other].w;
                if other != index && light > 0.0 && far < near && far > 1e-9 {
                    whole += way / far * (near - far) * own.w / light;
                    count += 1;
                }
            }
            *at += whole / count.max(1) as f32;
        }
    }

    fn keep(&mut self, step: &Step, around: &Around, goals: &[Goal], was: &[Vec3]) {
        for (index, at) in self.at.iter_mut().enumerate() {
            if self.shape.particles[index].w != 0.0 {
                for block in &around.blocks {
                    *at = out_of(block, around, step, *at, was[index]);
                }
                if let Some(ground) = &around.ground {
                    *at = above(ground, around, *at, was[index]);
                }
            }
            let goal = goals[index];
            let to = goal.from.lerp(goal.to, step.to);
            *at = at.lerp(to, (goal.pull * step.seconds * step.seconds).min(1.0));
            let far = at.distance(to);
            if far > goal.room {
                *at = to + (*at - to) * (goal.room / far);
            }
            self.velocity[index] = (*at - was[index]) / step.seconds;
        }
    }

    fn face(&mut self) {
        let face = |(index, fan): (usize, &Vec<[u32; 2]>)| {
            let at = self.at[index];
            let sides = fan
                .iter()
                .map(|two| two.map(|other| self.at[other as usize] - at));
            let whole: Vec3 = sides.map(|[a, b]| a.cross(b)).sum();
            whole.normalize_or_zero()
        };
        self.faces = self.shape.fans.iter().enumerate().map(face).collect();
    }
}

fn out_of(block: &Block, around: &Around, step: &Step, at: Vec3, was: Vec3) -> Vec3 {
    let pose = |share: f32| {
        let ends = [block.from_turn, block.to_turn].map(Vec4::from);
        let turn = Quat::from_vec4(ends[0].lerp(ends[1], share));
        (block.from.lerp(block.to, share), turn.normalize())
    };
    let (middle, turn) = pose(step.to);
    let own = turn.conjugate() * (at - middle);
    let core = own.clamp(-block.half, block.half);
    let way = own - core;
    let far = way.length();
    let near = block.radius + around.thick;
    if far >= near {
        return at;
    }
    let (out, deep) = if far > 1e-9 {
        (way / far, near - far)
    } else {
        // In the box itself: out by the nearest side.
        let left = block.half - own.abs();
        let side = if left.x <= left.y && left.x <= left.z {
            Vec3::X
        } else if left.y <= left.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let sign = if own.dot(side) < 0.0 { -1.0 } else { 1.0 };
        (side * sign, near + left.dot(side))
    };
    let out = turn * out;
    // How the place that it touches has gone on in this step.
    let (middle_was, turn_was) = pose(step.from);
    let moved = turn * own + middle - (turn_was * own + middle_was);
    let at = at + out * deep;
    let slid = at - was - moved;
    at - (slid - out * slid.dot(out)) * around.friction
}

fn above(ground: &Ground, around: &Around, at: Vec3, was: Vec3) -> Vec3 {
    /// Deeper than this it is not in the ground but under it, as below a table.
    const DEEP: f32 = 0.3;
    let own = at - ground.corner;
    let cell = (own.xz() / ground.cell - 0.5)
        .clamp(glam::Vec2::ZERO, glam::Vec2::splat(PATCH as f32 - 1.001));
    let share = cell.fract();
    let first = cell.floor().as_usizevec2();
    let height = |x: usize, z: usize| ground.heights[(first.y + z) * PATCH + first.x + x];
    let (a, b, c, d) = (height(0, 0), height(1, 0), height(0, 1), height(1, 1));
    let level =
        (a + (b - a) * share.x) + ((c + (d - c) * share.x) - (a + (b - a) * share.x)) * share.y;
    let slope_x = ((b - a) + ((d - c) - (b - a)) * share.y) / ground.cell;
    let slope_z = ((c - a) + ((d - b) - (c - a)) * share.x) / ground.cell;
    let out = Vec3::new(-slope_x, 1.0, -slope_z).normalize();
    let deep = (level - own.y) * out.y + around.thick;
    if deep <= 0.0 || deep > DEEP {
        return at;
    }
    let at = at + out * deep;
    let slid = at - was;
    at - (slid - out * slid.dot(out)) * around.friction
}
