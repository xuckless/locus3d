//! The solver on the GPU, for all things at once: a crowd takes as many passes as one of it. What is asked of it here takes
//! place when the encoder is submitted.

use std::collections::HashMap;
use std::mem::size_of;
use std::num::NonZeroU64;
use std::ops::Range;

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Quat, UVec2, Vec2, Vec3};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBinding, BufferBindingType,
    BufferUsages, CommandEncoder, ComputePass, ComputePassDescriptor, ComputePipeline,
    ComputePipelineDescriptor, Device, PipelineCompilationOptions, PipelineLayoutDescriptor,
    ShaderModule, ShaderStages, include_wgsl,
};

use crate::{Around, Block, Goal, Groups, PATCH, Shape, Tick};

/// How many steps a tick can have.
pub const STEPS: u32 = 64;

/// As many particles, links or cells a dispatch takes together, as the shader has it.
const TOGETHER: u32 = 64;
/// How far apart the steps are in their buffer, and the groups in theirs: no GPU asks for more.
const STRIDE: usize = 256;
/// Particles in a bucket, as the shader has it.
const ROOM: usize = 8;
const NONE: u32 = u32::MAX;

/// The programs, made once.
pub struct Solver {
    own: BindGroupLayout,
    group: BindGroupLayout,
    draw: BindGroupLayout,
    strands: BindGroupLayout,
    begin: ComputePipeline,
    clear: ComputePipeline,
    /// One for each place in a bucket.
    enter: Vec<ComputePipeline>,
    go: ComputePipeline,
    links: ComputePipeline,
    cells: ComputePipeline,
    part: ComputePipeline,
    keep: ComputePipeline,
    face: ComputePipeline,
    dress: ComputePipeline,
    tear: ComputePipeline,
    strand: ComputePipeline,
}

fn layout(device: &Device, label: &str, writes: &[bool], begins_uniform: bool) -> BindGroupLayout {
    let storage = |write: &bool| BufferBindingType::Storage { read_only: !write };
    let uniform = begins_uniform.then_some(BufferBindingType::Uniform);
    let entries = (uniform.into_iter()).chain(writes.iter().map(storage));
    let entries: Vec<BindGroupLayoutEntry> = (0..)
        .zip(entries)
        .map(|(binding, ty)| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::COMPUTE,
            ty: BindingType::Buffer {
                ty,
                has_dynamic_offset: ty == BufferBindingType::Uniform,
                min_binding_size: None,
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

impl Solver {
    pub fn new(device: &Device) -> Self {
        let own = [true, true, false, false, false, false, false, true];
        let own = layout(device, "soft", &own, true);
        let group = layout(device, "soft group", &[true], false);
        let draw = [false, false, false, true, false, false, true];
        let draw = layout(device, "soft draw", &draw, true);
        let strands = [false, false, false, false, false, false, true];
        let strands = layout(device, "soft strands", &strands, true);
        let steps = device.create_shader_module(include_wgsl!("solver.wgsl"));
        let shows = device.create_shader_module(include_wgsl!("draw.wgsl"));
        let hair = device.create_shader_module(include_wgsl!("strands.wgsl"));
        let program = |name: &str, shader: &ShaderModule, layouts: &[&BindGroupLayout], slot| {
            let layouts: Vec<Option<&BindGroupLayout>> =
                layouts.iter().copied().map(Some).collect();
            let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(name),
                bind_group_layouts: &layouts,
                ..Default::default()
            });
            let slot: Option<(&str, f64)> = slot;
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
                module: shader,
                entry_point: Some(name),
                compilation_options: PipelineCompilationOptions {
                    constants: slot.as_slice(),
                    ..Default::default()
                },
                cache: None,
            })
        };
        let alone = |name| program(name, &steps, &[&own], None);
        let with_group = |name| program(name, &steps, &[&own, &group], None);
        let enter = |slot| program("enter", &steps, &[&own], Some(("SLOT", slot as f64)));
        Self {
            begin: alone("begin"),
            clear: alone("clear"),
            enter: (0..ROOM).map(enter).collect(),
            go: alone("go"),
            links: with_group("hold_links"),
            cells: with_group("hold_cells"),
            part: alone("part"),
            keep: alone("keep"),
            face: alone("face"),
            dress: program("dress", &shows, &[&draw], None),
            tear: program("tear", &shows, &[&draw], None),
            strand: program("strand", &hair, &[&strands], None),
            own,
            group,
            draw,
            strands,
        }
    }
}

/// These are as the shader has them.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Step {
    seconds: f32,
    from: f32,
    to: f32,
    unused: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct State {
    was: Vec3,
    owner: u32,
    velocity: Vec3,
    unused: [f32; 1],
    rest: Vec3,
    unused_too: f32,
    push: Vec3,
    unused_three: f32,
    before: Vec3,
    unused_four: f32,
    face: Vec3,
    unused_five: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Thing {
    turn: Quat,
    by: Vec3,
    start: u32,
    gravity: Vec3,
    drag: f32,
    wind: Vec3,
    calm: f32,
    gains: Vec3,
    unused: f32,
    corner: Vec3,
    cell: f32,
    friction: f32,
    thick: f32,
    apart: f32,
    tears: f32,
    blocks: [u32; 2],
    heights: u32,
    unused_too: u32,
}

/// Many soft things. When one comes or goes, a new crowd takes over from the old one.
pub struct Crowd {
    places: Buffer,
    states: Buffer,
    goals: Buffer,
    fans: Buffer,
    table: Buffer,
    links: Option<Kind>,
    cells: Option<Kind>,
    /// The particles of each thing.
    parts: Vec<Range<u32>>,
}

/// All links or all cells: the first groups of all things together are one group, and so on.
struct Kind {
    buffer: Buffer,
    groups: Vec<(BindGroup, u32)>,
    /// For each thing and each of its groups, where that is among all.
    starts: Vec<Vec<u32>>,
    sizes: Vec<Vec<u32>>,
}

impl Kind {
    /// Things that point at the particles of their own shape do so among all when `moved`.
    fn new<T: Pod>(
        device: &Device,
        solver: &Solver,
        all: &[&Groups<T>],
        moved: impl Fn(&T, usize) -> T,
    ) -> Option<Self> {
        let most = all.iter().map(|one| one.groups.len()).max().unwrap_or(0);
        let mut whole: Vec<T> = Vec::new();
        let mut starts = vec![Vec::new(); all.len()];
        let mut ranges = Vec::new();
        for group in 0..most {
            let begin = whole.len();
            for (thing, one) in all.iter().enumerate() {
                if let Some(range) = one.groups.get(group) {
                    starts[thing].push(whole.len() as u32);
                    whole.extend(one.all[range.clone()].iter().map(|own| moved(own, thing)));
                }
            }
            ranges.push(begin..whole.len());
            let each = STRIDE / size_of::<T>();
            whole.resize(whole.len().next_multiple_of(each), T::zeroed());
        }
        if whole.is_empty() {
            return None;
        }
        let buffer = filled(device, "soft groups", cast_slice(&whole));
        let bind = |range: Range<usize>| {
            let part = BufferBinding {
                buffer: &buffer,
                offset: (range.start * size_of::<T>()) as u64,
                size: NonZeroU64::new((range.len() * size_of::<T>()) as u64),
            };
            let bound = bind(device, &solver.group, [BindingResource::Buffer(part)]);
            (bound, range.len() as u32)
        };
        let sizes = |one: &&Groups<T>| one.groups.iter().map(|group| group.len() as u32).collect();
        Some(Self {
            groups: ranges.into_iter().map(bind).collect(),
            sizes: all.iter().map(sizes).collect(),
            starts,
            buffer,
        })
    }

    /// Where the one that is this among those of its thing is among all.
    fn find(&self, thing: usize, mut index: u32) -> u32 {
        let mut groups = self.starts[thing].iter().zip(&self.sizes[thing]);
        let found = groups.find_map(|(start, size)| match index < *size {
            true => Some(start + index),
            false => {
                index -= size;
                None
            }
        });
        found.expect("the thing has it")
    }
}

fn filled(device: &Device, label: &str, contents: &[u8]) -> Buffer {
    /// A binding may not be empty.
    const LEAST: [u8; 256] = [0; 256];
    device.create_buffer_init(&BufferInitDescriptor {
        label: Some(label),
        contents: if contents.is_empty() {
            &LEAST
        } else {
            contents
        },
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
    })
}

fn bind<'a>(
    device: &Device,
    layout: &BindGroupLayout,
    all: impl IntoIterator<Item = BindingResource<'a>>,
) -> BindGroup {
    let entries: Vec<BindGroupEntry> = (0..)
        .zip(all)
        .map(|(binding, resource)| BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&BindGroupDescriptor {
        label: Some("soft"),
        layout,
        entries: &entries,
    })
}

fn run(pass: &mut ComputePass, program: &ComputePipeline, count: u32) {
    pass.set_pipeline(program);
    pass.dispatch_workgroups(count.div_ceil(TOGETHER), 1, 1);
}

impl Crowd {
    /// The things of the crowd before it keep their places in the list, and further ones come after them. Those that are
    /// `kept` go on from where they were, the others begin anew.
    pub fn new(
        device: &Device,
        solver: &Solver,
        encoder: &mut CommandEncoder,
        shapes: &[&Shape],
        before: Option<(&Self, &[bool])>,
    ) -> Self {
        let mut parts: Vec<Range<u32>> = Vec::new();
        for shape in shapes {
            let start = parts.last().map_or(0, |last| last.end);
            parts.push(start..start + shape.particles.len() as u32);
        }
        let particles: Vec<[f32; 4]> = (shapes.iter())
            .flat_map(|shape| shape.particles.iter().map(|one| one.to_array()))
            .collect();
        let states: Vec<State> = (0..)
            .zip(shapes)
            .flat_map(|(owner, shape)| {
                shape.particles.iter().map(move |one| State {
                    owner,
                    rest: one.truncate(),
                    before: one.truncate(),
                    ..State::default()
                })
            })
            .collect();
        let fans = || {
            let of = |(shape, part): (&&Shape, &Range<u32>)| {
                let first = part.start;
                let moved = move |fan: &Vec<[u32; 2]>| -> Vec<[u32; 2]> {
                    fan.iter().map(|two| two.map(|one| one + first)).collect()
                };
                shape.fans.iter().map(moved).collect::<Vec<_>>()
            };
            shapes.iter().zip(&parts).flat_map(of)
        };
        let mut ends = 0;
        let mut fan_list = vec![0];
        fan_list.extend(fans().map(|fan| {
            ends += fan.len() as u32;
            ends
        }));
        fan_list.extend(fans().flatten().flatten());
        let links: Vec<_> = shapes.iter().map(|shape| &shape.links).collect();
        let cells: Vec<_> = shapes.iter().map(|shape| &shape.cells).collect();
        let links = Kind::new(device, solver, &links, |link, thing| crate::Link {
            ends: link.ends.map(|end| end + parts[thing].start),
            ..*link
        });
        let cells = Kind::new(device, solver, &cells, |cell, thing| crate::Cell {
            corners: cell.corners.map(|corner| corner + parts[thing].start),
            ..*cell
        });
        let buckets = (2 * particles.len()).next_power_of_two();
        let crowd = Self {
            places: filled(device, "soft places", cast_slice(&particles)),
            goals: filled(
                device,
                "soft goals",
                cast_slice(&vec![Goal::NONE; states.len()]),
            ),
            states: filled(device, "soft states", cast_slice(&states)),
            fans: filled(device, "soft fans", cast_slice(&fan_list)),
            table: filled(
                device,
                "soft table",
                cast_slice(&vec![NONE; buckets * ROOM]),
            ),
            links,
            cells,
            parts,
        };
        if let Some((old, kept)) = before {
            let both = 0..old.parts.len();
            for thing in both.filter(|thing| kept[*thing]) {
                crowd.take_over(encoder, old, thing);
            }
        }
        crowd
    }

    fn take_over(&self, encoder: &mut CommandEncoder, old: &Self, thing: usize) {
        let mut copy = |from: &Buffer, to: &Buffer, size: usize, starts: [u32; 2], count: u32| {
            let [from_start, to_start] = starts.map(|start| u64::from(start) * size as u64);
            let bytes = u64::from(count) * size as u64;
            encoder.copy_buffer_to_buffer(from, from_start, to, to_start, bytes);
        };
        let part = &self.parts[thing];
        let (starts, count) = ([part.start; 2], part.len() as u32);
        copy(
            &old.places,
            &self.places,
            size_of::<[f32; 4]>(),
            starts,
            count,
        );
        copy(&old.states, &self.states, size_of::<State>(), starts, count);
        // They know which are torn.
        if let (Some(old), Some(new)) = (&old.links, &self.links) {
            let starts = old.starts[thing].iter().zip(&new.starts[thing]);
            for ((from, to), count) in starts.zip(&new.sizes[thing]) {
                let size = size_of::<crate::Link>();
                copy(&old.buffer, &new.buffer, size, [*from, *to], *count);
            }
        }
    }

    /// Goes on by a tick, with what is around each thing and one goal for each of its particles. Of the steps it takes no
    /// more than `STEPS`.
    pub fn tick(
        &self,
        device: &Device,
        solver: &Solver,
        encoder: &mut CommandEncoder,
        tick: &Tick,
        all: &[(&Around, &[Goal])],
    ) {
        let steps = tick.steps.clamp(1, STEPS);
        let part = 1.0 / steps as f32;
        let mut step_bytes = vec![0; steps as usize * STRIDE];
        for (index, place) in (0..).zip(step_bytes.as_chunks_mut::<STRIDE>().0) {
            let step = Step {
                seconds: tick.seconds * part,
                from: index as f32 * part,
                to: (index + 1) as f32 * part,
                unused: 0.0,
            };
            place[..size_of::<Step>()].copy_from_slice(bytes_of(&step));
        }
        let mut blocks: Vec<Block> = Vec::new();
        let mut heights: Vec<f32> = Vec::new();
        let mut things: Vec<Thing> = Vec::new();
        for (around, _) in all {
            let ground = around.ground.as_ref();
            things.push(Thing {
                turn: around.carried.turn,
                by: around.carried.at,
                start: around.start as u32,
                gravity: around.gravity,
                drag: around.drag,
                wind: around.wind,
                calm: around.calm,
                gains: around.gains,
                unused: 0.0,
                corner: ground.map_or(Vec3::ZERO, |ground| ground.corner),
                cell: ground.map_or(1.0, |ground| ground.cell),
                friction: around.friction,
                thick: around.thick,
                apart: around.apart,
                tears: around.tears,
                blocks: [blocks.len(), blocks.len() + around.blocks.len()].map(|at| at as u32),
                heights: ground.map_or(NONE, |_| heights.len() as u32),
                unused_too: 0,
            });
            blocks.extend(&around.blocks);
            if let Some(ground) = ground {
                assert_eq!(ground.heights.len(), PATCH * PATCH, "a square of heights");
                heights.extend(&ground.heights);
            }
        }
        // Copied by the encoder, as several ticks may be in one.
        let goals: Vec<Goal> = all.iter().flat_map(|(_, goals)| *goals).copied().collect();
        let goals = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("soft news"),
            contents: cast_slice(&goals),
            usage: BufferUsages::COPY_SRC,
        });
        encoder.copy_buffer_to_buffer(&goals, 0, &self.goals, 0, self.goals.size());
        let step = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("soft steps"),
            contents: &step_bytes,
            usage: BufferUsages::UNIFORM,
        });
        let step = BufferBinding {
            buffer: &step,
            offset: 0,
            size: NonZeroU64::new(size_of::<Step>() as u64),
        };
        let news = [
            filled(device, "soft things", cast_slice(&things)),
            filled(device, "soft blocks", cast_slice(&blocks)),
            filled(device, "soft heights", cast_slice(&heights)),
        ];
        let kept = [&self.places, &self.states, &self.fans, &self.goals];
        let buffers = kept.into_iter().chain(&news).chain([&self.table]);
        let buffers = buffers.map(|buffer| buffer.as_entire_binding());
        let own = [BindingResource::Buffer(step)].into_iter().chain(buffers);
        let own = bind(device, &solver.own, own);

        let count = self.parts.last().map_or(0, |last| last.end);
        let part_too = all.iter().any(|(around, _)| around.apart > 0.0);
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("soft"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, &own, &[0]);
        run(&mut pass, &solver.begin, count);
        run(&mut pass, &solver.face, count);
        if part_too {
            let slots = (self.table.size() / 4) as u32;
            run(&mut pass, &solver.clear, slots);
            for enter in &solver.enter {
                run(&mut pass, enter, count);
            }
        }
        for step in 0..steps {
            pass.set_bind_group(0, &own, &[step * STRIDE as u32]);
            run(&mut pass, &solver.go, count);
            for (program, kind) in [(&solver.links, &self.links), (&solver.cells, &self.cells)] {
                for (group, count) in kind.iter().flat_map(|kind| &kind.groups) {
                    pass.set_bind_group(1, group, &[]);
                    run(&mut pass, program, *count);
                }
            }
            if part_too {
                run(&mut pass, &solver.part, count);
            }
            run(&mut pass, &solver.keep, count);
        }
        run(&mut pass, &solver.face, count);
    }

    /// Where the particles of a thing are, four numbers each, for those that read them.
    pub fn places(&self, thing: usize) -> (&Buffer, Range<u64>) {
        let part = &self.parts[thing];
        let size = size_of::<[f32; 4]>() as u64;
        (
            &self.places,
            u64::from(part.start) * size..u64::from(part.end) * size,
        )
    }

    /// Puts the particles of a thing into the mesh that shows it.
    pub fn draw(&self, device: &Device, solver: &Solver, pass: &mut ComputePass, draw: &Draw) {
        let Dress { corners, triangles } = draw.dress;
        let about = About {
            local: draw.local,
            share: draw.share,
            first: self.parts[draw.thing].start,
            corner: draw.first_corner,
            index: draw.first_index,
            layout: draw.layout,
        };
        let about = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("soft draw"),
            contents: bytes_of(&about),
            usage: BufferUsages::UNIFORM,
        });
        let Some(links) = &self.links else {
            return;
        };
        let all = [
            &about,
            &self.places,
            &self.states,
            corners,
            draw.vertices,
            &links.buffer,
            triangles,
            draw.indices,
        ];
        let all = all.map(|buffer| buffer.as_entire_binding());
        pass.set_bind_group(0, &bind(device, &solver.draw, all), &[0]);
        run(
            pass,
            &solver.dress,
            (corners.size() / size_of::<Corner>() as u64) as u32,
        );
        if draw.tears {
            run(
                pass,
                &solver.tear,
                (triangles.size() / size_of::<Triangle>() as u64) as u32,
            );
        }
    }

    /// Puts strands into the mesh that shows them.
    pub fn draw_strands(
        &self,
        device: &Device,
        solver: &Solver,
        pass: &mut ComputePass,
        draw: &DrawStrands,
    ) {
        let about = AboutStrands {
            local: draw.local,
            eye: draw.eye,
            share: draw.share.unwrap_or(0.0),
            first: self.parts[draw.thing].start,
            corner: draw.first_corner,
            layout: draw.layout,
            free: if draw.share.is_some() { 1.0 } else { 0.0 },
            width: draw.width,
            pixel: draw.pixel,
            unused: [0.0; 3],
        };
        let about = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("soft draw"),
            contents: bytes_of(&about),
            usage: BufferUsages::UNIFORM,
        });
        let Tress { strands, points } = draw.tress;
        let all = [
            &about,
            &self.places,
            &self.states,
            &self.goals,
            strands,
            points,
            &filled(device, "soft bones", cast_slice(draw.bones)),
            draw.vertices,
        ];
        let all = all.map(|buffer| buffer.as_entire_binding());
        pass.set_bind_group(0, &bind(device, &solver.strands, all), &[0]);
        let count = strands.size() / size_of::<Strand>() as u64;
        run(pass, &solver.strand, count as u32);
    }

    /// Makes what `draw` needs of a mesh: for each of its corners which particle that is, and its triangles.
    pub fn dress(
        &self,
        device: &Device,
        thing: usize,
        shape: &Shape,
        corners: &[Corner],
        triangles: &[[u32; 3]],
    ) -> Dress {
        let sides: HashMap<[u32; 2], u32> = (0..)
            .zip(&shape.links.all)
            .map(|(at, link)| (link.ends, at))
            .collect();
        let kind = self.links.as_ref();
        let with_links = triangles.iter().map(|own| {
            let [a, b, c] = own.map(|corner| corners[corner as usize].particle);
            let links = [[a, b], [b, c], [c, a]].map(|[a, b]| {
                let at = sides.get(&[a.min(b), a.max(b)]);
                at.and_then(|at| Some(kind?.find(thing, *at))).unwrap_or(0)
            });
            Triangle {
                corners: *own,
                links,
            }
        });
        let with_links: Vec<Triangle> = with_links.collect();
        Dress {
            corners: filled(device, "soft corners", cast_slice(corners)),
            triangles: filled(device, "soft triangles", cast_slice(&with_links)),
        }
    }
}

/// A strand of hair.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Strand {
    /// Three of the thing's own strands, that it moves like, each for so much.
    pub guides: [u32; 3],
    unused: u32,
    pub shares: [f32; 3],
    unused_too: f32,
    /// What it grows on.
    pub bones: [u32; 4],
    pub weights: [f32; 4],
}

impl Strand {
    pub fn new(guides: [(u32, f32); 3], bones: [u32; 4], weights: [f32; 4]) -> Self {
        Self {
            guides: guides.map(|(guide, _)| guide),
            shares: guides.map(|(_, share)| share),
            bones,
            weights,
            ..Self::default()
        }
    }
}

/// Strands as the GPU has them, with `POINTS` points each. The particles of their thing are the points of the guides.
pub struct Tress {
    strands: Buffer,
    points: Buffer,
}

impl Tress {
    pub fn new(device: &Device, strands: &[Strand], points: &[Vec3]) -> Self {
        let points: Vec<[f32; 4]> = points.iter().map(|at| at.extend(1.0).to_array()).collect();
        Self {
            strands: filled(device, "soft strands", cast_slice(strands)),
            points: filled(device, "soft points", cast_slice(&points)),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct AboutStrands {
    local: Mat4,
    eye: Vec3,
    share: f32,
    first: u32,
    corner: u32,
    layout: Layout,
    free: f32,
    width: f32,
    pixel: f32,
    unused: [f32; 3],
}

/// What is asked of `Crowd::draw_strands`. Its mesh has for each point of each strand a corner to either side.
pub struct DrawStrands<'a> {
    pub thing: usize,
    pub tress: &'a Tress,
    /// From where the particles are to where the mesh is.
    pub local: Mat4,
    /// Where the bones are, as the mesh sees them.
    pub bones: &'a [Mat4],
    /// How much of the way from the tick before to the last one. None if there was none yet.
    pub share: Option<f32>,
    /// Who looks at it, as the mesh sees that, and how wide a pixel is a metre away.
    pub eye: Vec3,
    pub pixel: f32,
    pub width: f32,
    pub vertices: &'a Buffer,
    pub first_corner: u32,
    pub layout: Layout,
}

/// A corner of a mesh.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Corner {
    pub particle: u32,
    unused: u32,
    /// Two particles beside it, and how much of the way to each makes up its tangent.
    pub sides: UVec2,
    pub hand: f32,
    unused_too: f32,
    pub along: Vec2,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Triangle {
    corners: [u32; 3],
    links: [u32; 3],
}

impl Corner {
    /// One without a tangent.
    pub fn new(particle: u32) -> Self {
        Self {
            particle,
            sides: UVec2::splat(particle),
            hand: 1.0,
            ..Self::default()
        }
    }
}

/// How a mesh hangs on its thing.
pub struct Dress {
    corners: Buffer,
    triangles: Buffer,
}

/// Where the numbers of a corner are, and how many it has. None is `u32::MAX`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Layout {
    pub stride: u32,
    pub place: u32,
    pub normal: u32,
    pub tangent: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct About {
    local: Mat4,
    share: f32,
    first: u32,
    corner: u32,
    index: u32,
    layout: Layout,
}

/// What is asked of `Crowd::draw`.
pub struct Draw<'a> {
    pub thing: usize,
    pub dress: &'a Dress,
    /// From where the particles are to where the mesh is.
    pub local: Mat4,
    /// How much of the way from the tick before to the last one.
    pub share: f32,
    pub vertices: &'a Buffer,
    pub first_corner: u32,
    pub layout: Layout,
    /// Of 32 bits each.
    pub indices: &'a Buffer,
    pub first_index: u32,
    /// Triangles with a torn side are to vanish.
    pub tears: bool,
}
