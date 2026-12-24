//! Materials: that pictures are read as what they are, lie on shapes unstretched with the light from the right side, take
//! the place of what a model says, and follow their files.

mod common;
#[path = "common/model.rs"]
mod model;

use std::fs;
use std::path::Path;

use bevy::image::ImageSampler;
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{Face, TextureFormat};
use common::Engine;
use image::{ImageFormat, Rgba, RgbaImage};
use locus_cook::{Did, Format};
use locus_engine::material::cook_all;
use locus_engine::model::Part;
use locus_engine::script::Project;
use locus_protocol::{Id, Reply};
use model::{glb, put};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Four pixels to a side, in columns of two colours by turns.
fn picture(project: &Path, file: &str, columns: [[u8; 4]; 2]) {
    let picture = RgbaImage::from_fn(4, 4, |x, _| Rgba(columns[x as usize % 2]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
    put(project, file, bytes.get_ref());
}

fn material(project: &Path, name: &str, content: Value) {
    let text = serde_json::to_vec_pretty(&content).unwrap();
    put(project, &format!("materials/{name}.material.json"), &text);
}

fn engine() -> (Engine, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let engine = Engine::with(move |app| {
        app.insert_resource(Project(path));
    });
    (engine, dir)
}

fn of(name: &str) -> Value {
    json!({"file": format!("materials/{name}.material.json")})
}

/// Until all that shows is there.
fn settle(engine: &mut Engine) {
    engine.call(json!({"do": "cast", "from": [0, 50, 0], "direction": [0, -1, 0]}));
}

/// What the only Shape is made of.
fn shown(engine: &mut Engine) -> StandardMaterial {
    settle(engine);
    let world = engine.0.world_mut();
    let mut shapes = world
        .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<locus_engine::shape::Shape>>();
    let material = shapes.single(world).unwrap().0.clone();
    let materials = world.resource::<Assets<StandardMaterial>>();
    materials.get(&material).unwrap().clone()
}

fn image<'a>(engine: &'a Engine, picture: &Option<Handle<Image>>) -> &'a Image {
    let images = engine.0.world().resource::<Assets<Image>>();
    images.get(picture.as_ref().unwrap()).unwrap()
}

/// The first texel, and that of the version half as wide.
fn texels(image: &Image) -> [[u8; 4]; 2] {
    let data = image.data.as_ref().unwrap();
    [0, 4 * 4 * 4].map(|at| data[at..at + 4].try_into().unwrap())
}

#[test]
fn colours_are_read_as_colours_and_all_else_as_numbers() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    let grey = |value: u8| [value, value, value, 255];
    picture(project, "color.png", [grey(0), grey(255)]);
    picture(project, "glow.png", [grey(0), grey(255)]);
    picture(
        project,
        "normal.png",
        [[218, 128, 218, 255], [38, 128, 218, 255]],
    );
    picture(project, "packed.png", [[10, 20, 30, 255]; 2]);
    picture(project, "rough.png", [grey(0), grey(255)]);
    picture(project, "dark.png", [grey(55); 2]);
    picture(project, "height.png", [grey(200); 2]);
    material(
        project,
        "all",
        json!({
            "pictures": {
                "color": "color.png", "emission": "glow.png", "normal": "normal.png", "packed": "packed.png",
                "roughness": "rough.png", "occlusion": "dark.png", "height": "height.png",
            },
            "occlusion": 0.5,
            "metallic": 0.25,
            "directx": true,
            "depth": 0.1,
            "alpha": {"CutOut": 0.4},
            "both_sides": true,
            "tile": [2, 4],
            "offset": [1, 1],
        }),
    );
    engine.spawn(json!({"Shape": {"Sphere": {"radius": 1}}, "Material": of("all")}));
    let all = shown(&mut engine);

    let (srgb, plain) = (TextureFormat::Rgba8UnormSrgb, TextureFormat::Rgba8Unorm);
    // The mean of black and white: one number for what is a number, and a higher one for a colour.
    let half = texels(image(&engine, &all.metallic_roughness_texture))[1][1];
    let bright = Srgba::from(LinearRgba::gray(f32::from(half) / 255.0)).to_u8_array()[0];
    assert!(
        (100..160).contains(&half) && bright > half + 40,
        "{half}, {bright}"
    );
    let packed = [[155, 0, 30, 255], [155, half, 30, 255]];
    let rows = [
        (&all.base_color_texture, srgb, [grey(0), grey(bright)]),
        (&all.emissive_texture, srgb, [grey(0), grey(bright)]),
        (&all.metallic_roughness_texture, plain, packed),
        (&all.occlusion_texture, plain, packed),
        (&all.depth_map, plain, [[55, 200, 200, 255]; 2]),
        (&all.normal_map_texture, plain, [[218, 128, 218, 255]; 2]),
    ];
    for (index, (picture, format, expected)) in rows.into_iter().enumerate() {
        let image = image(&engine, picture);
        assert_eq!(image.texture_descriptor.format, format, "row {index}");
        assert_eq!(image.texture_descriptor.mip_level_count, 3, "row {index}");
        let ImageSampler::Descriptor(sampler) = &image.sampler else {
            panic!("a sampler of its own");
        };
        assert_eq!(sampler.anisotropy_clamp, 16, "row {index}");
        let [first, second] = texels(image);
        if picture == &all.normal_map_texture {
            // Directions keep their length.
            let axes = second.map(|axis| f32::from(axis) / 127.5 - 1.0);
            let length = Vec3::from_slice(&axes).length();
            assert!((length - 1.0).abs() < 0.02, "{second:?}");
            assert_eq!(first, expected[0]);
            continue;
        }
        for (texel, expected) in [first, second]
            .as_flattened()
            .iter()
            .zip(expected.as_flattened())
        {
            assert!(
                texel.abs_diff(*expected) <= 1,
                "row {index}: {first:?}, {second:?}"
            );
        }
    }
    assert_eq!((all.metallic, all.perceptual_roughness), (0.25, 1.0));
    assert_eq!(all.emissive, LinearRgba::WHITE);
    assert_eq!(
        (all.flip_normal_map_y, all.parallax_depth_scale),
        (true, 0.1)
    );
    assert_eq!(all.alpha_mode, AlphaMode::Mask(0.4));
    assert_eq!((all.double_sided, all.cull_mode), (true, None));
    assert_eq!(
        all.uv_transform.transform_point2(vec2(3.0, 5.0)),
        vec2(1.0, 1.0)
    );

    // Nothing given: as a Surface with nothing given, but white.
    material(project, "all", json!({}));
    engine.0.update();
    let none = shown(&mut engine);
    assert_eq!((none.metallic, none.perceptual_roughness), (0.0, 0.5));
    assert_eq!(
        (none.base_color, none.emissive),
        (Color::srgb(1.0, 1.0, 1.0), LinearRgba::BLACK)
    );
    assert_eq!(
        (none.normal_map_texture, none.alpha_mode),
        (None, AlphaMode::Opaque)
    );
    assert_eq!(
        (none.double_sided, none.cull_mode),
        (false, Some(Face::Back))
    );
}

type Corner = (Vec3, Vec3, Vec2, Vec4);

/// The triangles of the only Shape: place, normal, place in the picture and tangent.
fn triangles(engine: &mut Engine) -> Vec<[Corner; 3]> {
    settle(engine);
    let world = engine.0.world_mut();
    let mut shapes = world.query_filtered::<&Mesh3d, With<locus_engine::shape::Shape>>();
    let mesh = shapes.single(world).unwrap().0.clone();
    let mesh = world.resource::<Assets<Mesh>>().get(&mesh).unwrap().clone();
    let threes = |attribute| {
        mesh.attribute(attribute)
            .unwrap()
            .as_float3()
            .unwrap()
            .to_vec()
    };
    let (places, normals) = (
        threes(Mesh::ATTRIBUTE_POSITION),
        threes(Mesh::ATTRIBUTE_NORMAL),
    );
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        panic!("places in the picture");
    };
    let Some(VertexAttributeValues::Float32x4(tangents)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
    else {
        panic!("tangents");
    };
    let indices: Vec<usize> = mesh.indices().map(Indices::iter).unwrap().collect();
    let corner = |at: &usize| {
        let place = Vec3::from(places[*at]);
        (
            place,
            Vec3::from(normals[*at]),
            Vec2::from(uvs[*at]),
            Vec4::from(tangents[*at]),
        )
    };
    let (triangles, _) = indices.as_chunks();
    triangles
        .iter()
        .map(|corners: &[usize; 3]| corners.each_ref().map(corner))
        .collect()
}

/// A metre is a metre of the picture wherever it lies, it reads from left to right, and what the normal picture calls right
/// and up is right and up in the picture. Else bumps look turned inside out.
#[test]
fn pictures_lie_on_shapes_in_metres_and_unmirrored() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    picture(project, "normal.png", [[128, 128, 255, 255]; 2]);
    let id = engine.spawn(json!({}));
    // With how much longer or shorter a metre may be: a whole number of pictures goes around, and a round shape is made of
    // flat pieces.
    let shapes = [
        (json!({"Cuboid": {"size": [6, 3, 0.5]}}), 0.0),
        (json!({"Plane": {"size": [20, 7]}}), 0.0),
        (json!({"Cylinder": {"radius": 1, "height": 2}}), 0.06),
        (json!({"Capsule": {"radius": 1, "length": 2}}), 0.06),
        (json!({"Sphere": {"radius": 2}}), 0.1),
    ];
    for (name, turn) in [("straight", 0.0_f32), ("turned", 30.0)] {
        material(
            project,
            name,
            json!({"pictures": {"normal": "normal.png"}, "turn": turn}),
        );
        engine.call(json!({"do": "insert", "id": id, "components": {"Material": of(name)}}));
        for (shape, slack) in &shapes {
            engine.call(json!({"do": "insert", "id": id, "components": {"Shape": shape}}));
            for corners in triangles(&mut engine) {
                let [a, b, c] = corners;
                let ways = [b.0 - a.0, c.0 - a.0];
                let laid = Mat2::from_cols(b.2 - a.2, c.2 - a.2);
                // Pictures are pinched at the ends of what is round.
                let is_end = corners.iter().any(|corner| corner.1.y.abs() > 0.3) && *slack > 0.0;
                let is_flat = corners.iter().all(|corner| corner.1.y.abs() > 0.9999);
                if laid.determinant().abs() < 1e-6 || is_end && !is_flat {
                    continue;
                }
                let per = laid.inverse();
                let along = |to: Vec2| ways[0] * (per * to).x + ways[1] * (per * to).y;
                let (right, down) = (along(Vec2::X), along(Vec2::Y));
                let about = format!("{shape}, turned by {turn}, at {}", a.0);
                for length in [right.length(), down.length()] {
                    assert!((length - 1.0).abs() <= slack + 1e-3, "{about}: {length} m");
                }
                let out = ways[0].cross(ways[1]).normalize();
                assert!(right.cross(down).dot(out) < -0.8, "mirrored: {about}");
                for (_, normal, _, tangent) in corners {
                    let side = tangent.truncate();
                    let up = normal.cross(side) * tangent.w;
                    assert!(
                        side.dot(right) > 0.9 && up.dot(down) < -0.9,
                        "{about}: {side}, {up}"
                    );
                }
                if turn == 0.0 && out.y.abs() < 0.3 {
                    assert!(down.y < -0.9, "it stands on its head: {about}");
                }
                if turn != 0.0 && out.y.abs() < 0.3 {
                    // Against the clock: what is right in it goes up.
                    let rise = right.normalize().y;
                    assert!(
                        (rise - turn.to_radians().sin()).abs() < 0.05,
                        "{about}: {rise}"
                    );
                }
            }
        }
    }
    // Around a round shape goes a whole number of pictures, so there is no seam.
    material(
        project,
        "wide",
        json!({"pictures": {"normal": "normal.png"}, "tile": [0.7, 0.7]}),
    );
    let ball = json!({"Shape": {"Sphere": {"radius": 1}}, "Material": of("wide")});
    engine.call(json!({"do": "insert", "id": id, "components": ball}));
    let corners = triangles(&mut engine).into_iter().flatten();
    let widest = corners.map(|corner| corner.2.x).fold(0.0, f32::max);
    assert!((widest / 0.7 - 9.0).abs() < 1e-3, "{widest}");
}

/// The materials of a model's parts and whether their meshes have tangents, by what the parts are called in the file.
fn parts(engine: &mut Engine) -> Vec<(String, Color, bool)> {
    settle(engine);
    let world = engine.0.world_mut();
    let mut found = world.query_filtered::<(
        &bevy::gltf::GltfMaterialName,
        &MeshMaterial3d<StandardMaterial>,
        &Mesh3d,
    ), With<Part>>();
    let (materials, meshes) = (
        world.resource::<Assets<StandardMaterial>>(),
        world.resource::<Assets<Mesh>>(),
    );
    let part = |(name, material, mesh): (
        &bevy::gltf::GltfMaterialName,
        &MeshMaterial3d<StandardMaterial>,
        &Mesh3d,
    )| {
        let mesh = meshes.get(&mesh.0).unwrap();
        let color = materials.get(&material.0).unwrap().base_color;
        (
            name.0.clone(),
            color,
            mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT),
        )
    };
    let mut parts: Vec<_> = found.iter(world).map(part).collect();
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    parts
}

/// A post of wood with a cap of iron, as one node each.
fn post(height: f32) -> Vec<u8> {
    let nodes = json!([
        {"name": "Post", "mesh": 0, "translation": [0, height, 0]},
        {"name": "Cap", "mesh": 1},
    ]);
    let mesh = |material: u32| json!({"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 5}, "indices": 1, "material": material}]});
    let paint = |name: &str| json!({"name": name, "pbrMetallicRoughness": {"baseColorFactor": [0, 0, 1, 1]}});
    let mut more =
        json!({"meshes": [mesh(0), mesh(1)], "materials": [paint("Wood"), paint("Iron")]});
    more["accessors"] = json!([
        {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3", "min": [-1, -1, -1], "max": [1, 1, 1]},
        {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"},
        {"bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR"},
        {"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1.5]},
        {"bufferView": 0, "componentType": 5126, "count": 2, "type": "VEC3"},
        {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC2"},
    ]);
    glb(nodes, more)
}

#[test]
fn a_model_has_other_materials_through_a_new_version_of_its_file() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    let color = |red: f32| json!({"Srgba": {"red": red, "green": 0, "blue": 0, "alpha": 1}});
    let is = |red: f32| Color::srgb(red, 0.0, 0.0);
    picture(project, "normal.png", [[128, 128, 255, 255]; 2]);
    let bumpy = json!({"base_color": color(1.0), "pictures": {"normal": "normal.png"}});
    material(project, "bumpy", bumpy);
    material(project, "smooth", json!({"base_color": color(0.5)}));
    put(project, "post.glb", &post(1.0));
    let post_id = engine.spawn(json!({"Model": "post.glb"}));
    let own = parts(&mut engine);
    assert!(own.iter().all(|(_, color, _)| *color != is(1.0)), "{own:?}");
    let scene = engine.scene();
    let find = |name: &str| {
        let mut found = scene
            .iter()
            .filter(|entity| entity.name.as_deref() == Some(name));
        found.next().unwrap().id
    };
    let cap = find("Cap");

    let with = |id: Id, material: Value| json!({"do": "insert", "id": id, "components": {"Material": material}});
    let wood = "materials/bumpy.material.json";
    engine.call(with(post_id, json!({"file": "", "named": {"Wood": wood}})));
    let iron = own[0].clone();
    let wooden = ("Wood".to_owned(), is(1.0), true);
    assert_eq!(parts(&mut engine), [iron, wooden.clone()]);
    // All of it, but for a node that says something else.
    engine.call(with(cap, of("smooth")));
    engine.call(with(post_id, of("bumpy")));
    let both = [("Iron".to_owned(), is(0.5), false), wooden.clone()];
    assert_eq!(parts(&mut engine), both);

    put(project, "post.glb", &post(2.0));
    engine.0.update();
    assert_eq!(parts(&mut engine), both, "after a new version of the model");
    material(project, "smooth", json!({"base_color": color(0.25)}));
    engine.0.update();
    let changed = [("Iron".to_owned(), is(0.25), false), wooden];
    assert_eq!(parts(&mut engine), changed, "after one of the material");
    let path = project.join("yard.bsn");
    engine.call(json!({"do": "save", "path": path}));
    engine.call(json!({"do": "open", "path": path}));
    assert_eq!(parts(&mut engine), changed, "opened again");
    engine.call(json!({"do": "play"}));
    assert_eq!(parts(&mut engine), changed, "played");
    engine.call(json!({"do": "stop"}));

    for id in [cap, post_id] {
        engine.call(json!({"do": "remove", "id": id, "components": ["Material"]}));
    }
    assert_eq!(parts(&mut engine), own, "without");
    engine.call(json!({"do": "undo"}));
    engine.call(json!({"do": "undo"}));
    assert_eq!(parts(&mut engine), changed, "undone");

    let Reply::Materials(all) = engine.call(json!({"do": "materials", "id": post_id})) else {
        panic!("a list of materials");
    };
    assert_eq!(all.named, ["Wood", "Iron"]);
    let error = engine.refused(with(post_id, json!({"file": "", "named": {"Would": wood}})));
    assert!(error.to_string().contains(r#"["Wood", "Iron"]"#), "{error}");
}

#[test]
fn a_changed_file_shows_and_a_broken_one_is_told_and_does_not() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    let grey = |value: u8| [[value, value, value, 255]; 2];
    picture(project, "color.png", grey(10));
    let good = json!({"pictures": {"color": "color.png"}, "roughness": 0.3});
    material(project, "brick", good.clone());
    let id = engine.spawn(json!({"Shape": {}, "Material": of("brick")}));
    let first = |engine: &mut Engine| {
        let material = shown(engine);
        (
            texels(image(engine, &material.base_color_texture))[0][0],
            material.perceptual_roughness,
        )
    };
    assert_eq!(first(&mut engine), (10, 0.3));
    // Of another length, as a change within one tick of the disk's clock has the same time.
    put(project, "color.png", b"nothing");
    engine.0.update();
    assert_eq!(first(&mut engine), (10, 0.3));
    picture(project, "color.png", [[200, 200, 200, 255], [0, 0, 0, 255]]);
    engine.0.update();
    assert_eq!(first(&mut engine), (200, 0.3));

    let broken = [
        (
            r#"{"pictures": {"colour": "color.png"}}"#,
            Some(1),
            "`color`",
        ),
        ("{\n  \"roughness\": \"high\"\n}", Some(2), "expected f32"),
        (r#"{"roughness": 2}"#, None, "from 0 to 1"),
        (r#"{"tile": [0, 1]}"#, None, "above 0"),
        (
            r#"{"pictures": {"color": "../color.png"}}"#,
            None,
            "inside the project's assets",
        ),
        (
            r#"{"pictures": {"color": "color.psd"}}"#,
            None,
            "PNG or JPEG",
        ),
        (
            r#"{"pictures": {"color": "gone.png"}}"#,
            None,
            "assets/gone.png",
        ),
    ];
    for (text, line, reason) in broken {
        put(project, "materials/brick.material.json", text.as_bytes());
        engine.0.update();
        assert_eq!(first(&mut engine), (200, 0.3), "{text}");
        let Reply::Materials(all) = engine.call(json!({"do": "materials"})) else {
            panic!("a list of materials");
        };
        let [brick] = &all.files[..] else {
            panic!("{all:?}");
        };
        assert_eq!(
            (brick.file.as_str(), &brick.entities[..]),
            ("materials/brick.material.json", &[id][..])
        );
        let error = brick.error.as_ref().unwrap();
        assert!(
            error.line == line && error.text.contains(reason),
            "{text}: {error:?}"
        );
        assert!(all.schema["properties"]["pictures"]["properties"]["normal"].is_object());
        assert_eq!(all.default["tile"], json!([1.0, 1.0]));
        let refused = engine
            .refused(json!({"do": "spawn", "components": {"Shape": {}, "Material": of("brick")}}));
        assert!(refused.to_string().contains(reason), "{refused}");
    }
    material(
        project,
        "brick",
        json!({"pictures": {"color": "color.png"}, "roughness": 0.6}),
    );
    engine.0.update();
    assert_eq!(first(&mut engine), (200, 0.6));

    fs::write(project.join("brick.material.json"), "{}").unwrap();
    for (file, reason) in [
        (
            "materials/brik.material.json",
            r#"["materials/brick.material.json"]"#,
        ),
        ("../brick.material.json", "inside the project's assets"),
        ("materials/brick.json", ".material.json"),
    ] {
        let error =
            engine.refused(json!({"do": "spawn", "components": {"Material": {"file": file}}}));
        assert!(error.to_string().contains(reason), "{file}: {error}");
    }
}

#[test]
fn a_project_is_cooked_for_a_target_without_an_engine() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    picture(project, "color.png", [[1, 2, 3, 255]; 2]);
    picture(project, "rough.png", [[1, 2, 3, 255]; 2]);
    let pictures = json!({"color": "color.png", "roughness": "rough.png"});
    material(project, "brick", json!({"pictures": pictures}));
    let cook = || {
        let mut told = Vec::new();
        cook_all(project, Format::Astc, |report| told.push(report));
        told
    };
    let [first] = &cook()[..] else {
        panic!("one material");
    };
    let Did::Cooked {
        cooked,
        textures: 2,
        ..
    } = &first.did
    else {
        panic!("{first:?}");
    };
    let count = || fs::read_dir(project.join(cooked)).unwrap().count();
    assert_eq!(
        (first.file.as_str(), count()),
        ("assets/materials/brick.material.json", 2)
    );
    assert!(matches!(cook()[0].did, Did::Fresh { .. }));
    picture(project, "color.png", [[3, 2, 1, 255]; 2]);
    assert!(matches!(cook()[0].did, Did::Cooked { .. }));
    assert_eq!(count(), 2, "the old one is gone");

    let file = project.join(&first.file);
    fs::write(&file, "{").unwrap();
    assert!(matches!(cook()[0].did, Did::Failed { .. }));
    fs::remove_file(file).unwrap();
    locus_cook::cook_all(project, Format::Astc, |_| {}).unwrap();
    assert!(
        !project.join(cooked).exists(),
        "that of a file that is gone"
    );
}

#[test]
fn the_material_of_the_guide_is_right() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    let guide = include_str!("../../project/template/agents.md");
    let mut blocks = guide.split("```json\n").skip(1);
    let brick = blocks.find(|block| block.contains("\"pictures\"")).unwrap();
    let brick = brick.split("```").next().unwrap();
    for file in ["color", "normal", "rough"] {
        picture(
            project,
            &format!("bricks/{file}.png"),
            [[128, 128, 255, 255]; 2],
        );
    }
    put(project, "materials/brick.material.json", brick.as_bytes());
    engine.spawn(json!({"Shape": {}, "Material": of("brick")}));
    let brick = shown(&mut engine);
    assert!(brick.normal_map_texture.is_some() && brick.metallic_roughness_texture.is_some());
}

#[test]
fn a_material_file_is_edited_and_undone() {
    let (mut engine, dir) = engine();
    let project = dir.path();
    picture(project, "color.png", [[200, 0, 0, 255]; 2]);
    let file = "new/brick.material.json";
    let place = project.join("assets").join(file);
    let set = |path: &str, value: Value| json!({"do": "set_material", "file": file, "path": path, "value": value});
    let read = || serde_json::from_slice::<Value>(&fs::read(&place).unwrap()).unwrap();

    engine.call(json!({"do": "save", "path": project.join("world.bsn")}));
    engine.call(set("", json!({})));
    assert!(!engine.status().unsaved, "it is written already");
    engine.spawn(json!({"Shape": {}, "Material": {"file": file}}));
    engine.call(set("roughness", json!(0.25)));
    engine.call(set("pictures.color", json!("color.png")));
    engine.0.update();
    assert_eq!(shown(&mut engine).perceptual_roughness, 0.25);
    assert!(shown(&mut engine).base_color_texture.is_some());
    assert_eq!(
        read(),
        json!({"roughness": 0.25, "pictures": {"color": "color.png"}}),
        "only what was said"
    );
    let ask = json!({"do": "materials", "file": file});
    let Reply::Materials(all) = engine.call(ask.clone()) else {
        panic!("a list of materials");
    };
    let value = all.value.unwrap();
    assert_eq!(
        (&value["roughness"], &value["tile"]),
        (&json!(0.25), &json!([1.0, 1.0]))
    );

    // One that would be wrong is not written.
    for (path, value, reason) in [
        ("roughness", json!(2), "from 0 to 1"),
        ("rough", json!(1), "rough"),
        ("roughness.x", json!(1), "no field"),
        ("pictures.normal", json!("gone.png"), "assets/gone.png"),
    ] {
        let error = engine.refused(set(path, value));
        assert!(error.to_string().contains(reason), "{path}: {error}");
    }
    assert_eq!(read()["roughness"], 0.25);

    engine.call(set("roughness", Value::Null));
    assert_eq!(read(), json!({"pictures": {"color": "color.png"}}));
    for _ in 0..2 {
        engine.call(json!({"do": "undo"}));
    }
    assert_eq!(read(), json!({"roughness": 0.25}));
    engine.0.update();
    assert!(shown(&mut engine).base_color_texture.is_none());
    for _ in 0..3 {
        engine.call(json!({"do": "undo"}));
    }
    assert!(!place.exists(), "as before it was made");
    assert!(!engine.status().unsaved);
    engine.call(json!({"do": "redo"}));
    assert_eq!(read(), json!({}));

    // What another program wrote since is not lost.
    fs::write(&place, r#"{"metallic": 1}"#).unwrap();
    engine.call(json!({"do": "undo"}));
    assert_eq!(read(), json!({"metallic": 1}));

    // One with a picture that is gone can be mended.
    fs::write(&place, r#"{"pictures": {"color": "gone.png"}}"#).unwrap();
    let Reply::Materials(all) = engine.call(ask) else {
        panic!("a list of materials");
    };
    assert_eq!(all.value.unwrap()["pictures"]["color"], "gone.png");
    assert!(all.files[0].error.is_some());
    engine.call(set("pictures.color", json!("color.png")));
}
