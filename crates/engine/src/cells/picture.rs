//! The grid of a `Cells` in the view of who edits, while it or something in it is chosen: which cells there are, and which of
//! them are loaded.

use bevy::prelude::*;

use super::{Cell, Spot, State, Streamed, grids, pinned};
use crate::cameras::{self, HELP};
use crate::look::Selection;

/// So many cells away from the eye they are still drawn.
const FAR: f32 = 24.0;

const CHOSEN: Color = Color::srgb(1.0, 1.0, 1.0);
const HERE: Color = Color::srgb(0.33, 0.8, 0.7);
const COMING: Color = Color::srgb(0.95, 0.75, 0.3);
const AWAY: Color = Color::srgba(0.6, 0.67, 0.78, 0.45);
const BROKEN: Color = Color::srgb(0.95, 0.35, 0.38);

#[derive(Default, Reflect, GizmoConfigGroup)]
struct Squares;

pub fn plugin(app: &mut App) {
    app.insert_gizmo_config(
        Squares,
        GizmoConfig {
            line: GizmoLineConfig {
                width: 2.0,
                ..default()
            },
            // Else the ground would hide it.
            depth_bias: -1.0,
            render_layers: HELP,
            ..default()
        },
    )
    .add_systems(Update, squares.pipe(draw));
}

fn color(state: Option<&State>) -> Color {
    match state {
        None => AWAY,
        Some(State::Coming(_) | State::Entering(_)) => COMING,
        Some(State::Here(_)) => HERE,
        Some(State::Broken) => BROKEN,
    }
}

/// The corners of the cells, with their colours. A chosen one comes last, over the others.
fn squares(world: &mut World) -> Vec<([Vec3; 4], Color)> {
    let Some(eye) = cameras::eye_in_use(world) else {
        return Vec::new();
    };
    let eye = cameras::place(world, eye).translation();
    let chosen = pinned(world);
    let grids = grids(world);
    let selected = &world.resource::<Selection>().0;
    let Streamed { store, states, .. } = world.resource();
    let mut found = Vec::new();
    for (id, cells, place) in grids {
        if !selected.contains(&id) && !chosen.iter().any(|(grid, _)| *grid == id) {
            continue;
        }
        let from = place.affine().inverse().transform_point3(eye).xz();
        let near = |spot: &&Spot| {
            let middle = Cell::middle(spot.1, cells.size).xz();
            (middle - from).abs().max_element() <= FAR * cells.size
        };
        for spot in store.of_cells(id).filter(near) {
            // Beside each other, not on each other.
            let half = cells.size * 0.49;
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            let corner = |(x, z)| {
                let corner = Cell::middle(spot.1, cells.size) + vec3(x, 0.0, z) * half;
                place.transform_point(corner)
            };
            let is_chosen = chosen.contains(spot);
            let color = if is_chosen {
                CHOSEN
            } else {
                color(states.get(spot))
            };
            found.push((is_chosen, corners.map(corner), color));
        }
    }
    found.sort_by_key(|(is_chosen, ..)| *is_chosen);
    (found.into_iter())
        .map(|(_, corners, color)| (corners, color))
        .collect()
}

fn draw(In(squares): In<Vec<([Vec3; 4], Color)>>, mut gizmos: Gizmos<Squares>) {
    for ([a, b, c, d], color) in squares {
        gizmos.linestrip([a, b, c, d, a], color);
    }
}
