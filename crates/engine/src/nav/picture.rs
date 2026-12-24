//! The navmeshes as the person who edits sees them, while an entity that has to do with them is chosen: the ground that can
//! be walked on, dearer ground in warmer colours, a line where it ends, and the links, red where nobody can use them.

use std::collections::BTreeMap;

use bevy::camera::visibility::NoFrustumCulling;
use bevy::color::Mix;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use locus_protocol::Id;
use navmesh_rs::bake::TileKey;
use navmesh_rs::detour::{MeshTile, POLYTYPE_GROUND};

use super::{NavArea, NavLink, Navmesh, Navmeshes, Rules, corners};
use crate::cameras::{HELP, place, shows_help};
use crate::ids::{Ids, SceneId};
use crate::look::Selection;

const CHEAP: LinearRgba = LinearRgba::rgb(0.02, 0.35, 0.8);
const DEAR: LinearRgba = LinearRgba::rgb(0.95, 0.25, 0.02);
/// What costs as much is as warm as it gets.
const DEAREST: f32 = 10.0;
/// So far above the ground, to be seen on it. In metres.
const LIFT: f32 = 0.04;

#[derive(Default, Reflect, GizmoConfigGroup)]
/// For lines that only the person who edits sees.
pub struct Lines;

/// The pictures of tiles, each with the version it is of.
#[derive(Resource, Default)]
struct Shown {
    tiles: BTreeMap<(Id, TileKey), (u32, [Entity; 2])>,
    material: Handle<StandardMaterial>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Shown>()
        .insert_gizmo_config(
            Lines,
            GizmoConfig {
                line: GizmoLineConfig {
                    width: 2.0,
                    ..default()
                },
                depth_bias: -0.02,
                render_layers: HELP,
                ..default()
            },
        )
        .add_systems(Update, (show, chosen.pipe(draw)));
}

/// Whether one of the chosen entities has to do with navmeshes, and the person looks around.
fn is_wanted(world: &mut World) -> bool {
    let ids = world.resource::<Ids>();
    let mut chosen = (world.resource::<Selection>().0.iter()).filter_map(|id| ids.whole(*id));
    let has = chosen.any(|entity| {
        let entity = world.entity(entity);
        entity.contains::<Navmesh>() || entity.contains::<NavArea>() || entity.contains::<NavLink>()
    });
    has && shows_help(world)
}

fn show(world: &mut World) {
    let is_wanted = is_wanted(world);
    if !is_wanted && world.resource::<Shown>().tiles.is_empty() {
        return;
    }
    world.resource_scope(|world, all: Mut<Navmeshes>| {
        let wanted: BTreeMap<(Id, TileKey), u32> = (all.all.iter())
            .filter(|_| is_wanted)
            .flat_map(|(id, made)| {
                let tiles = made.versions.iter();
                tiles.map(|(key, version)| ((*id, *key), *version))
            })
            .collect();
        world.resource_scope(|world, mut shown: Mut<Shown>| {
            let shown = &mut *shown;
            let old =
                (shown.tiles).extract_if(.., |at, (version, _)| wanted.get(at) != Some(version));
            for (_, (_, pictures)) in old {
                for picture in pictures {
                    world.despawn(picture);
                }
            }
            if shown.material == Handle::default() {
                let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
                shown.material = materials.add(StandardMaterial {
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    ..default()
                });
            }
            for ((id, key), version) in wanted {
                shown.tiles.entry((id, key)).or_insert_with(|| {
                    let made = &all.all[&id];
                    let tile = made.tile(key);
                    // When the engine's zero moves it moves along, as all that is below nothing does.
                    let middle = Transform::from_translation(made.offset(world.resource()));
                    let pictures = tile.map(|tile| [ground(tile, &all.rules), edges(tile)]);
                    let pictures = pictures.unwrap_or_else(|| {
                        [PrimitiveTopology::TriangleList; 2].map(|form| Mesh::new(form, default()))
                    });
                    let pictures = pictures.map(|picture| {
                        let picture = world.resource_mut::<Assets<Mesh>>().add(picture);
                        world
                            .spawn((
                                middle,
                                Mesh3d(picture),
                                MeshMaterial3d(shown.material.clone()),
                                HELP,
                                NotShadowCaster,
                                NotShadowReceiver,
                                NoFrustumCulling,
                            ))
                            .id()
                    });
                    (version, pictures)
                });
            }
        });
    });
}

fn picture(form: PrimitiveTopology, corners: Vec<(Vec3, LinearRgba)>) -> Mesh {
    let (places, colors): (Vec<_>, Vec<_>) = (corners.into_iter())
        .map(|(place, color)| ((place + Vec3::Y * LIFT).to_array(), color.to_f32_array()))
        .unzip();
    Mesh::new(form, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

fn ground(tile: &MeshTile, rules: &Rules) -> Mesh {
    let mut all = Vec::new();
    for (poly, detail) in tile.polys.iter().zip(&tile.detail_meshes) {
        let warm = rules.cost(poly.area()).ln() / DEAREST.ln();
        let color = CHEAP.mix(&DEAR, warm.min(1.0)).with_alpha(0.35);
        let own = corners(tile, poly);
        let from = detail.tri_base as usize * 4;
        for triangle in tile.detail_tris[from..]
            .chunks(4)
            .take(detail.tri_count.into())
        {
            all.extend(triangle[..3].iter().map(|corner| {
                let corner = usize::from(*corner);
                let place = own.get(corner).copied().unwrap_or_else(|| {
                    let at = detail.vert_base as usize + corner - own.len();
                    Vec3::from_slice(&tile.detail_verts[at * 3..])
                });
                (place, color)
            }));
        }
    }
    picture(PrimitiveTopology::TriangleList, all)
}

/// Where the ground ends strongly, and faintly where it goes on.
fn edges(tile: &MeshTile) -> Mesh {
    let mut all = Vec::new();
    for poly in tile
        .polys
        .iter()
        .filter(|poly| poly.poly_type() == POLYTYPE_GROUND)
    {
        let corners = corners(tile, poly);
        for (at, corner) in corners.iter().enumerate() {
            let color = match poly.neis[at] {
                0 => LinearRgba::new(0.0, 0.05, 0.15, 0.9),
                _ => LinearRgba::new(0.0, 0.05, 0.15, 0.15),
            };
            all.extend([*corner, corners[(at + 1) % corners.len()]].map(|end| (end, color)));
        }
    }
    picture(PrimitiveTopology::LineList, all)
}

/// A box or a bow to draw.
enum Outline {
    Box(Transform, Color),
    Bow([Vec3; 2], Color),
}

fn chosen(world: &mut World) -> Vec<Outline> {
    if !is_wanted(world) {
        return Vec::new();
    }
    let mut all = Vec::new();
    let mut meshes = world.query::<(Entity, &Navmesh)>();
    for (entity, navmesh) in meshes.iter(world) {
        let middle = place(world, entity).translation();
        let whole = Transform::from_translation(middle).with_scale(navmesh.size);
        all.push(Outline::Box(whole, CHEAP.into()));
    }
    let mut areas = world.query::<(Entity, &NavArea)>();
    for (entity, area) in areas.iter(world) {
        let mut whole = place(world, entity).compute_transform();
        whole.scale *= area.size;
        all.push(Outline::Box(whole, DEAR.into()));
    }
    let mut links = world.query::<(Entity, &SceneId, &NavLink)>();
    for (entity, id, link) in links.iter(world) {
        let place = place(world, entity);
        let joined = world.resource::<Navmeshes>().is_joined(id.0);
        let color = match link.open && joined {
            true => Color::srgb(0.3, 1.0, 0.4),
            false => Color::srgb(1.0, 0.2, 0.2),
        };
        let ends = [place.translation(), place.transform_point(link.to)];
        all.push(Outline::Bow(ends, color));
    }
    all
}

fn draw(In(outlines): In<Vec<Outline>>, mut gizmos: Gizmos<Lines>) {
    /// Of a bow.
    const PARTS: usize = 16;
    for outline in outlines {
        match outline {
            Outline::Box(place, color) => gizmos.primitive_3d(
                &Cuboid::from_size(place.scale),
                Isometry3d::new(place.translation, place.rotation),
                color,
            ),
            Outline::Bow([from, to], color) => {
                let high = from.distance(to) / 4.0;
                let points = (0..=PARTS).map(|part| {
                    let part = part as f32 / PARTS as f32;
                    from.lerp(to, part) + Vec3::Y * (high * 4.0 * part * (1.0 - part) + LIFT)
                });
                gizmos.linestrip(points, color);
                for end in [from, to] {
                    gizmos.sphere(end, 0.1, color);
                }
            }
        }
    }
}
