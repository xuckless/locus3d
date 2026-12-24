//! The solver without a GPU: the measure of the other one, step by step the same as `solver.wgsl`.

use glam::{Vec3, Vec4Swizzles};

use crate::{Capsule, Goal, Shape, Step, Tick};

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

impl Soft {
    pub fn new(shape: Shape) -> Self {
        let at: Vec<Vec3> = shape.particles.iter().map(|one| one.xyz()).collect();
        let mut soft = Self {
            before: at.clone(),
            velocity: vec![Vec3::ZERO; at.len()],
            faces: Vec::new(),
            at,
            shape,
        };
        soft.face();
        soft
    }

    /// `goals` are one for each particle, or none.
    pub fn tick(&mut self, tick: &Tick, goals: &[Goal], capsules: &[Capsule]) {
        self.before.clone_from(&self.at);
        for index in 0..tick.steps {
            let step = tick.step(index, capsules.len());
            let was = self.at.clone();
            self.go(&step);
            self.hold(&step);
            self.keep(&step, goals, capsules, &was);
        }
        self.face();
    }

    fn light(&self, index: u32) -> f32 {
        self.shape.particles[index as usize].w
    }

    fn go(&mut self, step: &Step) {
        for (index, at) in self.at.iter_mut().enumerate() {
            let velocity = &mut self.velocity[index];
            if self.shape.particles[index].w == 0.0 {
                *velocity = Vec3::ZERO;
            } else {
                let face = self.faces[index];
                let blown = face * face.dot(step.wind - *velocity) * step.drag;
                *velocity += (step.gravity + blown) * step.seconds;
                *velocity *= (1.0 - step.calm * step.seconds).max(0.0);
                *at += *velocity * step.seconds;
            }
        }
    }

    fn hold(&mut self, step: &Step) {
        let square = step.seconds * step.seconds;
        for link in &self.shape.links.all {
            let [a, b] = link.ends;
            let (light_a, light_b) = (self.light(a), self.light(b));
            let way = self.at[a as usize] - self.at[b as usize];
            let far = way.length();
            let light = light_a + light_b;
            if light == 0.0 || far < 1e-9 {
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

    fn keep(&mut self, step: &Step, goals: &[Goal], capsules: &[Capsule], was: &[Vec3]) {
        for (index, at) in self.at.iter_mut().enumerate() {
            for capsule in capsules {
                let [a0, b0] = capsule.from;
                let [a1, b1] = capsule.to;
                let (a, b) = (a0.lerp(a1, step.to), b0.lerp(b1, step.to));
                let along = (b - a).xyz();
                let share = (*at - a.xyz()).dot(along) / along.length_squared().max(1e-12);
                let share = share.clamp(0.0, 1.0);
                let middle = a.lerp(b, share);
                let away = *at - middle.xyz();
                let far = away.length();
                let near = middle.w + step.thick;
                if self.shape.particles[index].w == 0.0 || far >= near || far < 1e-9 {
                    continue;
                }
                let out = away / far;
                *at += out * (near - far);
                // How the place that it touches has gone on in this step.
                let earlier = a0.lerp(a1, step.from).lerp(b0.lerp(b1, step.from), share);
                let slid = *at - was[index] - (middle - earlier).xyz();
                *at -= (slid - out * slid.dot(out)) * step.friction;
            }
            if let Some(goal) = goals.get(index) {
                let to = goal.from.lerp(goal.to, step.to);
                let far = at.distance(to);
                if far > goal.room {
                    *at = to + (*at - to) * (goal.room / far);
                }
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
