//! Fields that name something: a file of the project, an animation of the model, an entity. The inspector offers what there
//! is in place of a text or a number.

use locus_protocol::Entity;
use serde_json::{Value, json};

use crate::{
    files::{File, Listing},
    known::{Known, label},
    project::ASSETS,
    schema::Place,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Names {
    File {
        /// The directory of the project that the name starts from.
        from: &'static str,
        ends: &'static [&'static str],
        /// Files with these ends or names are something else.
        but: &'static [&'static str],
    },
    /// Of the entity's own model.
    Animation,
    Entity,
}

const fn picture(ends: &'static [&'static str]) -> Names {
    Names::File {
        from: ASSETS,
        ends,
        but: &[],
    }
}

/// What the engine reads as a picture of a surface.
const PICTURES: &[&str] = &[".png", ".jpg", ".jpeg"];

/// By component and field; the field is empty for a component that is nothing but the name.
const FIELDS: [(&str, &str, Names); 13] = [
    (
        "Script",
        "file",
        Names::File {
            from: "",
            ends: &[".ts", ".js", ".rs"],
            but: &[".d.ts"],
        },
    ),
    (
        "Model",
        "",
        Names::File {
            from: ASSETS,
            ends: &[".glb", ".gltf"],
            but: &[],
        },
    ),
    (
        "Instance",
        "",
        Names::File {
            from: "",
            ends: &[".bsn"],
            but: &[],
        },
    ),
    (
        "AnimationGraph",
        "file",
        Names::File {
            from: "",
            ends: &[".json"],
            // The engine's own, and those of tools.
            but: &[
                "input.json",
                "input.user.json",
                "tsconfig.json",
                "package.json",
                "package-lock.json",
            ],
        },
    ),
    ("Animation", "name", Names::Animation),
    (
        "Environment",
        "Picture",
        picture(&[".hdr", ".exr", ".png", ".jpg", ".jpeg"]),
    ),
    ("Terrain", "heights", picture(&[".png", ".raw", ".r16"])),
    ("Terrain", "weights", picture(&[".png"])),
    ("Terrain", "color", picture(PICTURES)),
    ("Terrain", "normal", picture(PICTURES)),
    ("Terrain", "roughness", picture(PICTURES)),
    ("Follow", "target", Names::Entity),
    ("Connections", "target", Names::Entity),
];

/// What the field at a place names, if it names something.
pub fn named(place: &Place) -> Option<Names> {
    let field = place.field_name();
    let row = (FIELDS.iter()).find(|(of, name, _)| *of == place.component && *name == field);
    row.map(|(.., names)| *names)
}

impl Names {
    /// What there is to choose from: how it is called on screen and the value that names it.
    pub fn choices(self, known: &Known, files: &Listing) -> Vec<(String, Value)> {
        let nothing = ("None".to_string(), json!(""));
        match self {
            Self::File { from, ends, but } => {
                let is = |name: &str, these: &[&str]| these.iter().any(|end| name.ends_with(end));
                let fits = |file: &&File| is(&file.name(), ends) && !is(&file.name(), but);
                let mut paths: Vec<String> = (files.files.iter().filter(fits))
                    .filter_map(|file| Some(file.path.strip_prefix(from).ok()?.to_str()?.into()))
                    .collect();
                paths.sort();
                let paths = paths.into_iter().map(|path| (path.clone(), json!(path)));
                [nothing].into_iter().chain(paths).collect()
            }
            Self::Animation => {
                let known = known.animations.iter().map(|animation| &animation.name);
                let known = known.map(|name| (name.clone(), json!(name)));
                [nothing].into_iter().chain(known).collect()
            }
            Self::Entity => {
                // A model has hundreds of bones: they are found in the tree.
                let own = known.entities.iter().filter(|entity| !entity.id.is_inner());
                own.map(|entity| (numbered(entity), json!(entity.id)))
                    .collect()
            }
        }
    }
}

fn numbered(entity: &Entity) -> String {
    format!("{} ({})", label(entity), entity.id.0)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use locus_protocol::Animation;

    use super::*;
    use crate::{files::Kind, known::tests::known};

    #[test]
    fn a_field_that_names_something_offers_what_there_is() {
        let mut scene = known(&[(1, None), (2, None), ((1 << 52) + 5, Some(2))], &[]);
        scene.entities[0].name = Some("Player".into());
        scene.animations = vec![Animation {
            name: "Walk".into(),
            seconds: 1.,
        }];
        let files = [
            "scenes/a.bsn",
            "assets/b/tree.glb",
            "scripts/go.ts",
            "locus.d.ts",
            "input.json",
            "animations/hero.json",
            "tree.glb",
            "assets/noon.hdr",
            "assets/grass.jpg",
            "assets/hills.r16",
        ];
        let files = Listing {
            files: (files.iter().map(Path::new))
                .map(|path| File {
                    path: path.into(),
                    kind: Kind::of(path),
                    changed: None,
                })
                .collect(),
            cut: false,
        };
        let whole = Place::component;
        let rows = [
            (whole("Script").field("file"), Some("None scripts/go.ts")),
            (whole("Model"), Some("None b/tree.glb")),
            (whole("Instance"), Some("None scenes/a.bsn")),
            (
                whole("AnimationGraph").field("file"),
                Some("None animations/hero.json"),
            ),
            (
                whole("Environment").field("sky").inside("Picture"),
                Some("None grass.jpg noon.hdr"),
            ),
            (whole("Terrain").field("heights"), Some("None hills.r16")),
            (
                (whole("Terrain").field("surfaces"))
                    .inside("0")
                    .field("color"),
                Some("None grass.jpg"),
            ),
            (whole("Animation").field("name"), Some("None Walk")),
            (whole("Animation").field("speed"), None),
            (
                whole("Follow").field("target"),
                Some("Player (1) Entity 2 (2)"),
            ),
            (
                whole("Connections").inside("0").field("target"),
                Some("Player (1) Entity 2 (2)"),
            ),
            (whole("Name"), None),
        ];
        for (place, expected) in rows {
            let offered = named(&place).map(|names| {
                let choices = names.choices(&scene, &files);
                let names: Vec<String> = choices.into_iter().map(|(name, _)| name).collect();
                names.join(" ")
            });
            assert_eq!(offered.as_deref(), expected, "{place:?}");
        }
    }
}
