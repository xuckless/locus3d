//! Writes a glTF file anew: with the same nodes, materials and animations, and with cooked textures and meshes.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use gltf::Glb;
use gltf::binary::Header;
use image::RgbaImage;
use rayon::prelude::*;
use serde_json::{Map, Value, json};

use crate::far;
use crate::mesh::{self, Level, Stream};
use crate::source::Source;
use crate::still::Still;
use crate::{Format, Role, texture};

pub struct Made {
    pub bytes: Vec<u8>,
    pub textures: usize,
    pub meshes: usize,
}

/// The bytes of a number, by glTF's name for its type.
const NUMBERS: [(u64, usize); 6] = [
    (5120, 1),
    (5121, 1),
    (5122, 2),
    (5123, 2),
    (5125, 4),
    (FLOAT, 4),
];
const FLOAT: u64 = 5126;
/// How many numbers there are of each.
const SHAPES: [(&str, usize); 7] = [
    ("SCALAR", 1),
    ("VEC2", 2),
    ("VEC3", 3),
    ("VEC4", 4),
    ("MAT2", 4),
    ("MAT3", 9),
    ("MAT4", 16),
];

const TOO_SHORT: &str = "the file ends too early";

pub fn number(value: &Value) -> usize {
    value.as_u64().unwrap_or(0) as usize
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The source with its buffers, and what has been written so far.
struct Kitchen<'a> {
    source: &'a Source<'a>,
    buffers: Vec<Cow<'a, [u8]>>,
    accessors: Vec<Value>,
    views: Vec<Value>,
    blob: Vec<u8>,
    /// Where the source's own went that were taken over as they were.
    kept_accessors: BTreeMap<usize, usize>,
    kept_views: BTreeMap<usize, usize>,
    /// Those that no node of the source has: what stands for others from far away.
    meshes: Vec<Value>,
}

/// A mesh with one material, with what glTF says of each of its streams.
struct Part {
    abouts: Vec<Value>,
    streams: Vec<Stream>,
    indices: Vec<u32>,
    levels: Vec<Level>,
}

impl Part {
    /// The bones that move it, by their places in the skin.
    fn bones(&self, primitive: &Value) -> BTreeSet<usize> {
        let names: Vec<&String> = names(primitive).map(|(name, _)| name).collect();
        let mut used = BTreeSet::new();
        for (at, name) in names.iter().enumerate() {
            let weights = name
                .strip_prefix(JOINTS)
                .map(|set| format!("WEIGHTS_{set}"));
            let weights =
                weights.and_then(|weights| names.iter().position(|name| **name == weights));
            let Some(weights) = weights else {
                continue;
            };
            let numbers = |at: usize| {
                let Stream { size, data } = &self.streams[at];
                let each = bytes_of(&self.abouts[at]).expect("it has been read");
                data.chunks_exact(*size)
                    .flat_map(move |corner| corner[..each * 4].chunks_exact(each))
            };
            let all = numbers(at).zip(numbers(weights));
            let all = all.filter(|(_, weight)| weight.iter().any(|byte| *byte != 0));
            used.extend(all.map(|(bone, _)| index(bone)));
        }
        used
    }
}

const JOINTS: &str = "JOINTS_";

/// The bytes of one number of an accessor, if it is of a kind that glTF knows.
fn bytes_of(about: &Value) -> Option<usize> {
    let mut numbers = NUMBERS.iter();
    let found = numbers.find(|(name, _)| about["componentType"] == *name);
    found.map(|(_, bytes)| *bytes)
}

fn index(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .rev()
        .fold(0, |all, byte| all << 8 | usize::from(*byte))
}

/// Names the bones by their places among those that are used.
fn renamed(Stream { size, data }: &Stream, each: usize, used: &[usize]) -> Stream {
    let mut data = data.clone();
    for corner in data.chunks_exact_mut(*size) {
        for bone in corner[..each * 4].chunks_exact_mut(each) {
            // One that has no part in it may be any.
            let new = used.binary_search(&index(bone)).unwrap_or(0);
            bone.copy_from_slice(&new.to_le_bytes()[..each]);
        }
    }
    Stream { size: *size, data }
}

/// The streams that a primitive names, in one order for reading and writing: those of the mesh, then of each morph target.
fn names(primitive: &Value) -> impl Iterator<Item = (&String, &Value)> {
    let targets = list(&primitive["targets"]);
    let all = [&primitive["attributes"]].into_iter().chain(targets);
    all.filter_map(Value::as_object).flatten()
}

impl<'a> Kitchen<'a> {
    fn new(source: &'a Source<'a>) -> Result<Self, String> {
        let buffers = list(&source.json["buffers"]).iter();
        let buffers = buffers.map(|buffer| match buffer["uri"].as_str() {
            Some(uri) => source.uri(uri),
            None => Ok(Cow::Borrowed(&*source.blob)),
        });
        Ok(Self {
            source,
            buffers: buffers.collect::<Result<_, _>>()?,
            accessors: Vec::new(),
            views: Vec::new(),
            blob: Vec::new(),
            kept_accessors: BTreeMap::new(),
            kept_views: BTreeMap::new(),
            meshes: Vec::new(),
        })
    }

    fn image(&self, index: usize) -> Option<RgbaImage> {
        let image = &self.source.json["images"][index];
        let bytes = match image["uri"].as_str() {
            Some(uri) => self.source.uri(uri).ok()?,
            None => self.view_bytes(number(&image["bufferView"])).ok()?.into(),
        };
        Some(image::load_from_memory(&bytes).ok()?.into_rgba8())
    }

    fn view_bytes(&self, view: usize) -> Result<&[u8], String> {
        let view = &self.source.json["bufferViews"][view];
        let buffer = &self.buffers[number(&view["buffer"])];
        let bytes = buffer.get(number(&view["byteOffset"])..);
        let bytes = bytes.and_then(|bytes| bytes.get(..number(&view["byteLength"])));
        Ok(bytes.ok_or(TOO_SHORT)?)
    }

    fn add_view(&mut self, bytes: &[u8], more: Value) -> usize {
        self.blob.resize(self.blob.len().next_multiple_of(4), 0);
        let mut view =
            json!({"buffer": 0, "byteOffset": self.blob.len(), "byteLength": bytes.len()});
        if let (Some(view), Value::Object(more)) = (view.as_object_mut(), more) {
            view.extend(more);
        }
        self.blob.extend(bytes);
        self.views.push(view);
        self.views.len() - 1
    }

    fn add_accessor(&mut self, about: Value) -> usize {
        self.accessors.push(about);
        self.accessors.len() - 1
    }

    fn keep_view(&mut self, view: usize) -> Result<usize, String> {
        if let Some(kept) = self.kept_views.get(&view) {
            return Ok(*kept);
        }
        let bytes = self.view_bytes(view)?.to_vec();
        let about = &self.source.json["bufferViews"][view];
        let more = ["byteStride", "target"].into_iter();
        let more: Map<_, _> =
            (more.filter_map(|key| Some((key.into(), about.get(key)?.clone())))).collect();
        let kept = self.add_view(&bytes, more.into());
        self.kept_views.insert(view, kept);
        Ok(kept)
    }

    /// Takes over an accessor as it is, and points to it from where the old one was named.
    fn keep(&mut self, accessor: &mut Value) -> Result<(), String> {
        let old = number(accessor);
        if !self.kept_accessors.contains_key(&old) {
            let mut about = self.source.json["accessors"][old].clone();
            for place in ["", "/sparse/indices", "/sparse/values"] {
                if let Some(view) = about
                    .pointer_mut(place)
                    .and_then(|part| part.get_mut("bufferView"))
                {
                    *view = self.keep_view(number(view))?.into();
                }
            }
            let kept = self.add_accessor(about);
            self.kept_accessors.insert(old, kept);
        }
        *accessor = self.kept_accessors[&old].into();
        Ok(())
    }

    /// What an accessor holds, with what is said of it. `None` if it is of a kind that glTF does not know.
    fn stream(&self, accessor: usize) -> Result<Option<(Value, Stream)>, String> {
        let about = &self.source.json["accessors"][accessor];
        let count = SHAPES.iter().find(|(name, _)| about["type"] == *name);
        let (Some(each), Some((_, parts))) = (bytes_of(about), count) else {
            return Ok(None);
        };
        let size = each * parts;
        let padded = size.next_multiple_of(4);
        let count = number(&about["count"]);
        let mut data = match about.get("bufferView") {
            Some(_) => self.numbers(about, size, count)?,
            None => {
                // It may be nonsense, and nothing else says that there is so much.
                let all = count
                    .checked_mul(padded)
                    .filter(|all| *all <= u32::MAX as usize);
                vec![0; all.ok_or(TOO_SHORT)?]
            }
        };
        let mut about = about.clone();
        // Shapes that a face can take are most often said by the few corners that they move.
        if let Some(sparse) = about
            .as_object_mut()
            .and_then(|about| about.remove("sparse"))
        {
            let count = number(&sparse["count"]);
            let Some(each) = bytes_of(&sparse["indices"]) else {
                return Ok(None);
            };
            let corners = self.numbers(&sparse["indices"], each, count)?;
            let values = self.numbers(&sparse["values"], size, count)?;
            for (corner, value) in corners
                .as_chunks::<4>()
                .0
                .iter()
                .zip(values.chunks_exact(padded))
            {
                let at = u32::from_le_bytes(*corner) as usize * padded;
                let place = data.get_mut(at..at + padded).ok_or(TOO_SHORT)?;
                place.copy_from_slice(value);
            }
        }
        Ok(Some((about, Stream { size: padded, data })))
    }

    /// So many things of `size` bytes from the view that something names, each padded to a multiple of four.
    fn numbers(&self, about: &Value, size: usize, count: usize) -> Result<Vec<u8>, String> {
        let view = number(&about["bufferView"]);
        let bytes = self.view_bytes(view)?;
        let stride = self.source.json["bufferViews"][view]
            .get("byteStride")
            .map_or(size, number);
        let first = number(&about["byteOffset"]);
        // Before anything is made for a number of corners that may be nonsense.
        let end = (stride.checked_mul(count.saturating_sub(1)))
            .and_then(|last| last.checked_add(first)?.checked_add(size));
        if count > 0 && end.is_none_or(|end| end > bytes.len()) {
            return Err(TOO_SHORT.into());
        }
        let mut data = Vec::with_capacity(count * size.next_multiple_of(4));
        for corner in 0..count {
            data.extend(&bytes[first + corner * stride..][..size]);
            data.resize(data.len().next_multiple_of(4), 0);
        }
        Ok(data)
    }

    /// Cooks a primitive; `None` if it is better left as it is.
    fn part(&self, primitive: &Value) -> Result<Option<Part>, String> {
        const TRIANGLES: u64 = 4;
        if primitive.get("mode").is_some_and(|mode| *mode != TRIANGLES) {
            return Ok(None);
        }
        let read: Result<Option<Vec<_>>, String> = names(primitive)
            .map(|(_, accessor)| self.stream(number(accessor)))
            .collect();
        let Some((mut abouts, mut streams)) =
            read?.map(|all| all.into_iter().unzip::<_, _, Vec<_>, Vec<_>>())
        else {
            return Ok(None);
        };
        let indices = match primitive.get("indices") {
            None => None,
            Some(accessor) => match self.stream(number(accessor))? {
                None => return Ok(None),
                // Each has been padded to four bytes, lowest first.
                Some((_, Stream { data, .. })) => {
                    Some(bytemuck::pod_collect_to_vec::<u8, u32>(&data))
                }
            },
        };
        let count = abouts
            .first()
            .map_or(0, |about: &Value| number(&about["count"]));
        let corners = indices.as_ref().map_or(count, Vec::len);
        if corners == 0
            || !corners.is_multiple_of(3)
            || abouts.iter().any(|about| number(&about["count"]) != count)
        {
            return Ok(None);
        }
        if indices
            .iter()
            .flatten()
            .any(|corner| *corner as usize >= count)
        {
            return Err("a triangle has a corner that is not there".into());
        }
        // Those of the mesh itself come first, so a morph target's are not found.
        let find = |name: &str, shape: &str, abouts: &[Value]| {
            let at = names(primitive).position(|(other, _)| other == name)?;
            let is_plain = abouts[at]["componentType"] == FLOAT && abouts[at]["type"] == shape;
            (is_plain && primitive["attributes"].get(name).is_some()).then_some(at)
        };
        let places = find("POSITION", "VEC3", &abouts);
        let material = primitive.get("material").map(number);
        let material = material.map_or(&Value::Null, |at| &self.source.json["materials"][at]);
        if material.get("normalTexture").is_some()
            && primitive["attributes"].get(TANGENT).is_none()
            && let Some(places) = places
            && let Some(normals) = find("NORMAL", "VEC3", &abouts)
            && let Some(uvs) = find("TEXCOORD_0", "VEC2", &abouts)
            && let Some(tangents) = mesh::tangents(
                &streams[places],
                &streams[normals],
                &streams[uvs],
                indices.clone(),
            )
        {
            abouts.push(json!({"componentType": FLOAT, "type": "VEC4"}));
            streams.push(tangents);
        }
        let painted = material["alphaMode"] == "BLEND";
        let normals = find("NORMAL", "VEC3", &abouts);
        let indices = mesh::order(&mut streams, indices, count, places, painted);
        let levels = match places {
            Some(places) if !painted => mesh::levels(
                &streams,
                &indices,
                places,
                normals,
                material["doubleSided"] == true,
            ),
            _ => Vec::new(),
        };
        Ok(Some(Part {
            abouts,
            streams,
            indices,
            levels,
        }))
    }

    /// Writes a part and its levels. `bones` are those of the skin that it is to have, if not all. `first` is the number of
    /// meshes in the source.
    fn serve(&mut self, part: &Part, primitive: &mut Value, bones: Option<&[usize]>, first: usize) {
        let mut levels = Vec::new();
        for level in &part.levels {
            let mut own = primitive.clone();
            self.write(
                &part.abouts,
                &level.streams,
                &level.indices,
                &mut own,
                bones,
            );
            levels.push(json!([first + self.meshes.len(), level.error]));
            self.meshes.push(json!({"primitives": [own]}));
        }
        self.write(&part.abouts, &part.streams, &part.indices, primitive, bones);
        if !levels.is_empty() && (primitive.get("extras")).is_none_or(Value::is_object) {
            primitive["extras"][OWN] = json!({"levels": levels});
        }
    }

    /// Writes a mesh, and names what it is made of in its primitive.
    fn write(
        &mut self,
        abouts: &[Value],
        streams: &[Stream],
        indices: &[u32],
        primitive: &mut Value,
        bones: Option<&[usize]>,
    ) {
        let names: Vec<bool> = (names(primitive).map(|(name, _)| name.starts_with(JOINTS)))
            .chain(std::iter::repeat(false))
            .take(abouts.len())
            .collect();
        let mut accessors = Vec::new();
        for ((about, stream), has_bones) in abouts.iter().zip(streams).zip(names) {
            let named = bones.filter(|_| has_bones);
            let named =
                named.map(|bones| renamed(stream, bytes_of(about).expect("as above"), bones));
            let Stream { size, data } = named.as_ref().unwrap_or(stream);
            let mut about = about.clone();
            // For the GPU's vertex buffers.
            about["bufferView"] = self
                .add_view(data, json!({"byteStride": size, "target": 34962}))
                .into();
            about["byteOffset"] = 0.into();
            about["count"] = (data.len() / size).into();
            accessors.push(self.add_accessor(about));
        }
        let Some(primitive) = primitive.as_object_mut() else {
            return;
        };
        let mut accessors = accessors.into_iter();
        for (named, accessor) in named(primitive).into_iter().zip(&mut accessors) {
            *named = accessor.into();
        }
        if let Some(tangents) = accessors.next() {
            primitive["attributes"][TANGENT] = tangents.into();
        }
        let corners = indices.iter();
        // The highest number of 16 bits may mean that a strip ends.
        let (kind, bytes): (u64, Vec<u8>) = match corners.clone().max() < Some(&u32::from(u16::MAX))
        {
            true => (
                5123,
                corners
                    .flat_map(|corner| (*corner as u16).to_le_bytes())
                    .collect(),
            ),
            false => (
                5125,
                corners.flat_map(|corner| corner.to_le_bytes()).collect(),
            ),
        };
        // For its index buffers.
        let view = self.add_view(&bytes, json!({"target": 34963}));
        let indices = json!({"bufferView": view, "componentType": kind, "type": "SCALAR", "count": indices.len()});
        primitive.insert("indices".into(), self.add_accessor(indices).into());
    }
}

const TANGENT: &str = "TANGENT";
/// What the cooker says to the engine, in the `extras` of a primitive or a node.
pub const OWN: &str = "locus";

/// A figure from far away, with its skin and the nodes that it stands for.
struct Figure {
    far: far::Far,
    skin: usize,
    nodes: Vec<usize>,
}

impl Kitchen<'_> {
    /// The bones that each mesh uses, by their places in its skin. Without those that are better left as they are.
    fn bones(&self, parts: &BTreeMap<String, Option<Part>>) -> BTreeMap<usize, Vec<usize>> {
        let mut all = BTreeMap::new();
        'meshes: for (index, mesh) in list(&self.source.json["meshes"]).iter().enumerate() {
            let mut used = BTreeSet::new();
            let mut has_bones = false;
            for primitive in list(&mesh["primitives"]) {
                let Some(part) = &parts[&primitive.to_string()] else {
                    continue 'meshes;
                };
                has_bones |= primitive["attributes"].get("JOINTS_0").is_some();
                used.extend(part.bones(primitive));
            }
            let nodes = list(&self.source.json["nodes"]).iter();
            let mut skins = (nodes.filter(|node| node.get("mesh").map(number) == Some(index)))
                .filter_map(|node| Some(&self.source.json["skins"][number(node.get("skin")?)]));
            let fits = |skin: &Value| {
                let bones = list(&skin["joints"]).len();
                let matrices = skin.get("inverseBindMatrices").map(number);
                used.last().is_none_or(|last| *last < bones)
                    && matrices.is_none_or(|matrices| {
                        matches!(self.stream(matrices), Ok(Some((_, stream))) if stream.data.len() >= bones * 64)
                    })
            };
            if has_bones && !used.is_empty() && skins.all(fits) {
                all.insert(index, used.into_iter().collect());
            }
        }
        all
    }

    /// What each skin's nodes are together from far away.
    fn figures(&self) -> Result<Vec<Figure>, String> {
        let gltf = gltf::Gltf::from_slice(self.source.bytes).map_err(|error| error.to_string())?;
        let parents: BTreeMap<usize, usize> = (gltf.nodes())
            .flat_map(|node| {
                node.children()
                    .map(|child| (child.index(), node.index()))
                    .collect::<Vec<_>>()
            })
            .collect();
        let figure = |skin: gltf::Skin| {
            // Those that the first scene shows, as the others have no place in it.
            let nodes: Vec<gltf::Node> = (gltf.nodes())
                // Hair is lines, and has a form of its own for afar.
                .filter(|node| {
                    let mut parts = node.mesh().into_iter().flat_map(|mesh| mesh.primitives());
                    parts.any(|part| part.mode() == gltf::mesh::Mode::Triangles)
                })
                .filter(|node| node.skin().is_some_and(|own| own.index() == skin.index()))
                .collect();
            let bones: Vec<usize> = skin.joints().map(|bone| bone.index()).collect();
            let above = |bone: &usize| {
                let up = std::iter::successors(parents.get(bone), |node| parents.get(node));
                up.take(gltf.nodes().len())
                    .find_map(|node| bones.iter().position(|bone| bone == node))
            };
            let above: Vec<Option<usize>> = bones.iter().map(above).collect();
            Some(Figure {
                far: far::figure(&nodes, &self.buffers, &above, |index| self.image(index))?,
                skin: skin.index(),
                nodes: nodes.iter().map(gltf::Node::index).collect(),
            })
        };
        Ok(gltf.skins().filter_map(figure).collect())
    }

    /// Writes a skin of some bones of one of the source's.
    fn skin(&mut self, skin: usize, bones: &[usize]) -> Result<Value, String> {
        let mut own = self.source.json["skins"][skin].clone();
        let all = list(&self.source.json["skins"][skin]["joints"]);
        own["joints"] = bones.iter().map(|bone| all[*bone].clone()).collect();
        if let Some(matrices) = own.get("inverseBindMatrices").map(number)
            && let Some((mut about, Stream { data, .. })) = self.stream(matrices)?
        {
            let few: Vec<u8> = (bones
                .iter()
                .flat_map(|bone| &data[bone * 64..][..64])
                .copied())
            .collect();
            about["bufferView"] = self.add_view(&few, json!({})).into();
            about["byteOffset"] = 0.into();
            about["count"] = bones.len().into();
            own["inverseBindMatrices"] = self.add_accessor(about).into();
        }
        Ok(own)
    }

    /// Gives each mesh a skin of the bones that it uses, and puts the figures into the scenes. `levels` are the meshes that
    /// stand for others, after these.
    fn dress(
        &mut self,
        json: &mut Value,
        bones: &BTreeMap<usize, Vec<usize>>,
        levels: &[(usize, usize)],
        figures: Vec<Figure>,
    ) -> Result<(), String> {
        let mut skins: Vec<Value> = Vec::new();
        let mut made: BTreeMap<(usize, Option<&[usize]>), usize> = BTreeMap::new();
        let mut nodes = json["nodes"].as_array().cloned().unwrap_or_default();
        let mut worn = BTreeMap::new();
        for node in &mut nodes {
            let Some(skin) = node.get("skin").map(number) else {
                continue;
            };
            let mesh = node.get("mesh").map(number);
            let bones = mesh.and_then(|mesh| bones.get(&mesh)).map(Vec::as_slice);
            let new = match made.get(&(skin, bones)) {
                Some(new) => *new,
                None => {
                    let own = match bones {
                        Some(bones) => self.skin(skin, bones)?,
                        None => {
                            let mut own = self.source.json["skins"][skin].clone();
                            if let Some(matrices) = own.get_mut("inverseBindMatrices") {
                                self.keep(matrices)?;
                            }
                            own
                        }
                    };
                    skins.push(own);
                    made.insert((skin, bones), skins.len() - 1);
                    skins.len() - 1
                }
            };
            node["skin"] = new.into();
            worn.extend(mesh.map(|mesh| (mesh, new)));
        }
        // Bevy's loader gives bones only to meshes that a node with a skin has. These nodes are in no scene.
        for (mesh, level) in levels {
            if let Some(skin) = worn.get(mesh) {
                nodes.push(json!({"mesh": level, "skin": skin}));
            }
        }
        let first = list(&json["meshes"]).len();
        for Figure {
            far,
            skin,
            nodes: stands_for,
        } in figures
        {
            skins.push(self.skin(skin, &far.bones)?);
            let materials = json["materials"]
                .as_array_mut()
                .expect("glTF's own is none of these");
            materials.push(json!({
                "pbrMetallicRoughness": {"metallicFactor": far.metallic, "roughnessFactor": far.roughness},
                "doubleSided": far.double_sided,
            }));
            let mut primitive = json!({"attributes": {}, "material": materials.len() - 1});
            let (mut abouts, mut streams) = (Vec::new(), Vec::new());
            for (name, shape, kind, stream) in far.streams {
                primitive["attributes"][name] = 0.into();
                let mut about = json!({"componentType": kind, "type": shape});
                if name == "POSITION" {
                    about["min"] = json!(far.low);
                    about["max"] = json!(far.high);
                }
                abouts.push(about);
                streams.push(stream);
            }
            self.write(&abouts, &streams, &far.indices, &mut primitive, None);
            self.meshes.push(json!({"primitives": [primitive]}));
            nodes.push(json!({
                "mesh": first + self.meshes.len() - 1,
                "skin": skins.len() - 1,
                "extras": {OWN: {"far": far.error, "stands_for": stands_for}},
            }));
            let own = nodes.len() - 1;
            // In each scene that shows all that it stands for.
            for scene in json["scenes"].as_array_mut().into_iter().flatten() {
                let mut shown: Vec<usize> = list(&scene["nodes"]).iter().map(number).collect();
                let mut at = 0;
                while at < shown.len() {
                    shown.extend(list(&nodes[shown[at]]["children"]).iter().map(number));
                    at += 1;
                }
                if stands_for.iter().all(|node| shown.contains(node))
                    && let Some(roots) = scene["nodes"].as_array_mut()
                {
                    roots.push(own.into());
                }
            }
        }
        json["nodes"] = nodes.into();
        json["skins"] = skins.into();
        Ok(())
    }
}

/// The same as `names` gives, to be renamed.
fn named(primitive: &mut Map<String, Value>) -> Vec<&mut Value> {
    let (mut own, mut morphs) = (Vec::new(), Vec::new());
    for (key, value) in primitive.iter_mut() {
        match key.as_str() {
            "attributes" => own.extend(value.as_object_mut().into_iter().flat_map(Map::values_mut)),
            "targets" => {
                let targets = value.as_array_mut().into_iter().flatten();
                let targets = targets.filter_map(Value::as_object_mut);
                morphs.extend(targets.flat_map(Map::values_mut));
            }
            _ => {}
        }
    }
    own.append(&mut morphs);
    own
}

/// All places in a list of things where one of these names a further thing.
fn places<'a>(things: &'a mut Value, keys: &'a [&str]) -> impl Iterator<Item = &'a mut Value> {
    let things = things.as_array_mut().into_iter().flatten();
    things.filter_map(Value::as_object_mut).flat_map(|thing| {
        let fields = thing.iter_mut();
        fields.filter_map(|(key, value)| keys.contains(&key.as_str()).then_some(value))
    })
}

/// What does not move of one of its scenes, for far away.
pub fn still(source: &Source, scene: usize) -> Result<Option<Still>, String> {
    let gltf = gltf::Gltf::from_slice(source.bytes).map_err(|error| error.to_string())?;
    let kitchen = Kitchen::new(source)?;
    let scene = gltf.scenes().nth(scene).ok_or("it has no such scene")?;
    let load = |index| kitchen.image(index);
    Ok(far::still(&scene, &kitchen.buffers, load))
}

pub fn cook(source: &Source, format: Format) -> Result<Made, String> {
    // Says what is wrong with a broken file, and sees to it that all that is named is there.
    gltf::Gltf::from_slice(source.bytes).map_err(|error| error.to_string())?;
    let mut json = source.json.clone();
    let mut kitchen = Kitchen::new(source)?;

    texture::split(&mut json);
    if json.get("materials").is_none() {
        json["materials"] = json!([]);
    }
    let materials = json["materials"].clone();
    // One image may be a colour in one texture and numbers in another.
    let mut wanted: Vec<(usize, Role)> = Vec::new();
    for (index, texture) in json["textures"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let want = (number(&texture["source"]), texture::role(&materials, index));
        let at = wanted.iter().position(|other| *other == want);
        texture["source"] = at.unwrap_or(wanted.len()).into();
        if at.is_none() {
            wanted.push(want);
        }
    }
    let mut images = Vec::new();
    // One after the other, as each takes much memory for a moment, and uses all threads.
    for (index, role) in wanted {
        let image = &source.json["images"][index];
        let bytes = match image["uri"].as_str() {
            Some(uri) => source.uri(uri)?,
            None => kitchen.view_bytes(number(&image["bufferView"]))?.into(),
        };
        let failed = |error| match &image["name"] {
            Value::Null => format!("the image {index}: {error}"),
            name => format!("the image {name}: {error}"),
        };
        let image = image::load_from_memory(&bytes).map_err(|error| failed(error.to_string()))?;
        drop(bytes);
        let cooked = texture::cook(image.into_rgba8(), role, Some(format)).map_err(failed)?;
        let view = kitchen.add_view(&cooked, json!({}));
        images.push(json!({"mimeType": "image/ktx2", "bufferView": view}));
    }
    let textures = images.len();
    json["images"] = images.into();

    // Primitives that are made of the same are cooked once.
    let same = |primitive: &Value| format!("{primitive}");
    let mut parts = BTreeMap::new();
    for mesh in list(&source.json["meshes"]) {
        parts.extend(
            list(&mesh["primitives"])
                .iter()
                .map(|primitive| (same(primitive), primitive)),
        );
    }
    let parts: BTreeMap<String, Option<Part>> = (parts.into_par_iter())
        .map(|(name, primitive)| Ok((name, kitchen.part(primitive)?)))
        .collect::<Result<_, String>>()?;
    let meshes = parts.values().flatten().count();
    let bones = kitchen.bones(&parts);
    let first = list(&source.json["meshes"]).len();
    let mut served: BTreeMap<(Option<&[usize]>, String), Value> = BTreeMap::new();
    let mut skinned = Vec::new();
    for (mesh, primitives) in places(&mut json["meshes"], &["primitives"]).enumerate() {
        let bones = bones.get(&mesh).map(Vec::as_slice);
        for primitive in primitives.as_array_mut().into_iter().flatten() {
            let name = same(primitive);
            if let Some(done) = served.get(&(bones, name.clone())) {
                *primitive = done.clone();
                continue;
            }
            let before = kitchen.meshes.len();
            match &parts[&name] {
                Some(part) => kitchen.serve(part, primitive, bones, first),
                None => {
                    let Some(primitive) = primitive.as_object_mut() else {
                        continue;
                    };
                    for accessor in named(primitive) {
                        kitchen.keep(accessor)?;
                    }
                    if let Some(indices) = primitive.get_mut("indices") {
                        kitchen.keep(indices)?;
                    }
                }
            }
            skinned.extend((before..kitchen.meshes.len()).map(|level| (mesh, first + level)));
            served.insert((bones, name), primitive.clone());
        }
    }
    let figures = kitchen.figures()?;
    kitchen.dress(&mut json, &bones, &skinned, figures)?;
    for samplers in places(&mut json["animations"], &["samplers"]) {
        for accessor in places(samplers, &["input", "output"]) {
            kitchen.keep(accessor)?;
        }
    }

    let Kitchen {
        accessors,
        views,
        mut blob,
        meshes: more,
        ..
    } = kitchen;
    if let Some(meshes) = json["meshes"].as_array_mut() {
        meshes.extend(more);
    }
    blob.resize(blob.len().next_multiple_of(4), 0);
    json["accessors"] = accessors.into();
    json["bufferViews"] = views.into();
    json["buffers"] = json!([{"byteLength": blob.len()}]);
    // What was asked for above and is not there has become a null, and glTF has no empty lists.
    if let Some(json) = json.as_object_mut() {
        json.retain(|_, part| {
            !part.is_null() && part.as_array().is_none_or(|part| !part.is_empty())
        });
    }
    let glb = Glb {
        header: Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: json.to_string().into_bytes().into(),
        bin: Some(blob.into()),
    };
    Ok(Made {
        bytes: glb.to_vec().map_err(|error| error.to_string())?,
        textures,
        meshes,
    })
}
