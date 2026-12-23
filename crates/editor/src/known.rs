//! What the editor knows of the scene, as the engine last told it. Every panel and action reads this one copy.

use std::collections::{HashMap, HashSet};

use locus_protocol::{Entity, Id, Mode, Script, ScriptError, Status, Type};

/// Kept only while an engine runs: a new one starts from nothing.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub status: Option<Status>,
    /// Every entity, with the values of `ICONS`' types only.
    pub entities: Vec<Entity>,
    pub types: Vec<Type>,
    /// The first selected entity with all its values: what the inspector shows.
    pub shown: Option<Entity>,
    /// Those that entities use.
    pub scripts: Vec<Script>,
}

/// An entity's children, in the engine's order, in a tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub id: Id,
    pub children: Vec<Branch>,
}

/// The first of these types an entity has gives its icon in the tree. A type the engine lacks is skipped.
pub const ICONS: [(&str, &str); 7] = [
    ("Instance", "clapperboard"),
    ("Camera3d", "video"),
    ("DirectionalLight", "sun"),
    ("PointLight", "lightbulb"),
    ("SpotLight", "lamp"),
    ("Model", "package"),
    ("Shape", "box"),
];

impl Known {
    pub fn selected(&self) -> &[Id] {
        self.status.as_ref().map_or(&[], |status| &status.selected)
    }

    pub fn mode(&self) -> Option<Mode> {
        Some(self.status.as_ref()?.mode)
    }

    pub fn unsaved(&self) -> bool {
        self.status.as_ref().is_some_and(|status| status.unsaved)
    }

    pub fn has_type(&self, name: &str) -> bool {
        self.types.iter().any(|known| known.name == name)
    }

    /// The scene file an entity stands for or is part of, by its path in the project.
    pub fn instanced(&self, id: Id) -> Option<&str> {
        let find = |id| self.entities.iter().find(|entity| entity.id == id);
        let mut line = std::iter::successors(find(id), |entity| find(entity.parent?));
        line.find_map(|entity| entity.components.get("Instance")?.as_str())
            .filter(|file| !file.is_empty())
    }

    /// What is wrong with the script of an entity, and its file.
    pub fn script_error(&self, id: Id) -> Option<(&Script, &ScriptError)> {
        let script = self
            .scripts
            .iter()
            .find(|script| script.entities.contains(&id))?;
        Some((script, script.error.as_ref()?))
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
    match entity.name.as_deref() {
        None | Some("") => format!("Entity {}", entity.id.0),
        Some(name) => name.into(),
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
            }),
            entities: (entities.iter())
                .map(|(id, parent)| Entity {
                    id: Id(*id),
                    parent: parent.map(Id),
                    name: None,
                    components: Components::new(),
                })
                .collect(),
            ..Known::default()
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
