//! Turns a component's JSON schema into the fields the inspector draws, and a changed field into the smallest edit.

use serde_json::{Map, Value, json};

/// What a value is edited with.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Text,
    Number(Limits),
    /// One of these words.
    Choice(Vec<String>),
    /// Numbers side by side, by the name each has on screen. In JSON a list, or an object with these keys.
    Vector(Vec<String>),
    /// A quaternion as x, y, z, w, shown as degrees around X, Y and Z.
    Rotation,
    /// Red, green, blue and alpha, `bare` or inside a variant that names the colour space.
    Color {
        bare: bool,
    },
    Struct(Vec<(String, Kind)>),
    /// One of several shapes: a word, or an object whose one key is the variant's name.
    Variants(Vec<(String, Option<Kind>)>),
    /// Any number of these.
    List(Box<Kind>),
    /// Any number of these, each with a name.
    Map(Box<Kind>),
    /// Null, or the kind inside.
    Optional(Box<Kind>),
    /// No field for it: shown as JSON, not edited.
    Raw,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub whole: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Deeper than any component worth editing by hand; ends types that hold themselves.
const DEEPEST: usize = 8;
/// Fields that stand before all others.
const FIRST: [&str; 3] = ["translation", "rotation", "scale"];
const AXES: [&str; 4] = ["x", "y", "z", "w"];
const CHANNELS: [&str; 4] = ["red", "green", "blue", "alpha"];

/// The kind of the values `schema` describes.
pub fn kind(schema: &Value) -> Kind {
    kind_in(schema, schema, 0)
}

fn kind_in(schema: &Value, root: &Value, depth: usize) -> Kind {
    if depth > DEEPEST {
        return Kind::Raw;
    }
    let within = |inner: &Value| kind_in(inner, root, depth + 1);
    if let Some(target) = schema["$ref"].as_str() {
        let found = target.strip_prefix('#').and_then(|path| root.pointer(path));
        return found.map_or(Kind::Raw, within);
    }
    // Generators wrap a reference in a list of one to put a description beside it.
    if let Some([only]) = schema["allOf"].as_array().map(Vec::as_slice) {
        return within(only);
    }
    if let Some(shapes) = (schema["oneOf"].as_array()).or(schema["anyOf"].as_array()) {
        return variants(shapes, within);
    }
    if let Some(words) = words(schema) {
        return Kind::Choice(words);
    }
    match &schema["type"] {
        Value::String(name) => plain(name, schema, within),
        Value::Array(names) => {
            let real: Vec<_> = names.iter().filter(|name| *name != "null").collect();
            match (real.as_slice(), names.len() > real.len()) {
                ([Value::String(name)], true) => {
                    Kind::Optional(Box::new(plain(name, schema, within)))
                }
                ([Value::String(name)], false) => plain(name, schema, within),
                _ => Kind::Raw,
            }
        }
        _ => Kind::Raw,
    }
}

/// The words of an `enum` or `const` of strings.
fn words(schema: &Value) -> Option<Vec<String>> {
    let text = |value: &Value| value.as_str().map(str::to_string);
    match &schema["enum"] {
        Value::Array(values) => values.iter().map(text).collect(),
        _ => text(&schema["const"]).map(|word| vec![word]),
    }
}

fn variants(shapes: &[Value], within: impl Fn(&Value) -> Kind) -> Kind {
    let real: Vec<_> = shapes
        .iter()
        .filter(|shape| shape["type"] != "null")
        .collect();
    if let [only] = real.as_slice()
        && real.len() < shapes.len()
    {
        return Kind::Optional(Box::new(within(only)));
    }
    let mut found = Vec::new();
    for shape in real {
        if let Some(words) = words(shape) {
            found.extend(words.into_iter().map(|word| (word, None)));
        } else if let Some(fields) = shape["properties"].as_object()
            && let (1, Some((name, inner))) = (fields.len(), fields.iter().next())
        {
            found.push((name.clone(), Some(within(inner))));
        } else {
            return Kind::Raw;
        }
    }
    let color = |(name, inner): &(String, Option<Kind>)| {
        ["Srgba", "LinearRgba"].contains(&name.as_str())
            && matches!(inner, Some(Kind::Color { .. }))
    };
    if found.iter().any(color) {
        return Kind::Color { bare: false };
    }
    match found.iter().all(|(_, inner)| inner.is_none()) {
        true => Kind::Choice(found.into_iter().map(|(name, _)| name).collect()),
        false => Kind::Variants(found),
    }
}

fn plain(name: &str, schema: &Value, within: impl Fn(&Value) -> Kind) -> Kind {
    match name {
        "boolean" => Kind::Bool,
        "string" => Kind::Text,
        "number" | "integer" => Kind::Number(Limits {
            whole: name == "integer",
            min: schema["minimum"].as_f64(),
            max: schema["maximum"].as_f64(),
        }),
        "array" => list(schema, within),
        "object" => match schema["properties"].as_object() {
            Some(fields) => object(fields, within),
            None => match within(&schema["additionalProperties"]) {
                Kind::Raw => Kind::Raw,
                item => Kind::Map(Box::new(item)),
            },
        },
        _ => Kind::Raw,
    }
}

fn list(schema: &Value, within: impl Fn(&Value) -> Kind) -> Kind {
    let items = match (&schema["prefixItems"], schema["minItems"].as_u64()) {
        (Value::Array(items), _) => items.iter().collect(),
        (_, Some(count)) if schema["maxItems"].as_u64() == Some(count) => {
            vec![&schema["items"]; count.min(AXES.len() as u64 + 1) as usize]
        }
        _ => {
            return match within(&schema["items"]) {
                Kind::Raw => Kind::Raw,
                item => Kind::List(Box::new(item)),
            };
        }
    };
    let numbers = (items.iter()).all(|item| matches!(within(item), Kind::Number(_)));
    let about = [&schema["title"], &schema["typePath"], &schema["x-type"]];
    let rotation = (about.iter()).any(|name| name.as_str().is_some_and(|n| n.ends_with("Quat")));
    match (numbers, items.len()) {
        (true, 4) if rotation => Kind::Rotation,
        (true, count @ 2..=4) => {
            Kind::Vector(AXES[..count].iter().map(|a| a.to_string()).collect())
        }
        _ => Kind::Raw,
    }
}

fn object(fields: &Map<String, Value>, within: impl Fn(&Value) -> Kind) -> Kind {
    let named_kind = |(name, inner): (&String, &Value)| {
        let kind = match within(inner) {
            // Without a title, a quaternion looks like any four numbers.
            Kind::Vector(axes)
                if axes.len() == 4 && name == "rotation" && inner["title"].is_null() =>
            {
                Kind::Rotation
            }
            kind => kind,
        };
        (name.clone(), kind)
    };
    let mut kinds: Vec<_> = fields.iter().map(named_kind).collect();
    // JSON objects come sorted by name; these have an order of their own.
    kinds.sort_by_key(|(name, _)| {
        let first = FIRST.iter().position(|first| first == name);
        first.unwrap_or(FIRST.len())
    });
    let numbers = kinds
        .iter()
        .all(|(_, kind)| matches!(kind, Kind::Number(_)));
    let named = |names: &[&str]| {
        numbers && kinds.len() == names.len() && names.iter().all(|name| fields.contains_key(*name))
    };
    if named(&CHANNELS) {
        return Kind::Color { bare: true };
    }
    match (2..=4).find(|count| named(&AXES[..*count])) {
        Some(count) => Kind::Vector(AXES[..count].iter().map(|a| a.to_string()).collect()),
        None => Kind::Struct(kinds),
    }
}

/// Where a value sits in an entity's components.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub component: String,
    /// Field names from the component down. The engine's paths can say these.
    fields: Vec<String>,
    /// Steps on from there through variants and lists, which the engine's paths can't say.
    inner: Vec<String>,
}

/// An edit as commands take it. With an empty path the value is the whole component.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub path: String,
    pub value: Value,
}

impl Place {
    pub fn component(name: &str) -> Self {
        Self {
            component: name.into(),
            fields: Vec::new(),
            inner: Vec::new(),
        }
    }

    pub fn field(&self, name: &str) -> Self {
        let mut place = self.clone();
        match place.inner.is_empty() {
            true => place.fields.push(name.into()),
            false => place.inner.push(name.into()),
        }
        place
    }

    pub fn inside(&self, step: &str) -> Self {
        let mut place = self.clone();
        place.inner.push(step.into());
        place
    }

    /// Whether the last steps are these, such as "pictures.color", with "*" for any. Empty: the whole component.
    pub fn ends(&self, steps: &str) -> bool {
        let mut own = self.fields.iter().chain(&self.inner).rev();
        match steps {
            "" => own.next().is_none(),
            _ => (steps.rsplit('.'))
                .all(|step| own.next().is_some_and(|own| step == "*" || step == own)),
        }
    }
    /// Unique in the entity, for element ids.
    pub fn name(&self) -> String {
        let steps = self.fields.iter().chain(&self.inner);
        (steps.fold(self.component.clone(), |name, step| {
            format!("{name}/{step}")
        }))
        .to_string()
    }

    /// What is here now.
    pub fn read<'a>(&self, component: &'a Value) -> Option<&'a Value> {
        component
            .pointer(&pointer(&self.fields))?
            .pointer(&pointer(&self.inner))
    }

    /// The edit that puts `new` here, given the component's value now.
    pub fn edit(&self, component: &Value, new: Value) -> Option<Edit> {
        let mut value = component.pointer(&pointer(&self.fields))?.clone();
        match self.inner.split_last() {
            // It may be a name that is not there yet.
            Some((last, within)) if value.pointer(&pointer(within))?.is_object() => {
                value.pointer_mut(&pointer(within))?[last] = new;
            }
            _ => *value.pointer_mut(&pointer(&self.inner))? = new,
        }
        Some(Edit {
            path: self.fields.join("."),
            value,
        })
    }
}

/// Steps as a JSON pointer (RFC 6901).
fn pointer(steps: &[String]) -> String {
    let escaped = steps
        .iter()
        .map(|s| s.replace('~', "~0").replace('/', "~1"));
    escaped.fold(String::new(), |path, step| path + "/" + &step)
}

/// The plainest value of a kind: what a variant or an optional value starts from. Numbers are one: a shape of no size is
/// refused.
pub fn blank(kind: &Kind) -> Value {
    match kind {
        Kind::Bool => json!(false),
        Kind::Text => json!(""),
        Kind::Number(limits) => number(limited(1., *limits), *limits),
        Kind::Choice(words) => json!(words.first()),
        Kind::Vector(axes) => json!(vec![1.; axes.len()]),
        Kind::Rotation => json!([0., 0., 0., 1.]),
        Kind::Color { bare } => {
            let white = json!({"red": 1., "green": 1., "blue": 1., "alpha": 1.});
            match bare {
                true => white,
                false => json!({ "Srgba": white }),
            }
        }
        Kind::Struct(fields) => (fields.iter())
            .map(|(name, inner)| (name.clone(), blank(inner)))
            .collect(),
        Kind::Variants(shapes) => match shapes.first() {
            Some((name, Some(inner))) => json!({ name: blank(inner) }),
            first => json!(first.map(|(name, _)| name)),
        },
        Kind::List(_) => json!([]),
        Kind::Map(_) => json!({}),
        Kind::Optional(_) | Kind::Raw => Value::Null,
    }
}

/// Puts an edit into a component's value, as the engine will.
pub fn apply(component: &mut Value, edit: &Edit) {
    let mut steps = edit.path.split('.').filter(|step| !step.is_empty());
    let target = steps.try_fold(component, |value, step| value.get_mut(step));
    if let Some(target) = target {
        *target = edit.value.clone();
    }
}

/// The key of a vector's part: its name in an object, its index in a list.
pub fn part_key(vector: &Value, index: usize, name: &str) -> String {
    match vector {
        Value::Array(_) => index.to_string(),
        _ => name.into(),
    }
}

/// How far a pointer dragged over a number takes it. Large numbers move faster, so a lamp's lumens and a scale both
/// take a hand's width.
pub fn scrub(from: f64, pixels: f64, limits: Limits) -> f64 {
    let step = 0.01 * from.abs().max(if limits.whole { 10. } else { 1. });
    limited(from + pixels * step, limits)
}

/// Within the limits, and without digits a 32-bit float can't hold anyway.
pub fn limited(number: f64, limits: Limits) -> f64 {
    let places = if limits.whole { 1. } else { 1000. };
    let round = (number * places).round() / places;
    let low = limits.min.map_or(round, |min| round.max(min));
    limits.max.map_or(low, |max| low.min(max))
}

pub fn number(value: f64, limits: Limits) -> Value {
    match limits.whole {
        true => json!(value as i64),
        false => json!(value),
    }
}

/// A number for reading: at most three decimals, fewer beside many digits so that it fits its box, none that say nothing.
pub fn readable(value: f64) -> String {
    let decimals = match value.abs() {
        ..10. => 3,
        ..100. => 2,
        _ => 1,
    };
    let text = format!("{value:.decimals$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// Degrees around X, Y and Z of a quaternion (x, y, z, w), turned in the order Y, X, Z as Godot shows them.
pub fn degrees([x, y, z, w]: [f64; 4]) -> [f64; 3] {
    let sine = (2. * (w * x - y * z)).clamp(-1., 1.);
    let radians = match sine.abs() > 0.999_999 {
        // Looking straight up or down, Y and Z turn around one axis: give it all to Y.
        true => [
            sine.asin(),
            (2. * (w * y - x * z)).atan2(1. - 2. * (y * y + z * z)),
            0.,
        ],
        false => [
            sine.asin(),
            (2. * (w * y + x * z)).atan2(1. - 2. * (x * x + y * y)),
            (2. * (w * z + x * y)).atan2(1. - 2. * (x * x + z * z)),
        ],
    };
    radians.map(f64::to_degrees)
}

/// The quaternion `degrees` came from.
pub fn quaternion(degrees: [f64; 3]) -> [f64; 4] {
    let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|angle| (angle.to_radians() / 2.).sin_cos());
    [
        cy * sx * cz + sy * cx * sz,
        sy * cx * cz - cy * sx * sz,
        cy * cx * sz - sy * sx * cz,
        cy * cx * cz + sy * sx * sz,
    ]
}

/// The four numbers of a list, or of an object with these keys.
fn four(value: &Value, keys: [&str; 4]) -> Option<[f64; 4]> {
    let mut numbers = [0.; 4];
    for (index, (number, key)) in numbers.iter_mut().zip(keys).enumerate() {
        *number = value
            .get(part_key(value, index, key))
            .or(value.get(index))?
            .as_f64()?;
    }
    Some(numbers)
}

pub fn read_rotation(value: &Value) -> Option<[f64; 4]> {
    four(value, AXES)
}

/// A colour space's curve from linear light, as sRGB defines it.
fn encode(linear: f64) -> f64 {
    match linear <= 0.003_130_8 {
        true => linear * 12.92,
        false => 1.055 * linear.powf(1. / 2.4) - 0.055,
    }
}

fn decode(encoded: f64) -> f64 {
    match encoded <= 0.040_45 {
        true => encoded / 12.92,
        false => ((encoded + 0.055) / 1.055).powf(2.4),
    }
}

/// How a colour's channels are written: what is around them, and whether they count linear light.
fn space(value: &Value) -> Option<(Option<&str>, &Value, bool)> {
    match value.as_object()?.iter().next()? {
        (name, inner) if name == "Srgba" => Some((Some(name), inner, false)),
        (name, inner) if name == "LinearRgba" => Some((Some(name), inner, true)),
        // Bevy's bare colours are `LinearRgba`.
        (name, _) if CHANNELS.contains(&name.as_str()) => Some((None, value, true)),
        _ => None,
    }
}

/// A colour as sRGB red, green, blue and alpha; `None` in a space there is no picker for.
pub fn read_color(value: &Value) -> Option<[f64; 4]> {
    let (_, channels, linear) = space(value)?;
    let [r, g, b, alpha] = four(channels, CHANNELS)?;
    let [r, g, b] = [r, g, b].map(|c| if linear { encode(c) } else { c });
    Some([r, g, b, alpha])
}

/// `color` written the way `like` is.
pub fn write_color([r, g, b, alpha]: [f64; 4], like: &Value) -> Option<Value> {
    let (name, _, linear) = space(like)?;
    let [red, green, blue] = [r, g, b].map(|c| if linear { decode(c) } else { c });
    let channels = json!({"red": red, "green": green, "blue": blue, "alpha": alpha});
    Some(match name {
        Some(name) => json!({ name: channels }),
        None => channels,
    })
}

/// A component's value that names a file: `default` with its first text in place.
pub fn naming(default: &Value, file: &str) -> Option<Value> {
    match default {
        Value::String(_) => Some(file.into()),
        Value::Object(fields) => {
            let (name, _) = fields.iter().find(|(_, value)| value.is_string())?;
            let mut named = default.clone();
            named[name] = file.into();
            Some(named)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_component_names_a_file() {
        let rows = [
            (json!(""), Some(json!("a.ts"))),
            (
                json!({"every": 1, "file": ""}),
                Some(json!({"every": 1, "file": "a.ts"})),
            ),
            (json!({"every": 1}), None),
            (json!(3), None),
        ];
        for (default, expected) in rows {
            assert_eq!(naming(&default, "a.ts"), expected, "{default}");
        }
    }

    use super::*;

    fn number_kind() -> Kind {
        Kind::Number(Limits::default())
    }

    fn vector(names: &[&str]) -> Kind {
        Kind::Vector(names.iter().map(|n| n.to_string()).collect())
    }

    #[test]
    fn schemas_become_fields() {
        let channels = json!({"type": "object", "properties": {
            "red": {"type": "number"}, "green": {"type": "number"},
            "blue": {"type": "number"}, "alpha": {"type": "number"}}});
        let rows = [
            ("a switch", json!({"type": "boolean"}), Kind::Bool),
            ("text", json!({"type": "string"}), Kind::Text),
            ("a number", json!({"type": "number"}), number_kind()),
            (
                "a whole number with limits",
                json!({"type": "integer", "minimum": 0, "maximum": 255}),
                Kind::Number(Limits {
                    whole: true,
                    min: Some(0.),
                    max: Some(255.),
                }),
            ),
            (
                "a list of three numbers",
                json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3}),
                vector(&["x", "y", "z"]),
            ),
            (
                "a tuple of two numbers",
                json!({"type": "array", "prefixItems": [{"type": "number"}, {"type": "number"}]}),
                vector(&["x", "y"]),
            ),
            (
                "an object of axes",
                json!({"type": "object", "properties": {
                    "x": {"type": "number"}, "y": {"type": "number"}, "z": {"type": "number"}}}),
                vector(&["x", "y", "z"]),
            ),
            (
                "a quaternion by its title",
                json!({"title": "Quat", "type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4}),
                Kind::Rotation,
            ),
            (
                "a transform, in the usual order",
                json!({"type": "object", "properties": {
                    "rotation": {"type": "array", "prefixItems": vec![json!({"type": "number"}); 4]},
                    "translation": {"type": "array", "prefixItems": vec![json!({"type": "number"}); 3]}}}),
                Kind::Struct(vec![
                    ("translation".into(), vector(&["x", "y", "z"])),
                    ("rotation".into(), Kind::Rotation),
                ]),
            ),
            (
                "a title counts more than a name",
                json!({"type": "object", "properties": {
                    "rotation": {"title": "Vec4", "type": "array", "prefixItems": vec![json!({"type": "number"}); 4]},
                    "turn": {"title": "Quat", "type": "array", "prefixItems": vec![json!({"type": "number"}); 4]}}}),
                Kind::Struct(vec![
                    ("rotation".into(), vector(&["x", "y", "z", "w"])),
                    ("turn".into(), Kind::Rotation),
                ]),
            ),
            (
                "bare colour channels",
                channels.clone(),
                Kind::Color { bare: true },
            ),
            (
                "a colour inside its space",
                json!({"oneOf": [{"type": "object", "properties": {"Srgba": channels}}]}),
                Kind::Color { bare: false },
            ),
            (
                "words",
                json!({"type": "string", "enum": ["Static", "Dynamic"]}),
                Kind::Choice(vec!["Static".into(), "Dynamic".into()]),
            ),
            (
                "words one by one",
                json!({"oneOf": [{"const": "A"}, {"const": "B"}]}),
                Kind::Choice(vec!["A".into(), "B".into()]),
            ),
            (
                "words and shapes",
                json!({"oneOf": [{"const": "None"},
                    {"type": "object", "properties": {"Fixed": {"type": "number"}}}]}),
                Kind::Variants(vec![
                    ("None".into(), None),
                    ("Fixed".into(), Some(number_kind())),
                ]),
            ),
            (
                "null or a number",
                json!({"type": ["number", "null"]}),
                Kind::Optional(Box::new(number_kind())),
            ),
            (
                "null or a shape",
                json!({"anyOf": [{"type": "string"}, {"type": "null"}]}),
                Kind::Optional(Box::new(Kind::Text)),
            ),
            (
                "a nested struct through a reference",
                json!({"$defs": {"Inner": {"type": "object", "properties": {"on": {"type": "boolean"}}}},
                    "type": "object", "properties": {"inner": {"$ref": "#/$defs/Inner"}}}),
                Kind::Struct(vec![(
                    "inner".into(),
                    Kind::Struct(vec![("on".into(), Kind::Bool)]),
                )]),
            ),
            (
                "a marker with no fields",
                json!({"type": "object", "properties": {}}),
                Kind::Struct(Vec::new()),
            ),
            (
                "a list of any length",
                json!({"type": "array", "items": {"type": "number"}}),
                Kind::List(Box::new(number_kind())),
            ),
            (
                "a list of who knows what",
                json!({"type": "array"}),
                Kind::Raw,
            ),
            (
                "an object of who knows what",
                json!({"type": "object"}),
                Kind::Raw,
            ),
            (
                "a map",
                json!({"type": "object", "additionalProperties": {"type": "string"}}),
                Kind::Map(Box::new(Kind::Text)),
            ),
            (
                "a reference to nothing",
                json!({"$ref": "#/$defs/Gone"}),
                Kind::Raw,
            ),
            ("no type", json!({}), Kind::Raw),
        ];
        for (name, schema, expected) in rows {
            assert_eq!(kind(&schema), expected, "{name}");
        }
    }

    #[test]
    fn a_type_that_holds_itself_ends() {
        let mut found = kind(&json!({"type": "object", "properties": {"next": {"$ref": "#"}}}));
        while let Kind::Struct(mut fields) = found {
            found = fields.remove(0).1;
        }
        assert_eq!(found, Kind::Raw);
    }

    #[test]
    fn a_changed_value_becomes_the_smallest_edit() {
        let transform = json!({"translation": [1, 2, 3], "scale": {"x": 1, "y": 1}});
        let shape = json!({"Box": {"half": [1, 2]}});
        let whole = Place::component("C");
        let heard = json!([{"target": 1}, {"target": 2}]);
        let rows = [
            (
                "in a list of structs",
                whole.inside("1").field("target"),
                &heard,
                "",
                json!([{"target": 1}, {"target": 9}]),
            ),
            ("the whole", whole.clone(), &transform, "", json!(9)),
            (
                "a list's item",
                whole.field("translation").inside("1"),
                &transform,
                "translation",
                json!([1, 9, 3]),
            ),
            (
                "a nested field",
                whole.field("scale").field("y"),
                &transform,
                "scale.y",
                json!(9),
            ),
            (
                "in a variant",
                whole.inside("Box").field("half").inside("0"),
                &shape,
                "",
                json!({"Box": {"half": [9, 2]}}),
            ),
            (
                "a name that is new in a map",
                whole.inside("Ball"),
                &shape,
                "",
                json!({"Box": {"half": [1, 2]}, "Ball": 9}),
            ),
        ];
        for (name, place, component, path, value) in rows {
            let edit = place.edit(component, json!(9)).expect(name);
            assert_eq!(
                edit,
                Edit {
                    path: path.into(),
                    value
                },
                "{name}"
            );
            let mut applied = component.clone();
            apply(&mut applied, &edit);
            assert_eq!(
                place.edit(&applied, json!(9)),
                Some(edit),
                "{name}, applied"
            );
        }
        assert_eq!(whole.field("gone").edit(&transform, json!(9)), None);
    }

    #[test]
    fn dragging_a_number() {
        let whole = Limits {
            whole: true,
            min: Some(0.),
            max: Some(5.),
        };
        let rows = [
            ("still", 1.5, 0., Limits::default(), 1.5),
            ("small", 0., 50., Limits::default(), 0.5),
            ("large moves faster", 1000., -10., Limits::default(), 900.),
            ("whole", 1., 20., whole, 3.),
            ("stops at the most", 1., 500., whole, 5.),
            ("stops at the least", 1., -500., whole, 0.),
        ];
        for (name, from, pixels, limits, expected) in rows {
            assert_eq!(scrub(from, pixels, limits), expected, "{name}");
        }
    }

    #[test]
    fn numbers_read_well() {
        let rows = [
            (0., "0"),
            (-0.0001, "0"),
            (1., "1"),
            (0.300_000_011, "0.3"),
            (-0.1594, "-0.159"),
            (-12.3456, "-12.35"),
            (1234.56, "1234.6"),
            (100., "100"),
        ];
        for (number, expected) in rows {
            assert_eq!(readable(number), expected);
        }
    }

    #[test]
    fn degrees_and_back() {
        for angles in [
            [0., 0., 0.],
            [30., 0., 0.],
            [0., 90., 0.],
            [0., 0., -45.],
            [20., -130., 75.],
            [90., 35., 0.],
        ] {
            let back = degrees(quaternion(angles));
            for (a, b) in angles.iter().zip(back) {
                assert!((a - b).abs() < 0.01, "{angles:?} came back as {back:?}");
            }
        }
        // A quarter turn around Y, as the maths books have it.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        for (part, expected) in quaternion([0., 90., 0.]).iter().zip([0., half, 0., half]) {
            assert!((part - expected).abs() < 1e-9);
        }
    }

    #[test]
    fn colours_keep_their_space() {
        let channels = |half: f64| json!({"red": 1., "green": half, "blue": 0., "alpha": 0.5});
        let rows = [
            (
                "encoded",
                json!({"Srgba": channels(0.5)}),
                Some([1., 0.5, 0., 0.5]),
            ),
            (
                "linear",
                json!({"LinearRgba": channels(0.214_041_14)}),
                Some([1., 0.5, 0., 0.5]),
            ),
            ("bare", channels(0.214_041_14), Some([1., 0.5, 0., 0.5])),
            ("a space with no picker", json!({"Hsla": {"hue": 1.}}), None),
        ];
        for (name, value, expected) in rows {
            let read = read_color(&value);
            assert_eq!(read.is_some(), expected.is_some(), "{name}");
            let (Some(read), Some(expected)) = (read, expected) else {
                continue;
            };
            assert!(
                (read.iter().zip(expected)).all(|(a, b)| (a - b).abs() < 1e-3),
                "{name}: {read:?}"
            );
            let written = write_color(read, &value).expect(name);
            let again = read_color(&written).expect(name);
            assert!(
                (again.iter().zip(expected)).all(|(a, b)| (a - b).abs() < 1e-3),
                "{name}, written"
            );
            assert_eq!(
                written.as_object().map(|o| o.keys().next().cloned()),
                value.as_object().map(|o| o.keys().next().cloned()),
                "{name}"
            );
        }
    }
}
