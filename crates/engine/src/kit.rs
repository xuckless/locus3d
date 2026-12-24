//! Building from pieces: sockets that meet, the steps of the gizmo, putting things down, and making a scene file of what was
//! put together.

use std::collections::BTreeSet;
use std::f32::consts::PI;
use std::fs;
use std::path::Path;

use bevy::prelude::*;
use locus_protocol::{Command, CommandError, Id, Reply, Steps};
use serde_json::json;

use crate::author::Authored;
use crate::cameras::{self, place};
use crate::cells::{Cell, Cells};
use crate::edit::{self, Gesture, Records, Saved};
use crate::ids::{Ids, SceneId, owner};
use crate::instance::inner_id;
use crate::script::{Project, inside};
use crate::{look, scene, signal};

/// Where pieces of a kit meet: a wall and the next one, a doorway and its door. It stands on the border of its piece, as an
/// entity of its own below it, with its Z axis pointing out and its Y axis up. In Blender that is an empty whose front (-Y)
/// points out.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Transform, Visibility)]
pub struct Socket {
    /// Only sockets of one kind meet, such as "wall".
    pub kind: String,
}

/// The gizmo's.
#[derive(Resource, Default)]
pub struct Stepping(pub Steps);

/// Sockets nearer than this, in metres, have met.
const MET: f32 = 0.01;
/// How near a free socket has to come to jump to another, in metres.
const NEAR: f32 = 0.3;

pub fn take_steps(world: &mut World, steps: Steps) -> Result<(), CommandError> {
    let sizes = [steps.metres, steps.degrees, steps.scale];
    if !sizes.iter().all(|size| size.is_finite() && *size >= 0.0) {
        return Err(CommandError::BadValue(
            "a step is 0, for none, or above".into(),
        ));
    }
    world.insert_resource(Stepping(steps));
    Ok(())
}

struct Port {
    socket: Id,
    kind: String,
    at: Transform,
    piece: Id,
}

/// The piece that an entity is of.
fn piece(world: &World, id: Id) -> Result<Id, CommandError> {
    let entity = world.resource::<Ids>().get(id);
    let entity = entity.ok_or(CommandError::NoEntity(id))?;
    if let Some(inner) = entity.inner(world) {
        return Ok(inner.instance);
    }
    let socket = (entity.whole()).filter(|entity| world.get::<Socket>(*entity).is_some());
    let above = socket.and_then(|socket| world.get::<ChildOf>(socket));
    let above = above.and_then(|above| owner(world, above.parent()));
    let Some(above) = above else { return Ok(id) };
    let inner = (world.resource::<Ids>().get(above)).and_then(|above| above.inner(world));
    Ok(inner.map_or(above, |inner| inner.instance))
}

/// All sockets of the scene.
fn ports(world: &mut World) -> Vec<Port> {
    let mut found = world.query::<(Entity, &SceneId, &Socket)>();
    let found: Vec<(Entity, Id, String)> = (found.iter(world))
        .map(|(entity, id, socket)| (entity, id.0, socket.kind.clone()))
        .collect();
    let port = |(entity, socket, kind)| {
        Some(Port {
            socket,
            kind,
            at: place(world, entity).compute_transform(),
            piece: piece(world, socket).ok()?,
        })
    };
    let mut ports: Vec<Port> = found.into_iter().filter_map(port).collect();
    ports.sort_by_key(|port| port.socket);
    ports
}

/// The nearest pair of a socket of one piece and one of others that `fits`.
fn nearest<'a>(
    ports: &'a [Port],
    moves: &dyn Fn(&Port) -> bool,
    stays: &dyn Fn(&Port) -> bool,
) -> Option<(&'a Port, &'a Port, f32)> {
    let pairs = ports.iter().filter(|port| moves(port)).flat_map(|one| {
        let others = ports.iter().filter(|port| stays(port));
        let others = others.filter(move |other| other.piece != one.piece && other.kind == one.kind);
        others.map(move |other| {
            (
                one,
                other,
                one.at.translation.distance(other.at.translation),
            )
        })
    });
    pairs.min_by(|a, b| a.2.total_cmp(&b.2))
}

/// Whether another piece is there already, but for one that moves.
fn is_free(ports: &[Port], port: &Port, moves: Id) -> bool {
    ports.iter().all(|other| {
        other.piece == port.piece
            || other.piece == moves
            || other.at.translation.distance(port.at.translation) > MET
    })
}

/// Puts the piece of one socket where it meets the other.
fn meet(world: &mut World, one: &Port, other: &Port) {
    let Some(piece) = world.resource::<Ids>().whole(one.piece) else {
        return;
    };
    let now = place(world, piece).compute_transform();
    // Its Z axis into the other's.
    let turned = other.at.rotation * Quat::from_rotation_y(PI);
    let turn = turned * one.at.rotation.inverse();
    let to = Transform {
        translation: other.at.translation + turn * (now.translation - one.at.translation),
        rotation: (turn * now.rotation).normalize(),
        scale: now.scale,
    };
    cameras::put(world, piece, to);
}

pub fn join(
    world: &mut World,
    id: Id,
    to: Id,
    gesture: Option<Gesture>,
) -> Result<(), CommandError> {
    let (mover, stayer) = (piece(world, id)?, piece(world, to)?);
    if mover == stayer {
        return Err(CommandError::BadValue(format!(
            "both are of the same piece, entity {}",
            mover.0
        )));
    }
    let ports = ports(world);
    // One that is named is meant, whatever is there.
    let of = |named: Id, piece: Id| {
        let is_named = ports.iter().any(|port| port.socket == named);
        let ports = &ports;
        move |port: &Port| match is_named {
            true => port.socket == named,
            false => port.piece == piece && is_free(ports, port, mover),
        }
    };
    let (moves, stays) = (of(id, mover), of(to, stayer));
    let Some((one, other, _)) = nearest(&ports, &moves, &stays) else {
        let kinds = |of: &dyn Fn(&Port) -> bool| -> BTreeSet<&str> {
            let ports = ports.iter().filter(|port| of(port));
            ports.map(|port| port.kind.as_str()).collect()
        };
        return Err(CommandError::BadValue(format!(
            "no two free Sockets of one kind: entity {} has the kinds {:?} free, entity {} has {:?}",
            id.0,
            kinds(&moves),
            to.0,
            kinds(&stays),
        )));
    };
    edit::by_hand(world, &[mover], gesture, |world| meet(world, one, other));
    Ok(())
}

/// While pieces are dragged: has them jump to where a free socket of theirs meets another's.
pub fn jump(world: &mut World, held: &[Id]) {
    let &[held] = held else {
        return;
    };
    if !world.resource::<Stepping>().0.sockets {
        return;
    }
    let ports = ports(world);
    let moves = |port: &Port| port.piece == held;
    let stays = |port: &Port| port.piece != held && is_free(&ports, port, held);
    if let Some((one, other, away)) = nearest(&ports, &moves, &stays)
        && away <= NEAR
    {
        meet(world, one, other);
    }
}

/// Asked once all is where it is seen.
pub fn put_down(world: &mut World, ids: &[Id]) -> Result<(), CommandError> {
    /// So many lines go down to a side of what is put down.
    const LINES: u8 = 5;
    let (min, max) = look::bounds(world, ids)?;
    let known = world.resource::<Ids>();
    let own: Vec<Entity> = ids.iter().filter_map(|id| known.whole(*id)).collect();
    // From its middle, so that what is a bit sunk in comes up.
    let from = min.midpoint(max).y;
    let mut highest: Option<f32> = None;
    for (x, z) in (0..LINES).flat_map(|x| (0..LINES).map(move |z| (x, z))) {
        // Not quite from its sides, which may touch a wall.
        let along = |line: u8| 0.02 + 0.96 * f32::from(line) / f32::from(LINES - 1);
        let at = vec3(
            min.x.lerp(max.x, along(x)),
            from,
            min.z.lerp(max.z, along(z)),
        );
        let hit = look::first_hit_beside(world, Ray3d::new(at, Dir3::NEG_Y), &own);
        highest = hit
            .map(|hit| hit.point[1])
            .into_iter()
            .chain(highest)
            .reduce(f32::max);
    }
    let ground = highest
        .ok_or_else(|| CommandError::BadValue("there is nothing below it to stand on".into()))?;
    let by = Vec3::Y * (ground - min.y);
    edit::by_hand(world, ids, None, |world| {
        for entity in own {
            let now = place(world, entity).compute_transform();
            let to = now.with_translation(now.translation + by);
            cameras::put(world, entity, to);
        }
    });
    Ok(())
}

/// Asked once all is where it is seen.
pub fn pack(world: &mut World, ids: &[Id], file: &str) -> Result<Reply, CommandError> {
    let bad = |why: String| Err(CommandError::BadValue(why));
    let path = Path::new(file);
    if !inside(path) || path.extension().is_none_or(|extension| extension != "bsn") {
        return bad(
            "`file` is a new scene file in the project, such as \"scenes/house.bsn\"".into(),
        );
    }
    let whole = world.resource::<Project>().0.join(path);
    if whole.exists() {
        return bad(format!("there is a file {file} already"));
    }
    let (min, max) = look::bounds(world, ids)?;
    let all = edit::read_all(world);
    let above = |id: Id| match all.get(&id)?.as_ref()? {
        Saved::Own(record) => record.parent,
        Saved::Changed { instance, .. } => Some(*instance),
    };
    let is_below = |id: Id| {
        let mut line = std::iter::successors(Some(id), |id| above(*id)).skip(1);
        line.any(|id| ids.contains(&id))
    };
    let tops: BTreeSet<Id> = ids.iter().copied().filter(|id| !is_below(*id)).collect();
    let mut parents = BTreeSet::new();
    for id in &tops {
        let entity = world.resource::<Ids>().get(*id).expect("bounds found it");
        let entity = entity.stands_for();
        match all.get(id) {
            Some(Some(Saved::Own(record))) => parents.insert(record.parent),
            _ => {
                return bad(format!(
                    "entity {} is part of an instance, which can only be packed whole",
                    id.0
                ));
            }
        };
        if world.get::<Cell>(entity).is_some() || world.get::<Cells>(entity).is_some() {
            return bad(format!(
                "entity {} is a part of a large world, which stays in its scene",
                id.0
            ));
        }
    }
    let mut packed: Records = (all.iter())
        .filter(|(id, _)| tops.contains(id) || is_below(**id))
        .map(|(id, saved)| (*id, saved.clone()))
        .collect();
    let brought = |id: Id| {
        let entity = world.resource::<Ids>().get(id)?;
        Some(entity.inner(world)?.instance)
    };
    let is_packed = |id: Id| {
        packed.contains_key(&id)
            || brought(id).is_some_and(|instance| packed.contains_key(&instance))
    };
    // Who names whom over the border.
    let new = Id(world.resource::<Ids>().next);
    let mut others = Vec::new();
    for (id, saved) in &all {
        let Some(Saved::Own(edit::Record { components, .. }) | Saved::Changed { components, .. }) =
            saved
        else {
            continue;
        };
        let mut moved = components.clone();
        let is_in = packed.contains_key(id);
        let mut lost = None;
        signal::map_targets(&mut moved, |target| {
            let known = world.resource::<Ids>().get(target).is_some();
            match (is_in, is_packed(target)) {
                (true, false) if known => {
                    lost = Some(target);
                    target
                }
                (false, true) => inner_id(new, target),
                _ => target,
            }
        });
        if let Some(lost) = lost {
            return bad(format!(
                "entity {} names entity {}, which is not packed with it: pack both, or connect them from outside",
                id.0, lost.0
            ));
        }
        moved.retain(|name, value| components[name] != *value);
        if !moved.is_empty() {
            others.push(Command::Insert {
                id: *id,
                components: moved,
            });
        }
    }
    let pivot = vec3(min.midpoint(max).x, min.y, min.midpoint(max).z);
    let kinds = world.resource::<Authored>();
    let registry = world.resource::<AppTypeRegistry>().read();
    let as_json = |place: Transform| {
        let json = json!({
            "translation": place.translation.to_array(),
            "rotation": place.rotation.to_array(),
            "scale": place.scale.to_array(),
        });
        kinds.find("Transform")?.normalise(&registry, &json)
    };
    for id in &tops {
        let entity = world.resource::<Ids>().get(*id).expect("just asked");
        let mut at = place(world, entity).compute_transform();
        at.translation -= pivot;
        if let Some(Some(Saved::Own(record))) = packed.get_mut(id) {
            record.parent = None;
            record.components.insert("Transform".into(), as_json(at)?);
        }
    }
    let parent = match parents.len() {
        1 => parents.pop_first().flatten(),
        _ => None,
    };
    let above = parent.and_then(|parent| world.resource::<Ids>().whole(parent));
    // A place in the world is one from the engine's own zero there, and in it as commands have it.
    let at = match above {
        Some(above) => GlobalTransform::from_translation(pivot).reparented_to(&place(world, above)),
        None => Transform::from_translation(pivot + world.resource::<crate::origin::Origin>().0),
    };
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let components = json!({"Name": name, "Instance": file, "Transform": as_json(at)?});
    let text = scene::to_text(&packed, kinds, &registry)
        .map_err(|error| scene::file_error(&whole, error))?;
    drop(registry);
    let made = whole.parent().map_or(Ok(()), fs::create_dir_all);
    made.and_then(|()| scene::write_whole(&whole, text))
        .map_err(|error| scene::file_error(&whole, error))?;
    let serde_json::Value::Object(components) = components else {
        unreachable!("written so above");
    };
    let mut edits = vec![Command::Spawn {
        components: components.into_iter().collect(),
        parent,
    }];
    edits.extend(others);
    edits.extend(tops.iter().map(|id| Command::Despawn { id: *id }));
    let done = edit::perform(world, &Command::Batch { edits }, None);
    if let Err(error) = done {
        let _ = fs::remove_file(&whole);
        return Err(error);
    }
    look::select(world, vec![new])?;
    Ok(Reply::Spawned(new))
}
