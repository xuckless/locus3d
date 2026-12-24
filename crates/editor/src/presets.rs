//! What the add menu makes.

use locus_protocol::{Components, Id};
use serde_json::json;

use crate::known::Known;

/// An entity: its name, and its components as JSON, where fields left out get the engine's defaults.
pub struct Piece(pub &'static str, &'static [(&'static str, &'static str)]);

pub struct Preset {
    pub icon: &'static str,
    /// The first gives the preset its name.
    pub pieces: &'static [Piece],
    /// A script that it needs and the text it begins with, for a project without it.
    pub script: Option<(&'static str, &'static str)>,
}

/// In a component of a later piece, this stands for the id of the first.
const FIRST: &str = "\"$first\"";

/// Has its place right below a terrain.
pub const SCATTER: &str = "Scatter";

const BOX: &str = r#"{"at": "Middle", "width": {"Pixels": 480}, "height": {"Pixels": 320}, "padding": [32, 32], "gap": 16,
    "corners": 16, "color": {"Srgba": {"red": 0.05, "green": 0.06, "blue": 0.08, "alpha": 0.9}}}"#;
const KEY: &str = r#"{"at": "Middle", "padding": [24, 14], "corners": 10, "align": "Middle",
    "color": {"Srgba": {"red": 0.16, "green": 0.18, "blue": 0.22, "alpha": 1}}}"#;
const WORD: &str = r#"{"text": "Button", "lines": "Middle"}"#;

const fn one(icon: &'static str, pieces: &'static [Piece]) -> Preset {
    Preset {
        icon,
        pieces,
        script: None,
    }
}

/// A row with a type the engine lacks is not offered.
pub static PRESETS: [Preset; 23] = [
    one("circle-dashed", &[Piece("Empty", &[])]),
    one(
        "box",
        &[Piece(
            "Cube",
            &[("Shape", r#"{"Cuboid": {"size": [1, 1, 1]}}"#)],
        )],
    ),
    one(
        "circle",
        &[Piece(
            "Sphere",
            &[("Shape", r#"{"Sphere": {"radius": 0.5}}"#)],
        )],
    ),
    one(
        "pill",
        &[Piece(
            "Capsule",
            &[("Shape", r#"{"Capsule": {"radius": 0.4, "length": 1}}"#)],
        )],
    ),
    one(
        "square",
        &[Piece(
            "Plane",
            &[("Shape", r#"{"Plane": {"size": [10, 10]}}"#)],
        )],
    ),
    one("video", &[Piece("Camera", &[("Camera3d", "{}")])]),
    one("sun", &[Piece("Sun", &[("DirectionalLight", "{}")])]),
    one(
        "lightbulb",
        &[Piece("Point Light", &[("PointLight", "{}")])],
    ),
    one("lamp", &[Piece("Spot Light", &[("SpotLight", "{}")])]),
    one(
        "cloud-sun",
        &[Piece("Environment", &[("Environment", "{}")])],
    ),
    one(
        "mountain",
        &[Piece(
            "Terrain",
            &[
                ("Terrain", r#"{"size": [256, 256], "height": 50}"#),
                ("RigidBody", r#""Static""#),
                ("Solid", r#""AsSeen""#),
            ],
        )],
    ),
    // Shows once its Model has a file.
    one("trees", &[Piece("Scatter", &[("Scatter", "{}")])]),
    one(
        "square-dashed",
        &[Piece(
            "Trigger",
            &[("Trigger", r#"{"Of": {"Cuboid": {"size": [1, 1, 1]}}}"#)],
        )],
    ),
    one("waypoints", &[Piece("Navmesh", &[("Navmesh", "{}")])]),
    one(
        "traffic-cone",
        &[Piece("Navigation Area", &[("NavArea", "{}")])],
    ),
    one("route", &[Piece("Navigation Link", &[("NavLink", "{}")])]),
    one(
        "map-pin",
        &[Piece(
            "Walker",
            &[
                ("Navigator", "{}"),
                ("Shape", r#"{"Capsule": {"radius": 0.4, "length": 1}}"#),
                (
                    "Solid",
                    r#"{"Of": {"Capsule": {"radius": 0.4, "length": 1}}}"#,
                ),
                ("Transform", r#"{"translation": [0, 0.91, 0]}"#),
            ],
        )],
    ),
    // The game's interface: seen in the view while it is chosen.
    one("app-window", &[Piece("Panel", &[("Panel", BOX)])]),
    one("type", &[Piece("Label", &[("Label", "{}")])]),
    one(
        "mouse-pointer-click",
        &[Piece(
            "Button",
            &[("Button", "{}"), ("Label", WORD), ("Panel", KEY)],
        )],
    ),
    one(
        "battery-medium",
        &[Piece(
            "Bar",
            &[
                ("Bar", r#"{"value": {"Number": 70}}"#),
                (
                    "Panel",
                    r#"{"offset": [40, 40], "width": {"Pixels": 400}, "height": {"Pixels": 28}, "corners": 14,
                        "color": {"Srgba": {"red": 0.05, "green": 0.06, "blue": 0.08, "alpha": 0.8}}}"#,
                ),
            ],
        )],
    ),
    // Hidden until a script or somebody shows it.
    one(
        "menu",
        &[Piece(
            "Menu",
            &[
                ("Menu", r#"{"stops": true}"#),
                ("Panel", BOX),
                ("Visibility", r#""Hidden""#),
            ],
        )],
    ),
    // It walks by the actions of input.json, and the camera goes along.
    Preset {
        icon: "person-standing",
        pieces: &[
            Piece(
                "Character",
                &[
                    ("Character", "{}"),
                    ("Shape", r#"{"Capsule": {"radius": 0.4, "length": 1}}"#),
                    // Not as seen: the shape gives way to a model.
                    (
                        "Solid",
                        r#"{"Of": {"Capsule": {"radius": 0.4, "length": 1}}}"#,
                    ),
                    ("Script", r#"{"file": "scripts/character.ts"}"#),
                    ("Transform", r#"{"translation": [0, 0.91, 0]}"#),
                ],
            ),
            Piece(
                "Follow Camera",
                &[
                    ("Camera3d", "{}"),
                    ("Follow", r#"{"target": "$first"}"#),
                    // Where Follow has it at the first tick.
                    (
                        "Transform",
                        r#"{"translation": [0, 2.804, 4.83], "rotation": [-0.1305, 0, 0, 0.9914]}"#,
                    ),
                ],
            ),
        ],
        script: Some(("scripts/character.ts", locus_project::PLAYER)),
    },
];

impl Preset {
    fn types(&self) -> impl Iterator<Item = &'static str> {
        let types = self.pieces.iter().flat_map(|Piece(_, types)| *types);
        types.map(|(name, _)| *name)
    }

    pub fn fits(&self, known: &Known) -> bool {
        let has_place = !self.has(SCATTER) || known.terrain().is_some();
        has_place && self.types().all(|name| known.has_type(name))
    }

    pub fn has(&self, component: &str) -> bool {
        self.types().any(|name| name == component)
    }
}

impl Piece {
    /// `first` is the entity that the first piece has become.
    pub fn components(&self, first: Option<Id>) -> Components {
        let Self(name, types) = self;
        let mut components = Components::from([("Name".into(), json!(name))]);
        components.extend(types.iter().map(|(name, value)| {
            let first = first.map_or(0, |first| first.0).to_string();
            let value = value.replace(FIRST, &first);
            let value =
                serde_json::from_str(&value).expect("PRESETS holds JSON, which a test reads");
            (name.to_string(), value)
        }));
        components
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_hold_json_and_real_icons() {
        for Preset { icon, pieces, .. } in &PRESETS {
            assert!(parallax::icons::lookup(icon).is_some(), "no icon {icon}");
            for piece in *pieces {
                let components = piece.components(Some(Id(7)));
                assert_eq!(components["Name"], piece.0);
                let text = json!(components).to_string();
                assert!(!text.contains('$'), "{text}");
            }
        }
        let [.., Preset { pieces, .. }] = &PRESETS;
        let camera = pieces[1].components(Some(Id(7)));
        assert_eq!(camera["Follow"]["target"], 7);
    }
}
