//! Writes a glTF file anew: with the same nodes, materials and animations, and with cooked textures and meshes.

use std::borrow::Cow;
use std::collections::BTreeMap;

use gltf::Glb;
use gltf::binary::Header;
use rayon::prelude::*;
use serde_json::{Map, Value, json};

use crate::mesh::{self, Stream};
use crate::source::Source;
use crate::texture::{self, Format, Role};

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
}

/// A mesh with one material, with what glTF says of each of its streams.
struct Part {
    abouts: Vec<Value>,
    streams: Vec<Stream>,
    indices: Vec<u32>,
}

/// The streams that a primitive names, in one order for reading and writing: those of the mesh, then of each morph target.
fn names(primitive: &Value) -> impl Iterator<Item = (&String, &Value)> {
    let targets = list(&primitive["targets"]);
    let all = [&primitive["attributes"]].into_iter().chain(targets);
    all.filter_map(Value::as_object).flatten()
}

impl Kitchen<'_> {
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

    /// What an accessor holds, with what is said of it. `None` if it is one of the rare kinds that are not plainly there.
    fn stream(&self, accessor: usize) -> Result<Option<(Value, Stream)>, String> {
        let about = &self.source.json["accessors"][accessor];
        let Some(view) = about
            .get("bufferView")
            .filter(|_| about.get("sparse").is_none())
        else {
            return Ok(None);
        };
        let view = number(view);
        let bytes = self.view_bytes(view)?;
        let each = NUMBERS
            .iter()
            .find(|(name, _)| about["componentType"] == *name);
        let count = SHAPES.iter().find(|(name, _)| about["type"] == *name);
        let (Some((_, each)), Some((_, count))) = (each, count) else {
            return Ok(None);
        };
        let size = each * count;
        let stride = self.source.json["bufferViews"][view]
            .get("byteStride")
            .map_or(size, number);
        let padded = size.next_multiple_of(4);
        let (first, count) = (number(&about["byteOffset"]), number(&about["count"]));
        // Before anything is made for a number of corners that may be nonsense.
        let end = (stride.checked_mul(count.saturating_sub(1)))
            .and_then(|last| last.checked_add(first)?.checked_add(size));
        if count > 0 && end.is_none_or(|end| end > bytes.len()) {
            return Err(TOO_SHORT.into());
        }
        let mut data = Vec::with_capacity(count * padded);
        for corner in 0..count {
            data.extend(&bytes[first + corner * stride..][..size]);
            data.resize(data.len().next_multiple_of(4), 0);
        }
        Ok(Some((about.clone(), Stream { size: padded, data })))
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
        let indices = mesh::order(&mut streams, indices, count, places, painted);
        Ok(Some(Part {
            abouts,
            streams,
            indices,
        }))
    }

    /// Writes a part, and names what it is made of in its primitive.
    fn serve(&mut self, part: &Part, primitive: &mut Value) {
        let mut accessors = Vec::new();
        for (about, Stream { size, data }) in part.abouts.iter().zip(&part.streams) {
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
        let corners = part.indices.iter();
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
        let indices = json!({"bufferView": view, "componentType": kind, "type": "SCALAR", "count": part.indices.len()});
        primitive.insert("indices".into(), self.add_accessor(indices).into());
    }
}

const TANGENT: &str = "TANGENT";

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

pub fn cook(source: &Source, format: Format) -> Result<Made, String> {
    // Says what is wrong with a broken file, and sees to it that all that is named is there.
    gltf::Gltf::from_slice(source.bytes).map_err(|error| error.to_string())?;
    let mut json = source.json.clone();
    let buffers = list(&source.json["buffers"]).iter();
    let buffers = buffers.map(|buffer| match buffer["uri"].as_str() {
        Some(uri) => source.uri(uri),
        None => Ok(Cow::Borrowed(&*source.blob)),
    });
    let mut kitchen = Kitchen {
        source,
        buffers: buffers.collect::<Result<_, _>>()?,
        accessors: Vec::new(),
        views: Vec::new(),
        blob: Vec::new(),
        kept_accessors: BTreeMap::new(),
        kept_views: BTreeMap::new(),
    };

    texture::split(&mut json);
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
    let mut served: BTreeMap<String, Value> = BTreeMap::new();
    for primitives in places(&mut json["meshes"], &["primitives"]) {
        for primitive in primitives.as_array_mut().into_iter().flatten() {
            let name = same(primitive);
            if let Some(done) = served.get(&name) {
                *primitive = done.clone();
                continue;
            }
            match &parts[&name] {
                Some(part) => kitchen.serve(part, primitive),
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
            served.insert(name, primitive.clone());
        }
    }
    for accessor in places(&mut json["skins"], &["inverseBindMatrices"]) {
        kitchen.keep(accessor)?;
    }
    for samplers in places(&mut json["animations"], &["samplers"]) {
        for accessor in places(samplers, &["input", "output"]) {
            kitchen.keep(accessor)?;
        }
    }

    let Kitchen {
        accessors,
        views,
        mut blob,
        ..
    } = kitchen;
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
