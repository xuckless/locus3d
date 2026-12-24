//! What is cooked holds what its source holds, in the form it should have, and is made anew exactly when it should be.

#[path = "../../engine/tests/common/model.rs"]
#[allow(dead_code)]
mod model;
#[path = "../../engine/tests/common/puppet.rs"]
mod puppet;

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use glam::Vec3;
use gltf::Semantic;
use image::{ImageFormat, RgbaImage};
use locus_cook::still::Views;
use locus_cook::{Did, Format, Report, cook, cook_all};
use serde_json::{Value, json};
use tempfile::TempDir;

const FILE: &str = "assets/models/tile.gltf";
const FORMATS: [Format; 2] = [Format::Bc7, Format::Astc];

/// A picture whose texels all differ from their neighbours; `flat` ones are directions near straight up.
fn png(size: u32, flat: bool) -> Vec<u8> {
    let image = RgbaImage::from_fn(size, size, |x, y| {
        let [a, b] = [x * 37 % 256, y * 53 % 256].map(|part| part as u8);
        image::Rgba(match flat {
            true => [96 + a / 4, 96 + b / 4, 240, 255],
            false => [a, b, a / 2 + b / 2, a],
        })
    });
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

/// A tile of 8 by 8 squares with textures beside it, a bone, and an animation.
struct Project(TempDir);

impl Project {
    fn new() -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        fs::create_dir_all(project.path("assets/models")).unwrap();
        const SIDE: usize = 9;
        let corners = || (0..SIDE * SIDE).map(|at| [(at % SIDE) as f32, (at / SIDE) as f32]);
        let mut triangles: Vec<[usize; 3]> = (0..(SIDE - 1) * (SIDE - 1))
            .map(|square| square % (SIDE - 1) + square / (SIDE - 1) * SIDE)
            .flat_map(|at| [[at, at + 1, at + SIDE], [at + 1, at + SIDE + 1, at + SIDE]])
            .collect();
        // Any order but a good one.
        triangles.sort_by_key(|triangle| triangle[0] * 29 % 83);
        let parts: [Vec<f32>; 5] = [
            corners()
                .flat_map(|[x, y]| [x, (x * y).sin() / 9.0, y])
                .collect(),
            corners().flat_map(|_| [0.0, 1.0, 0.0]).collect(),
            corners().flat_map(|[x, y]| [x / 8.0, y / 8.0]).collect(),
            vec![0.0, 1.5],
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        ];
        let mut bin: Vec<u8> = parts
            .concat()
            .iter()
            .flat_map(|part| part.to_le_bytes())
            .collect();
        let mut at = 0;
        let mut views: Vec<Value> = Vec::new();
        for part in &parts {
            views.push(json!({"buffer": 0, "byteOffset": at, "byteLength": part.len() * 4}));
            at += part.len() * 4;
        }
        views.push(json!({"buffer": 0, "byteOffset": at, "byteLength": triangles.len() * 6}));
        bin.extend(
            triangles
                .iter()
                .flatten()
                .flat_map(|corner| (*corner as u16).to_le_bytes()),
        );
        let count = SIDE * SIDE;
        let json = json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "Tile", "mesh": 0, "extras": {"locus": {"Solid": "AsSeen"}}}],
            "meshes": [{"primitives": [
                {"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 5, "material": 0},
                {"attributes": {"POSITION": 0}, "indices": 5, "material": 1},
            ]}],
            "materials": [{
                "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicRoughnessTexture": {"index": 1}},
                "normalTexture": {"index": 2},
            }, {
                "alphaMode": "BLEND",
                "pbrMetallicRoughness": {"baseColorTexture": {"index": 3}},
            }],
            "textures": [{"source": 0}, {"source": 0}, {"source": 1}, {"source": 2}],
            "images": [{"uri": "a%20colour.png"}, {"uri": "normal.png"}, {"uri": "odd.png"}],
            "animations": [{
                "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}],
                "samplers": [{"input": 3, "output": 4}],
            }],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3", "min": [0, -1, 0], "max": [8, 1, 8]},
                {"bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5126, "count": count, "type": "VEC2"},
                {"bufferView": 3, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1.5]},
                {"bufferView": 4, "componentType": 5126, "count": 2, "type": "VEC3"},
                {"bufferView": 5, "componentType": 5123, "count": triangles.len() * 3, "type": "SCALAR"},
            ],
            "bufferViews": views,
            "buffers": [{"byteLength": bin.len(), "uri": "tile.bin"}],
        });
        for (file, bytes) in [
            (FILE, json.to_string().into_bytes()),
            ("assets/models/tile.bin", bin),
            ("assets/models/a colour.png", png(16, false)),
            ("assets/models/normal.png", png(16, true)),
            ("assets/models/odd.png", png(7, false)),
        ] {
            fs::write(project.path(file), bytes).unwrap();
        }
        project
    }

    fn path(&self, file: impl AsRef<Path>) -> PathBuf {
        self.0.path().join(file)
    }

    /// Cooks the tile, which must work, and says where it is and whether that took any work.
    fn cook(&self, format: Format) -> (PathBuf, bool) {
        match cook(self.0.path(), FILE, format).did {
            Did::Fresh { cooked } => (self.path(cooked), false),
            Did::Cooked { cooked, .. } => (self.path(cooked), true),
            Did::Failed { error } => panic!("{error}"),
        }
    }
}

/// The triangles of a primitive, each as what its corners hold, and begun at the lowest corner.
fn triangles(primitive: &gltf::Primitive, buffer: &[u8], tangents: bool) -> Vec<Vec<Vec<u32>>> {
    let reader = primitive.reader(|_| Some(buffer));
    let bits = |numbers: &[f32]| {
        numbers
            .iter()
            .map(|number| number.to_bits())
            .collect::<Vec<_>>()
    };
    let mut corners: Vec<Vec<u32>> = reader
        .read_positions()
        .unwrap()
        .map(|at| bits(&at))
        .collect();
    if let (Some(normals), Some(uvs)) = (reader.read_normals(), reader.read_tex_coords(0)) {
        for ((corner, normal), uv) in corners.iter_mut().zip(normals).zip(uvs.into_f32()) {
            corner.extend([bits(&normal), bits(&uv)].concat());
        }
    }
    assert_eq!(reader.read_tangents().is_some(), tangents);
    let indices: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
    let mut triangles: Vec<Vec<Vec<u32>>> = (indices.as_chunks::<3>().0.iter())
        .map(|triangle| {
            let mut triangle = triangle.map(|corner| corners[corner as usize].clone());
            let lowest = (0..3).min_by_key(|corner| &triangle[*corner]).unwrap();
            triangle.rotate_left(lowest);
            triangle.to_vec()
        })
        .collect();
    if primitive.material().alpha_mode() != gltf::material::AlphaMode::Blend {
        triangles.sort();
    }
    triangles
}

fn read(path: &Path) -> (gltf::Document, Vec<u8>) {
    let gltf = gltf::Gltf::open(path).unwrap();
    let buffer = (gltf.blob).unwrap_or_else(|| fs::read(path.with_extension("bin")).unwrap());
    (gltf.document, buffer)
}

#[test]
fn the_same_source_gives_the_same_bytes_with_any_number_of_threads() {
    for format in FORMATS {
        let [one, many] = [1, 4].map(|threads| {
            let project = Project::new();
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
            let (cooked, _) = pool.build().unwrap().install(|| project.cook(format));
            let name = cooked.strip_prefix(project.0.path()).unwrap().to_owned();
            (name, fs::read(cooked).unwrap())
        });
        assert!(one == many, "{format:?}");
    }
}

#[test]
fn only_what_changed_is_cooked_and_the_old_is_forgotten() {
    let project = Project::new();
    let (first, worked) = project.cook(Format::Bc7);
    assert!(worked);
    assert_eq!(project.cook(Format::Bc7), (first.clone(), false));
    // Another setting stands beside it.
    let (other, worked) = project.cook(Format::Astc);
    assert!(worked && first.exists() && other.exists());
    let mut last = first;
    for file in [FILE, "assets/models/normal.png", "assets/models/tile.bin"] {
        let mut bytes = fs::read(project.path(file)).unwrap();
        match file {
            FILE => bytes.push(b' '),
            "assets/models/normal.png" => bytes = png(8, true),
            _ => bytes[0] = 1,
        }
        fs::write(project.path(file), bytes).unwrap();
        let (next, worked) = project.cook(Format::Bc7);
        assert!(worked && !last.exists(), "{file}");
        last = next;
    }
    fs::remove_file(project.path(FILE)).unwrap();
    let mut told = Vec::new();
    cook_all(project.0.path(), Format::Bc7, |report| told.push(report)).unwrap();
    assert_eq!(
        (told, last.exists(), other.exists()),
        (Vec::new(), false, true)
    );
}

#[test]
fn a_broken_source_says_what_is_wrong_and_the_rest_is_cooked() {
    for (file, bytes, says) in [
        (
            "assets/models/tile.bin",
            Some(&b"short"[..]),
            "ends too early",
        ),
        (
            "assets/models/normal.png",
            Some(b"no picture"),
            "the image 1",
        ),
        ("assets/models/odd.png", None, "assets/models/odd.png"),
        (FILE, Some(b"{}"), "asset"),
    ] {
        let project = Project::new();
        for part in [
            "tile.gltf",
            "tile.bin",
            "a colour.png",
            "normal.png",
            "odd.png",
        ] {
            fs::create_dir_all(project.path("assets/whole")).unwrap();
            let from = project.path("assets/models").join(part);
            fs::copy(from, project.path("assets/whole").join(part)).unwrap();
        }
        match bytes {
            Some(bytes) => fs::write(project.path(file), bytes).unwrap(),
            None => fs::remove_file(project.path(file)).unwrap(),
        }
        let mut told = Vec::new();
        cook_all(project.0.path(), Format::Bc7, |report| told.push(report)).unwrap();
        let [
            Report {
                did: Did::Failed { error },
                ..
            },
            Report {
                did: Did::Cooked { .. },
                ..
            },
        ] = &told[..]
        else {
            panic!("{file}: {told:?}");
        };
        assert!(error.contains(says), "{file}: {error}");
    }
}

#[test]
fn a_cooked_model_has_the_same_nodes_and_triangles() {
    let project = Project::new();
    let (cooked, _) = project.cook(Format::Bc7);
    let (source, source_buffer) = read(&project.path(FILE));
    let (cooked, cooked_buffer) = read(&cooked);
    let [old, new] = [&source, &cooked].map(|gltf| gltf.clone().into_json());
    assert_eq!(json!(old.nodes), json!(new.nodes));
    assert_eq!(json!(old.scenes), json!(new.scenes));
    assert_eq!(json!(old.materials), json!(new.materials));
    let primitives = |gltf: &gltf::Document| {
        gltf.meshes()
            .flat_map(|mesh| mesh.primitives().collect::<Vec<_>>().into_iter())
            .count()
    };
    assert_eq!((primitives(&source), primitives(&cooked)), (2, 2));
    for (old, new) in source.meshes().zip(cooked.meshes()) {
        for (old, new) in old.primitives().zip(new.primitives()) {
            let has_normal_map = new.material().normal_texture().is_some();
            assert!(
                triangles(&old, &source_buffer, false)
                    == triangles(&new, &cooked_buffer, has_normal_map),
                "{}",
                new.index()
            );
            let bounds = |primitive: &gltf::Primitive| {
                let places = primitive.get(&Semantic::Positions).unwrap();
                (places.min(), places.max())
            };
            assert_eq!(bounds(&old), bounds(&new));
        }
    }
    let ends = |gltf: &gltf::Document, buffer: &[u8]| {
        let animation = gltf.animations().next().unwrap();
        let channel = animation.channels().next().unwrap();
        let reader = channel.reader(|_| Some(buffer));
        reader.read_inputs().unwrap().collect::<Vec<f32>>()
    };
    assert_eq!(ends(&source, &source_buffer), ends(&cooked, &cooked_buffer));
}

#[test]
fn colours_are_srgb_and_all_else_is_linear_with_every_mip() {
    let project = Project::new();
    for format in FORMATS {
        let (colour, data) = match format {
            Format::Bc7 => (ktx2::Format::BC7_SRGB_BLOCK, ktx2::Format::BC7_UNORM_BLOCK),
            Format::Astc => (
                ktx2::Format::ASTC_4x4_SRGB_BLOCK,
                ktx2::Format::ASTC_4x4_UNORM_BLOCK,
            ),
        };
        let (cooked, _) = project.cook(format);
        let (gltf, buffer) = read(&cooked);
        let textures: BTreeMap<usize, ktx2::Reader<Vec<u8>>> = (gltf.textures())
            .map(|texture| {
                let gltf::image::Source::View { view, mime_type } = texture.source().source()
                else {
                    panic!("all in one file");
                };
                assert_eq!(mime_type, "image/ktx2");
                let bytes = buffer[view.offset()..][..view.length()].to_vec();
                (texture.index(), ktx2::Reader::new(bytes).unwrap())
            })
            .collect();
        let found: Vec<_> = (textures.values())
            .map(|texture| {
                let header = texture.header();
                (
                    header.format.unwrap(),
                    header.pixel_width,
                    header.level_count,
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                (colour, 16, 5),
                (data, 16, 5),
                (data, 16, 5),
                // Its sides are no multiple of a block's.
                (ktx2::Format::R8G8B8A8_SRGB, 7, 3),
            ]
        );
        for (level, mip) in textures[&2].levels().enumerate() {
            let side = 16 >> level;
            let mut texels = vec![0_u32; side * side];
            match format {
                Format::Bc7 => texture2ddecoder::decode_bc7(mip.data, side, side, &mut texels),
                Format::Astc => {
                    texture2ddecoder::decode_astc_4_4(mip.data, side, side, &mut texels)
                }
            }
            .unwrap();
            for texel in texels {
                let [z, y, x, _] = texel
                    .to_le_bytes()
                    .map(|part| f32::from(part) / 127.5 - 1.0);
                let length = (x * x + y * y + z * z).sqrt();
                // The source's own, at level 0, are not all of length 1.
                assert!(
                    level == 0 || (length - 1.0).abs() < 0.1,
                    "{format:?} {level}: {length}"
                );
            }
        }
    }
}

/// A model from a stranger must not have the engine read what is not the project's.
#[test]
fn a_model_names_only_files_of_the_project() {
    let rows = [
        ("a.png", Some("assets/models/a.png")),
        ("./a%20b.png", Some("assets/models/a b.png")),
        ("../textures/a.png", Some("assets/textures/a.png")),
        ("../../a.png", Some("a.png")),
        ("../../../a.png", None),
        ("%2e%2e/../../a.png", None),
        ("b/../../../../a.png", None),
        ("/etc/a.png", None),
        ("file:///etc/a.png", None),
        ("..\\..\\..\\a.png", None),
        ("C:/a.png", None),
    ];
    for (uri, expected) in rows {
        for kind in ["images", "buffers"] {
            let json = serde_json::json!({"asset": {"version": "2.0"}, kind: [{"uri": uri}]});
            let found = locus_cook::beside("assets/models/tree.gltf", json.to_string().as_bytes());
            match expected {
                Some(path) => assert_eq!(found, Ok(vec![path.to_owned()]), "{uri}"),
                None => assert!(found.unwrap_err().contains("not in the project"), "{uri}"),
            }
        }
    }
}

/// Bevy leaves these numbers out, and a weave drawn at full height sparkles.
#[test]
fn the_strength_of_bumps_and_occlusion_is_worked_in() {
    let project = Project::new();
    let text = fs::read_to_string(project.path(FILE)).unwrap();
    let mut json: Value = serde_json::from_str(&text).unwrap();
    json["materials"][0]["normalTexture"]["scale"] = 0.25.into();
    // The other one has it in full.
    json["materials"][1]["normalTexture"] = json!({"index": 2});
    json["materials"][0]["occlusionTexture"] = json!({"index": 1, "strength": 0.5});
    fs::write(project.path(FILE), json.to_string()).unwrap();
    for (file, texel) in [
        ("a colour.png", [55, 90, 200, 255]),
        ("normal.png", [189, 46, 204, 255]),
    ] {
        let plain = RgbaImage::from_pixel(8, 8, image::Rgba(texel));
        plain
            .save(project.path("assets/models").join(file))
            .unwrap();
    }
    let (cooked, _) = project.cook(Format::Bc7);
    let (gltf, buffer) = read(&cooked);
    let first = |texture: usize| {
        let texture = gltf.textures().nth(texture).unwrap();
        let gltf::image::Source::View { view, .. } = texture.source().source() else {
            panic!("all in one file");
        };
        let bytes = buffer[view.offset()..][..view.length()].to_vec();
        let texture = ktx2::Reader::new(bytes).unwrap();
        let mut texels = vec![0_u32; 64];
        texture2ddecoder::decode_bc7(texture.levels().next().unwrap().data, 8, 8, &mut texels)
            .unwrap();
        let [blue, green, red, _] = texels[0].to_le_bytes();
        [red, green, blue]
    };
    let near = |texel: [u8; 3], expected: [u8; 3]| {
        let is_near = texel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2);
        assert!(is_near, "{texel:?}, not {expected:?}");
    };
    // The colour that is the same file stays; of the numbers only red is occlusion.
    near(first(0), [55, 90, 200]);
    near(first(1), [155, 90, 200]);
    let bumps = |material: usize| {
        let material = gltf.materials().nth(material).unwrap();
        first(material.normal_texture().unwrap().texture().index())
    };
    // It leans a quarter as far.
    near(bumps(0), [152, 95, 248]);
    near(bumps(1), [189, 46, 204]);
}

type Moved = ([u32; 3], Vec<(usize, u32)>);

/// The corners of a primitive, each as its place and the nodes that move it, those with no weight left out.
fn moved(node: &gltf::Node, buffer: &[u8]) -> Vec<Moved> {
    let primitive = node.mesh().unwrap().primitives().next().unwrap();
    let bones: Vec<usize> = node
        .skin()
        .unwrap()
        .joints()
        .map(|bone| bone.index())
        .collect();
    let reader = primitive.reader(|_| Some(buffer));
    let hung = reader.read_joints(0).unwrap().into_u16();
    let hung = hung.zip(reader.read_weights(0).unwrap().into_f32());
    let corners = reader.read_positions().unwrap().zip(hung);
    (corners.map(|(place, (joints, weights))| {
        let hung = joints
            .into_iter()
            .zip(weights)
            .filter(|(_, weight)| *weight > 0.0);
        let hung = hung.map(|(bone, weight)| (bones[usize::from(bone)], weight.to_bits()));
        (place.map(f32::to_bits), hung.collect())
    }))
    .collect()
}

#[test]
fn a_model_that_stands_becomes_simpler_and_a_leafy_one_four_pictures() {
    let dir = tempfile::tempdir().unwrap();
    // One cube on another that is turned over, which is half as large.
    let half = json!([0.5, 0, 0, 0, 0, -0.5, 0, 0, 0, 0, 0.5, 0, 0, 1.5, 0, 1]);
    let nodes = json!([{"mesh": 0, "children": [1]}, {"mesh": 0, "matrix": half}]);
    model::put(dir.path(), "cubes.glb", &model::glb(nodes, json!({})));
    let still = locus_cook::still(dir.path(), "assets/cubes.glb", 0)
        .unwrap()
        .unwrap();
    assert_eq!((still.low, still.high), ([-1.0; 3], [1.0, 2.0, 1.0]));
    assert!(still.views.is_none() && !still.is_leafy);
    let counts = still.levels.iter().map(|level| level.indices.len());
    assert!(counts.is_sorted_by(|finer, coarser| finer > coarser));
    // What is mirrored is not inside out.
    let first = &still.levels[0];
    for three in first.indices.as_chunks::<3>().0 {
        let [a, b, c] = three.map(|at| Vec3::from(first.places[at as usize]));
        let middle = match a.min(b).min(c).y >= 1.0 {
            true => Vec3::Y * 1.5,
            false => Vec3::ZERO,
        };
        let out = (a + b + c) / 3.0 - middle;
        assert!((b - a).cross(c - a).dot(out) > 0.0, "{a} {b} {c}");
    }

    // A square that faces to the left, and is seen from the right too.
    let leaf = json!({
        "materials": [{"alphaMode": "MASK", "doubleSided": true, "pbrMetallicRoughness": {"baseColorFactor": [0, 1, 0, 1]}}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 2, "material": 0}]}],
    });
    model::put(
        dir.path(),
        "leaf.glb",
        &model::glb(json!([{"mesh": 0}]), leaf),
    );
    let still = locus_cook::still(dir.path(), "assets/leaf.glb", 0)
        .unwrap()
        .unwrap();
    assert!(still.is_leafy);
    let views = still.views.unwrap();
    let mut side = Views::WIDTH;
    for (colors, normals) in views.colors.iter().zip(&views.normals) {
        assert_eq!(
            (colors.len(), normals.len()),
            (side * side * 4, side * side * 4)
        );
        side /= 2;
    }
    let texel =
        |of: &[Vec<u8>], x: usize, y: usize| of[0][(y * Views::WIDTH + x) * 4..][..4].to_vec();
    let quarter = Views::WIDTH / 4;
    for (x, y) in [(3, 1), (3, 3)] {
        let (x, y) = (x * quarter, y * quarter);
        assert_eq!(texel(&views.colors, x, y), [0, 255, 0, 255]);
        assert_eq!(
            texel(&views.normals, x, y),
            [128, 128, 255, 255],
            "towards who looks"
        );
    }
    for (x, y) in [(1, 1), (1, 3)] {
        assert_eq!(
            texel(&views.colors, x * quarter, y * quarter)[3],
            0,
            "from its edge"
        );
    }
}

#[test]
fn a_figure_has_fewer_triangles_and_only_the_bones_it_needs_far_away() {
    let dir = tempfile::tempdir().unwrap();
    let (json, bin) = puppet::puppet();
    model::put(dir.path(), "puppet.glb", &model::pack(&json, &bin));
    let Did::Cooked { cooked, .. } = cook(dir.path(), "assets/puppet.glb", Format::Bc7).did else {
        panic!("it can be cooked");
    };
    let (source, source_buffer) = read(&dir.path().join("assets/puppet.glb"));
    let (cooked, buffer) = read(&dir.path().join(cooked));
    let said = |extras: &gltf::json::Extras| -> Value {
        let extras: Value = serde_json::from_str(extras.as_ref().unwrap().get()).unwrap();
        extras["locus"].clone()
    };
    let count = |primitive: &gltf::Primitive| primitive.indices().unwrap().count() / 3;
    let all: Vec<gltf::Node> = cooked.nodes().collect();

    for (at, bones) in [(0, vec![3]), (1, vec![4, 5])] {
        let own = moved(&source.nodes().nth(at).unwrap(), &source_buffer);
        let node = &all[at];
        let skin = node.skin().unwrap();
        assert_eq!(
            skin.joints().map(|bone| bone.index()).collect::<Vec<_>>(),
            bones
        );
        let matrices = skin
            .reader(|_| Some(&buffer))
            .read_inverse_bind_matrices()
            .unwrap();
        // The bones are numbered by their heights, after two others.
        for (bone, matrix) in bones.iter().zip(matrices) {
            assert_eq!(matrix[3][1], 2.0 - *bone as f32);
        }
        assert!(
            moved(node, &buffer)
                .iter()
                .all(|corner| own.contains(corner))
        );

        let primitive = node.mesh().unwrap().primitives().next().unwrap();
        assert_eq!(count(&primitive), puppet::TRIANGLES);
        let levels = said(primitive.extras());
        let levels = levels["levels"].as_array().unwrap();
        assert!(levels.len() >= 2, "{levels:?}");
        let mut last = (puppet::TRIANGLES, 0.0);
        for level in levels {
            let mesh = level[0].as_u64().unwrap() as usize;
            // It has a node in no scene, or its bones would not be read.
            let node = all
                .iter()
                .find(|node| node.mesh().is_some_and(|own| own.index() == mesh));
            let node = node.unwrap();
            assert_eq!(node.skin().unwrap().index(), skin.index());
            let primitive = node.mesh().unwrap().primitives().next().unwrap();
            let now = (count(&primitive), level[1].as_f64().unwrap());
            assert!(
                now.0 * 2 < last.0 && now.1 >= last.1,
                "{now:?} after {last:?}"
            );
            assert!(now.1 < 0.2, "a ball of a metre: {now:?}");
            assert!(
                moved(node, &buffer)
                    .iter()
                    .all(|corner| own.contains(corner))
            );
            last = now;
        }
    }
    // The shape that was said by one corner is there for all, and moves that one still.
    let below = all[0].mesh().unwrap().primitives().next().unwrap();
    let reader = below.reader(|_| Some(&buffer));
    let (places, _, _) = reader.read_morph_targets().next().unwrap();
    let moved_most: f32 = places.unwrap().map(|by| by[1]).sum();
    assert_eq!(moved_most, 1.0);

    let shown: Vec<usize> = cooked
        .scenes()
        .next()
        .unwrap()
        .nodes()
        .map(|node| node.index())
        .collect();
    let [0, 1, 2, far] = shown[..] else {
        panic!("one node more: {shown:?}");
    };
    let far = &all[far];
    let about = said(far.extras());
    assert_eq!(about["stands_for"], json!([0, 1]));
    assert!((0.0..0.2).contains(&about["far"].as_f64().unwrap()));
    // What the hat moves is too little to count, and the head does it.
    let bones: Vec<usize> = far
        .skin()
        .unwrap()
        .joints()
        .map(|bone| bone.index())
        .collect();
    assert_eq!(bones, [3, 4]);
    let primitive = far.mesh().unwrap().primitives().next().unwrap();
    assert!((500..=3000).contains(&count(&primitive)));
    let reader = primitive.reader(|_| Some(&buffer));
    let colors = reader.read_colors(0).unwrap().into_rgb_f32();
    let mut colors = reader.read_positions().unwrap().zip(colors);
    assert!(colors.all(|(place, color)| match place[1] < 1.45 {
        true => color == [1.0, 0.0, 0.0],
        false => place[1] < 1.55 || color == [0.0, 0.0, 1.0],
    }));
}
