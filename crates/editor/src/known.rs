//! What the editor knows of the scene, as the engine last told it. Every panel and action reads this one copy.

use std::collections::{HashMap, HashSet};

use locus_protocol::{
    Animation, Command, Components, DataFile, Entity, Id, Materials, Mode, Script, ScriptError,
    ScriptState, Status, Stroke, Type,
};
use serde_json::{Value, json};

use crate::{look::Tone, project::ASSETS, schema::Place};

/// What the fields of a material file are under, where those of an entity have their component's name.
pub const MATERIAL: &str = "MaterialFile";
/// Which bones of a model swing.
pub const JIGGLE: &str = "Jiggle";

/// The material file whose fields the inspector shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// By its path in `assets/`.
    pub file: String,
    /// While a field is dragged it is ahead of the engine. None if the file can't be read.
    pub value: Option<Value>,
}

/// Kept only while an engine runs: a new one starts from nothing.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub status: Option<Status>,
    /// Every entity, with the values of `ICONS`' types and of `JIGGLE` only.
    pub entities: Vec<Entity>,
    pub types: Vec<Type>,
    /// The first selected entity with all its values: what the inspector shows.
    pub shown: Option<Entity>,
    /// What the model of that entity can play.
    pub animations: Vec<Animation>,
    /// Those that entities use.
    pub scripts: Vec<Script>,
    pub graphs: Vec<DataFile>,
    pub behaviours: Vec<DataFile>,
    /// Those of the project, with what the engine has of `material`.
    pub materials: Option<Materials>,
    pub material: Option<Material>,
}

/// An entity's children, in the engine's order, in a tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub id: Id,
    pub children: Vec<Branch>,
}

/// The first of these types an entity has tells what it is, with an icon and a colour. A type the engine lacks is skipped.
pub const ICONS: [(&str, &str, Tone); 31] = [
    ("Instance", "clapperboard", Tone::Scene),
    ("Camera3d", "video", Tone::Camera),
    ("DirectionalLight", "sun", Tone::Light),
    ("Environment", "cloud-sun", Tone::Light),
    ("PointLight", "lightbulb", Tone::Light),
    ("SpotLight", "lamp", Tone::Light),
    ("Character", "person-standing", Tone::Body),
    ("Scatter", "trees", Tone::Mesh),
    ("Model", "package", Tone::Model),
    ("Terrain", "mountain", Tone::Mesh),
    ("Navmesh", "waypoints", Tone::Body),
    ("NavArea", "traffic-cone", Tone::Body),
    ("NavLink", "route", Tone::Body),
    ("Effect", "sparkles", Tone::Light),
    ("Sound", "volume-2", Tone::Script),
    ("Menu", "menu", Tone::Scene),
    ("Button", "mouse-pointer-click", Tone::Scene),
    ("Slider", "sliders-horizontal", Tone::Scene),
    ("Bar", "battery-medium", Tone::Scene),
    ("Label", "type", Tone::Scene),
    ("Pin", "pin", Tone::Scene),
    ("Panel", "app-window", Tone::Scene),
    ("Socket", "puzzle", Tone::Model),
    ("Shots", "list-video", Tone::Camera),
    ("Timeline", "chart-gantt", Tone::Camera),
    ("Cells", "grid-3x3", Tone::Scene),
    ("Cell", "square-dashed", Tone::Scene),
    ("Trigger", "square-dashed", Tone::Body),
    ("RigidBody", "weight", Tone::Body),
    ("Shape", "shapes", Tone::Mesh),
    ("Script", "file-code", Tone::Script),
];

/// The other types that people meet often, for their sections in the inspector.
const ASPECTS: [(&str, &str, Tone); 32] = [
    ("Name", "tag", Tone::Quiet),
    ("Transform", "move-3d", Tone::Quiet),
    ("Visibility", "eye", Tone::Quiet),
    ("Surface", "palette", Tone::Mesh),
    ("Material", "palette", Tone::Mesh),
    ("Solid", "shield", Tone::Body),
    ("Lens", "aperture", Tone::Camera),
    ("Follow", "crosshair", Tone::Camera),
    ("Orbit", "orbit", Tone::Camera),
    ("Showing", "monitor-play", Tone::Camera),
    ("Passed", "timer", Tone::Camera),
    ("Mass", "dumbbell", Tone::Body),
    ("Joint", "bone", Tone::Body),
    ("Ragdoll", "bandage", Tone::Body),
    ("Jiggle", "wind", Tone::Body),
    ("Steer", "navigation", Tone::Body),
    ("Stance", "accessibility", Tone::Body),
    ("Navigator", "map-pin", Tone::Body),
    ("Route", "route", Tone::Body),
    ("Senses", "scan-eye", Tone::Body),
    ("Presence", "user", Tone::Body),
    ("Noticed", "bell", Tone::Body),
    ("Behaviour", "list-tree", Tone::Script),
    ("Thoughts", "brain", Tone::Script),
    ("Persona", "message-circle", Tone::Script),
    ("Dialogue", "messages-square", Tone::Script),
    ("Animation", "film", Tone::Model),
    ("AnimationGraph", "workflow", Tone::Model),
    ("AnimationState", "activity", Tone::Model),
    ("Feet", "footprints", Tone::Model),
    ("Footing", "footprints", Tone::Model),
    ("Connections", "cable", Tone::Script),
];

/// A shape is seen by its icon.
const SHAPES: [(&str, &str); 7] = [
    ("Cuboid", "box"),
    ("Sphere", "circle"),
    ("Capsule", "pill"),
    ("Plane", "square"),
    ("Cylinder", "cylinder"),
    ("Cone", "cone"),
    ("Torus", "torus"),
];

/// The icon and colour of a component.
pub fn component_icon(name: &str) -> (&'static str, Tone) {
    let row = (ICONS.iter().chain(&ASPECTS)).find(|(known, ..)| *known == name);
    row.map_or(("component", Tone::Quiet), |(_, image, tone)| {
        (image, *tone)
    })
}

/// The icon and colour of an entity, by what it is.
pub fn entity_icon(entity: &Entity) -> (&'static str, Tone) {
    let has = |name: &str| {
        let value = entity.components.get(name);
        // What never moves is scenery.
        value.is_some_and(|value| name != "RigidBody" || value != "Static")
    };
    let Some((name, image, tone)) = ICONS.iter().find(|(name, ..)| has(name)) else {
        return ("circle-dashed", Tone::Quiet);
    };
    let shape = entity.components.get("Shape").and_then(|shape| {
        let shape = shape.as_object()?.keys().next()?;
        SHAPES.iter().find(|(known, _)| known == shape)
    });
    match shape {
        Some((_, shape)) if ["RigidBody", "Shape"].contains(name) => (shape, *tone),
        _ => (image, *tone),
    }
}

/// A file with something wrong in it.
pub struct Wrong<'a> {
    pub component: &'static str,
    /// By its path in the project.
    pub file: String,
    pub entities: &'a [Id],
    pub error: &'a ScriptError,
    /// Whether the version before it still does its work.
    pub runs: bool,
}

impl Known {
    pub fn selected(&self) -> &[Id] {
        self.status.as_ref().map_or(&[], |status| &status.selected)
    }

    pub fn mode(&self) -> Option<Mode> {
        Some(self.status.as_ref()?.mode)
    }

    /// Whether a game runs or is paused: what is changed then is lost at its end.
    pub fn runs(&self) -> bool {
        matches!(self.mode(), Some(Mode::Playing | Mode::Paused))
    }

    pub fn brush(&self) -> Option<Stroke> {
        Some(self.status.as_ref()?.brush)
    }

    /// The selected terrain, else the first there is.
    pub fn terrain(&self) -> Option<&Entity> {
        let of = |entity: &&Entity| entity.components.contains_key("Terrain");
        let mut all = self.entities.iter().filter(of);
        let selected = (all.clone()).find(|entity| self.selected().contains(&entity.id));
        selected.or(all.next())
    }

    /// The model that is chosen, or that has the node that is.
    pub fn posed(&self) -> Option<Id> {
        let mut line = self.line(*self.selected().first()?);
        Some(
            line.find(|entity| entity.components.contains_key("Model"))?
                .id,
        )
    }

    /// For the bone of a model that is chosen: whether it and those below it swing by themselves, and what turns that over.
    pub fn swings(&self) -> Option<(bool, Command)> {
        let chosen = self.line(*self.selected().first()?).next()?;
        let id = self.posed().filter(|id| *id != chosen.id)?;
        let jiggle = self.line(id).next()?.components.get(JIGGLE);
        let chains = jiggle.and_then(|jiggle| jiggle["chains"].as_array());
        let mut chains = chains.cloned().unwrap_or_default();
        let count = chains.len();
        chains.retain(|chain| chain["bone"].as_str() != chosen.name.as_deref());
        let swings = chains.len() < count;
        if !swings {
            chains.push(json!({"bone": chosen.name.as_ref()?}));
        }
        let command = match chains.is_empty() {
            true => Command::Remove {
                id,
                components: vec![JIGGLE.into()],
            },
            false => Command::Insert {
                id,
                components: [(JIGGLE.into(), json!({"chains": chains}))]
                    .into_iter()
                    .collect(),
            },
        };
        Some((swings, command))
    }

    /// The camera that is chosen.
    pub fn camera(&self) -> Option<Id> {
        let chosen = *self.selected().first()?;
        let entity = self.entities.iter().find(|entity| entity.id == chosen)?;
        (entity.components.contains_key("Camera3d")).then_some(chosen)
    }

    pub fn unsaved(&self) -> bool {
        self.status.as_ref().is_some_and(|status| status.unsaved)
    }

    pub fn has_type(&self, name: &str) -> bool {
        self.types.iter().any(|known| known.name == name)
    }

    /// The scene file an entity stands for or is part of, by its path in the project.
    pub fn instanced(&self, id: Id) -> Option<&str> {
        self.line(id)
            .find_map(|entity| entity.components.get("Instance")?.as_str())
            .filter(|file| !file.is_empty())
    }

    /// What a field of the shown entity has names for in the file that its component names, with what each is without it.
    pub fn names(&self, place: &Place) -> Option<&Components> {
        let files = match place.component.as_str() {
            "AnimationGraph" => &self.graphs,
            "Behaviour" => &self.behaviours,
            _ => return None,
        };
        let id = self.shown.as_ref()?.id;
        let file = files.iter().find(|file| file.entities.contains(&id))?;
        let mut fields = file.names.iter();
        Some(fields.find(|(field, _)| place.ends(field))?.1)
    }

    /// The files that the engine found something wrong with, by the component that names them.
    pub fn wrong(&self) -> impl Iterator<Item = Wrong<'_>> {
        let scripts = self.scripts.iter().filter_map(|script| {
            Some(Wrong {
                component: "Script",
                file: script.at.as_ref().unwrap_or(&script.file).clone(),
                entities: &script.entities,
                error: script.error.as_ref()?,
                runs: script.state == ScriptState::Running,
            })
        });
        let data = [
            ("AnimationGraph", &self.graphs),
            ("Behaviour", &self.behaviours),
        ];
        let data = data.into_iter().flat_map(|(component, files)| {
            files.iter().filter_map(move |data| {
                Some(Wrong {
                    component,
                    file: data.file.clone(),
                    entities: &data.entities,
                    error: data.error.as_ref()?,
                    runs: false,
                })
            })
        });
        let files = self.materials.iter().flat_map(|all| &all.files);
        let materials = files.filter_map(|material| {
            Some(Wrong {
                component: "Material",
                file: format!("{ASSETS}/{}", material.file),
                entities: &material.entities,
                error: material.error.as_ref()?,
                runs: false,
            })
        });
        scripts.chain(data).chain(materials)
    }

    /// The value of a component of the shown entity, or of the shown material.
    pub fn value(&self, component: &str) -> Option<&Value> {
        match component {
            MATERIAL => self.material.as_ref()?.value.as_ref(),
            _ => self.shown.as_ref()?.components.get(component),
        }
    }

    pub fn value_mut(&mut self, component: &str) -> Option<&mut Value> {
        match component {
            MATERIAL => self.material.as_mut()?.value.as_mut(),
            _ => self.shown.as_mut()?.components.get_mut(component),
        }
    }

    /// What a new one has.
    pub fn usual(&self, component: &str) -> Option<&Value> {
        match component {
            MATERIAL => Some(&self.materials.as_ref()?.default),
            _ => (self.types.iter().find(|known| known.name == component))
                .map(|known| &known.default),
        }
    }

    /// The entity and all it is in, from the inside out.
    pub fn line(&self, id: Id) -> impl Iterator<Item = &Entity> {
        let find = |id| self.entities.iter().find(move |entity| entity.id == id);
        std::iter::successors(find(id), move |entity| find(entity.parent?))
    }

    /// The selected entities without those under another selected one: what moving, copying or deleting them means.
    pub fn selected_roots(&self) -> Vec<Id> {
        let parents: HashMap<Id, Id> = (self.entities.iter())
            .filter_map(|entity| Some((entity.id, entity.parent?)))
            .collect();
        let selected = self.selected();
        let covered = |id: &Id| {
            std::iter::successors(parents.get(id), |id| parents.get(id))
                .any(|above| selected.contains(above))
        };
        selected.iter().filter(|id| !covered(id)).copied().collect()
    }

    /// The scene as a tree. An entity whose parent is not in the list is at the top, so none is ever hidden.
    pub fn tree(&self) -> Vec<Branch> {
        let here: HashSet<Id> = self.entities.iter().map(|entity| entity.id).collect();
        let mut under: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
        for entity in &self.entities {
            let parent = entity.parent.filter(|parent| here.contains(parent));
            under.entry(parent).or_default().push(entity.id);
        }
        branches(None, &mut under)
    }
}

/// What of a tree `fits`, with all that it is in.
pub fn sifted(branches: Vec<Branch>, fits: &impl Fn(Id) -> bool) -> Vec<Branch> {
    (branches.into_iter())
        .filter_map(|Branch { id, children }| {
            let children = sifted(children, fits);
            (fits(id) || !children.is_empty()).then_some(Branch { id, children })
        })
        .collect()
}

fn branches(parent: Option<Id>, under: &mut HashMap<Option<Id>, Vec<Id>>) -> Vec<Branch> {
    let children = under.remove(&parent).unwrap_or_default();
    (children.into_iter())
        .map(|id| Branch {
            id,
            children: branches(Some(id), under),
        })
        .collect()
}

/// What to call an entity on screen.
pub fn label(entity: &Entity) -> String {
    match (entity.name.as_deref(), entity.components.get("Cell")) {
        (Some(name), _) if !name.is_empty() => name.into(),
        (_, Some(cell)) => format!("Cell {}, {}", cell["x"], cell["z"]),
        _ => format!("Entity {}", entity.id.0),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use locus_protocol::{Components, Tool};

    /// A scene of (id, parent) with these selected.
    pub fn known(entities: &[(u64, Option<u64>)], selected: &[u64]) -> Known {
        Known {
            status: Some(Status {
                mode: Mode::Edit,
                tick: 0,
                revision: 0,
                scene: None,
                unsaved: false,
                can_undo: false,
                can_redo: false,
                selected: selected.iter().copied().map(Id).collect(),
                tool: Tool::Select,
                brush: Default::default(),
                steps: Default::default(),
                through: None,
                trusted: true,
            }),
            entities: (entities.iter())
                .map(|(id, parent)| Entity {
                    id: Id(*id),
                    parent: parent.map(Id),
                    name: None,
                    components: Components::new(),
                    changed: Vec::new(),
                })
                .collect(),
            ..Known::default()
        }
    }

    #[test]
    fn a_bone_begins_to_swing_and_stops() {
        let mut known = known(&[(1, None), (2, Some(1))], &[2]);
        known.entities[0]
            .components
            .insert("Model".into(), json!("cat.glb"));
        known.entities[1].name = Some("Tail".into());
        let chains = |bones: &[&str]| {
            let chains: Vec<Value> = bones.iter().map(|bone| json!({"bone": bone})).collect();
            json!({"chains": chains})
        };
        let rows = [
            (None, false, Some(chains(&["Tail"]))),
            (
                Some(chains(&["Ear"])),
                false,
                Some(chains(&["Ear", "Tail"])),
            ),
            (Some(chains(&["Tail", "Ear"])), true, Some(chains(&["Ear"]))),
            (Some(chains(&["Tail"])), true, None),
        ];
        for (before, swings, after) in rows {
            let components = &mut known.entities[0].components;
            components.remove(JIGGLE);
            components.extend(before.map(|before| (JIGGLE.to_string(), before)));
            let (is_on, command) = known.swings().unwrap();
            let made = match command {
                Command::Insert { components, .. } => components.get(JIGGLE).cloned(),
                _ => None,
            };
            assert_eq!((is_on, made), (swings, after));
        }
        known.status.as_mut().unwrap().selected = vec![Id(1)];
        assert_eq!(known.swings(), None, "the model itself is no bone");
    }

    #[test]
    fn an_entity_has_the_icon_of_what_it_is() {
        type Row = (
            &'static [(&'static str, &'static str)],
            (&'static str, Tone),
        );
        const CAPSULE: &str = r#"{"Capsule": {"radius": 1, "length": 1}}"#;
        let rows: [Row; 6] = [
            (&[], ("circle-dashed", Tone::Quiet)),
            (&[("Shape", CAPSULE)], ("pill", Tone::Mesh)),
            (
                &[("Shape", CAPSULE), ("RigidBody", r#""Dynamic""#)],
                ("pill", Tone::Body),
            ),
            (
                &[("Shape", CAPSULE), ("RigidBody", r#""Static""#)],
                ("pill", Tone::Mesh),
            ),
            (&[("Script", "{}")], ("file-code", Tone::Script)),
            (
                &[("Shape", CAPSULE), ("Instance", r#""a.bsn""#)],
                ("clapperboard", Tone::Scene),
            ),
        ];
        for (components, expected) in rows {
            let mut entity = known(&[(1, None)], &[]).entities.remove(0);
            entity.components = (components.iter())
                .map(|(name, value)| (name.to_string(), serde_json::from_str(value).unwrap()))
                .collect();
            assert_eq!(entity_icon(&entity), expected, "{components:?}");
        }
    }

    #[test]
    fn every_icon_is_a_real_one() {
        let kinds = ICONS.iter().chain(&ASPECTS).map(|(_, image, _)| image);
        for image in kinds.chain(SHAPES.iter().map(|(_, image)| image)) {
            assert!(parallax::icons::lookup(image).is_some(), "no icon {image}");
        }
    }

    #[test]
    fn a_flat_list_becomes_a_tree() {
        fn text(branches: &[Branch]) -> String {
            let one = |branch: &Branch| match text(&branch.children) {
                inner if inner.is_empty() => branch.id.0.to_string(),
                inner => format!("{}({inner})", branch.id.0),
            };
            branches.iter().map(one).collect::<Vec<_>>().join(" ")
        }
        type Row = (&'static str, &'static [(u64, Option<u64>)], &'static str);
        let rows: [Row; 5] = [
            ("nothing", &[], ""),
            ("only tops", &[(2, None), (1, None)], "2 1"),
            (
                "nested",
                &[(1, None), (2, Some(1)), (3, Some(2)), (4, Some(1))],
                "1(2(3) 4)",
            ),
            (
                "a child before its parent",
                &[(3, Some(1)), (1, None)],
                "1(3)",
            ),
            (
                "a parent that is not there",
                &[(1, None), (5, Some(9))],
                "1 5",
            ),
        ];
        for (name, entities, expected) in rows {
            assert_eq!(text(&known(entities, &[]).tree()), expected, "{name}");
        }
        let (_, nested, _) = rows[2];
        for (id, expected) in [(3, "1(2(3))"), (4, "1(4)"), (1, "1"), (9, "")] {
            let sifted = sifted(known(nested, &[]).tree(), &|this| this.0 == id);
            assert_eq!(text(&sifted), expected, "only {id}");
        }
    }

    #[test]
    fn an_instance_and_what_is_in_it_name_their_file() {
        let mut scene = known(
            &[
                (1, None),
                (2, Some(1)),
                (3, Some(2)),
                (4, Some(3)),
                (5, None),
            ],
            &[],
        );
        for (index, file) in [(1, "tree.bsn"), (2, "leaf.bsn"), (4, "")] {
            let instance = Components::from([("Instance".into(), file.into())]);
            scene.entities[index].components = instance;
        }
        let rows = [
            (1, None),
            (2, Some("tree.bsn")),
            (3, Some("leaf.bsn")),
            (4, Some("leaf.bsn")),
            (5, None),
        ];
        for (id, expected) in rows {
            assert_eq!(scene.instanced(Id(id)), expected, "{id}");
        }
    }

    #[test]
    fn selected_roots_leave_out_what_goes_along() {
        let scene = [(1, None), (2, Some(1)), (3, Some(2)), (4, None)];
        let rows: [(&str, &[u64], &[u64]); 5] = [
            ("nothing", &[], &[]),
            ("a child alone", &[3], &[3]),
            ("a parent and its child", &[2, 1], &[1]),
            ("a grandparent and its grandchild", &[1, 3], &[1]),
            ("strangers, in order", &[4, 2], &[4, 2]),
        ];
        for (name, selected, expected) in rows {
            let roots = known(&scene, selected).selected_roots();
            assert_eq!(
                roots,
                expected.iter().copied().map(Id).collect::<Vec<_>>(),
                "{name}"
            );
        }
    }
}
