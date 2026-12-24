//! The scene panel: the entities as a tree, to choose, rename, move, add, copy and delete.

use std::collections::HashSet;

use locus_protocol::{Command, Components, Id};
use parallax::{
    gpui::{MouseButton, Point, ScrollStrategy},
    icons::icon,
    prelude::*,
    widgets::{
        ContextMenu, ControlSize, DropdownMenu, MenuItem, Scrollbar,
        actions::Cancel,
        text_field::{TextField, TextFieldEvent},
        tree::{TreeEntry, TreeEvent, TreeItem, TreeState, UnstyledTree},
    },
};
use serde_json::{Value, json};

use crate::{
    actions::Act,
    assets::{Asset, OpenScene},
    editor::action_item,
    known::{Branch, Known, entity_icon, label},
    look::{FIELD, FOLD, ICON, INDENT, ROW, SMALL_ICON, Tone, glyph},
    model::Model,
    panel::{bar, carried, dock_panel, empty, small_field},
};

type Preset = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// What the add menu makes: a name, an icon and the components as JSON, where fields left out get the engine's defaults.
/// A row with a type the engine lacks is not offered.
const PRESETS: [Preset; 10] = [
    ("Empty", "circle-dashed", &[]),
    (
        "Cube",
        "box",
        &[("Shape", r#"{"Cuboid": {"size": [1, 1, 1]}}"#)],
    ),
    (
        "Sphere",
        "circle",
        &[("Shape", r#"{"Sphere": {"radius": 0.5}}"#)],
    ),
    (
        "Capsule",
        "pill",
        &[("Shape", r#"{"Capsule": {"radius": 0.4, "length": 1}}"#)],
    ),
    (
        "Plane",
        "square",
        &[("Shape", r#"{"Plane": {"size": [10, 10]}}"#)],
    ),
    ("Camera", "video", &[("Camera3d", "{}")]),
    ("Sun", "sun", &[("DirectionalLight", "{}")]),
    ("Point Light", "lightbulb", &[("PointLight", "{}")]),
    ("Spot Light", "lamp", &[("SpotLight", "{}")]),
    ("Environment", "cloud-sun", &[("Environment", "{}")]),
];

pub struct ScenePanel {
    model: Entity<Model>,
    tree: Entity<TreeState>,
    /// Entities whose children are hidden.
    folded: HashSet<Id>,
    renaming: Option<Renaming>,
    focus: FocusHandle,
    /// Where the editor's actions are heard.
    home: FocusHandle,
}

struct Renaming {
    id: Id,
    field: Entity<TextField>,
    _done: Subscription,
}

/// An entity on its way to another parent, and what the pointer carries.
#[derive(Clone)]
struct Dragged {
    id: Id,
    label: SharedString,
    /// Where in its row the pointer took it.
    grabbed: Point<Pixels>,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        carried(self.label.clone(), self.grabbed, cx)
    }
}

dock_panel!(ScenePanel, "scene", "Scene");

impl EventEmitter<OpenScene> for ScenePanel {}

fn tree_id(id: Id) -> SharedString {
    id.0.to_string().into()
}

fn id_of(item: &TreeItem) -> Option<Id> {
    item.id.parse().ok().map(Id)
}

impl ScenePanel {
    pub fn new(model: Entity<Model>, home: FocusHandle, cx: &mut Context<Self>) -> Self {
        let tree = cx.new(|cx| TreeState::new(cx));
        cx.observe(&model, |panel, _, cx| panel.sync(cx)).detach();
        // The arrow keys move the tree's own selection: pass it on.
        cx.observe(&tree, |panel, tree, cx| {
            let id = tree.read(cx).selected_item().and_then(id_of);
            let model = panel.model.read(cx);
            if let Some(id) = id
                && model.known.selected().first() != Some(&id)
            {
                panel.select(vec![id], cx);
            }
        })
        .detach();
        cx.subscribe(&tree, |panel, _, event: &TreeEvent, _| {
            let (TreeEvent::Expanded(id) | TreeEvent::Collapsed(id)) = event;
            if let Ok(id) = id.parse().map(Id) {
                match event {
                    TreeEvent::Expanded(_) => panel.folded.remove(&id),
                    TreeEvent::Collapsed(_) => panel.folded.insert(id),
                };
            }
        })
        .detach();
        Self {
            model,
            tree,
            folded: HashSet::new(),
            renaming: None,
            focus: cx.focus_handle(),
            home,
        }
    }

    fn select(&self, ids: Vec<Id>, cx: &mut Context<Self>) {
        let select = Command::Select { ids };
        self.model.update(cx, |model, cx| model.tell(select, cx));
    }

    /// Shows the model's entities and selection.
    fn sync(&mut self, cx: &mut Context<Self>) {
        fn items(branches: Vec<Branch>, known: &Known, folded: &HashSet<Id>) -> Vec<TreeItem> {
            let item = |branch: Branch| {
                let entity = known.entities.iter().find(|entity| entity.id == branch.id);
                TreeItem::new(tree_id(branch.id), entity.map_or(String::new(), label))
                    .expanded(!folded.contains(&branch.id))
                    .children(items(branch.children, known, folded))
            };
            branches.into_iter().map(item).collect()
        }
        let known = &self.model.read(cx).known;
        let items = items(known.tree(), known, &self.folded);
        let first = known.selected().first().copied().map(tree_id);
        self.tree.update(cx, |tree, cx| {
            let before = tree.selected_item().map(|item| item.id.clone());
            tree.set_items(items, cx);
            if let Some(first) = first {
                if before.as_ref() != Some(&first) {
                    tree.reveal_item(&first, ScrollStrategy::Nearest, cx);
                }
                tree.set_selected_index(tree.index_of(&first), cx);
            }
        });
        cx.notify();
    }

    fn fold(&mut self, id: Id, cx: &mut Context<Self>) {
        if !self.folded.remove(&id) {
            self.folded.insert(id);
        }
        self.sync(cx);
    }

    /// Turns the first selected entity's label into a text field.
    pub fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let known = &self.model.read(cx).known;
        let Some(id) = known.selected().first().copied() else {
            return;
        };
        let entity = known.entities.iter().find(|entity| entity.id == id);
        let name = entity.map_or(String::new(), label);
        let field = small_field("Name", &name, window, cx);
        let done = cx.subscribe(&field, |panel, field, event, cx| {
            if matches!(event, TextFieldEvent::Submit | TextFieldEvent::Blur)
                && let Some(renaming) = panel.renaming.take()
            {
                let name = field.read(cx).text().trim().to_string();
                let insert = Command::Insert {
                    id: renaming.id,
                    components: Components::from([("Name".into(), Value::String(name.clone()))]),
                };
                let known = &panel.model.read(cx).known;
                let old = known
                    .entities
                    .iter()
                    .find(|entity| entity.id == renaming.id);
                if !name.is_empty() && old.is_some_and(|old| label(old) != name) {
                    panel.model.update(cx, |model, cx| model.tell(insert, cx));
                }
                cx.notify();
            }
        });
        self.renaming = Some(Renaming {
            id,
            field,
            _done: done,
        });
        cx.notify();
    }

    /// Moves an entity under another, or to the top.
    fn put(&self, dragged: &Dragged, parent: Option<Id>, cx: &mut Context<Self>) {
        let id = dragged.id;
        if parent != Some(id) {
            let reparent = Command::Reparent { id, parent };
            self.model.update(cx, |model, cx| model.tell(reparent, cx));
        }
    }

    /// The add menu's rows; what they make goes under `parent`.
    fn presets(&self, parent: Option<Id>, cx: &App) -> Vec<MenuItem> {
        let known = &self.model.read(cx).known;
        (PRESETS.iter())
            .filter(|(_, _, types)| types.iter().all(|(name, _)| known.has_type(name)))
            .map(|(name, image, types)| {
                let mut components = Components::from([("Name".into(), json!(name))]);
                components.extend(types.iter().map(|(name, value)| {
                    let value = serde_json::from_str(value)
                        .expect("PRESETS holds JSON, which a test reads");
                    (name.to_string(), value)
                }));
                let model = self.model.clone();
                MenuItem::new(*name)
                    .leading(|_, _| icon(*image).size(ICON))
                    .on_select(move |_, cx| {
                        model.update(cx, |model, cx| model.add(components.clone(), parent, cx));
                    })
            })
            .collect()
    }

    fn row(&self, entry: &TreeEntry, cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = id_of(entry.item()) else {
            return div().into_any_element();
        };
        let known = &self.model.read(cx).known;
        let selected = known.selected().contains(&id);
        let entity = known.entities.iter().find(|entity| entity.id == id);
        let (image, tone) = entity.map_or(("circle-dashed", Tone::Quiet), entity_icon);
        let (chosen, lit, line) = (
            Tone::Accent.faint(cx),
            Tone::Raised.of(cx),
            Tone::Line.of(cx),
        );
        let label = entry.item().label.clone();
        let chevron = if entry.is_expanded() {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let fold = div()
            .id(("fold", id.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(FOLD)
            .when(entry.is_folder(), |this| {
                this.child(icon(chevron).size(SMALL_ICON).color(Tone::Quiet.of(cx)))
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        cx.stop_propagation();
                        panel.fold(id, cx);
                    }))
            });
        let renaming = (self.renaming.as_ref()).filter(|renaming| renaming.id == id);
        let name = match renaming {
            Some(renaming) => div()
                .flex_1()
                .min_w_0()
                .pr_1()
                .on_action(cx.listener(|panel, _: &Cancel, window, cx| {
                    panel.renaming = None;
                    panel.home.focus(window, cx);
                    cx.notify();
                }))
                .child(renaming.field.clone()),
            None => div().flex_1().min_w_0().truncate().child(label.clone()),
        };
        let row = div()
            .id(("entity", id.0))
            .relative()
            .flex()
            .items_center()
            .gap_1p5()
            .h(ROW)
            .mx_1()
            .rounded(FIELD)
            .pl(INDENT * entry.depth() as f32)
            .text_sm()
            // Another file's: here it can be looked at and changed, not moved or deleted.
            .when(id.is_inner(), |this| {
                this.italic().text_color(Tone::Quiet.of(cx))
            })
            .map(|this| match selected {
                true => this.bg(chosen),
                false => this.hover(|style| style.bg(lit)),
            })
            // From the fold of each entity that this one is in.
            .children((0..entry.depth()).map(|depth| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(INDENT * depth as f32 + FOLD * 0.5)
                    .w_px()
                    .bg(line)
            }))
            .child(fold)
            .child(glyph(image, tone, cx))
            .child(name)
            .on_click(cx.listener(move |panel, event: &ClickEvent, window, cx| {
                // Or the tree would fold what was only meant to be chosen.
                cx.stop_propagation();
                if panel.renaming.is_some() {
                    return;
                }
                let mut ids = panel.model.read(cx).known.selected().to_vec();
                match event.modifiers().secondary(cx) {
                    true if ids.contains(&id) => ids.retain(|selected| *selected != id),
                    true => ids.push(id),
                    false => ids = vec![id],
                }
                panel.select(ids, cx);
                panel.tree.update(cx, |tree, cx| tree.focus(window, cx));
                if event.click_count() == 2 {
                    let focus = Command::Focus { ids: vec![id] };
                    panel.model.update(cx, |model, cx| model.tell(focus, cx));
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |panel, _, _, cx| {
                    if !panel.model.read(cx).known.selected().contains(&id) {
                        panel.select(vec![id], cx);
                    }
                }),
            )
            .when(renaming.is_none(), |this| {
                let dragged = Dragged {
                    id,
                    label,
                    grabbed: Point::default(),
                };
                this.on_drag(dragged, |dragged, grabbed, _, cx| {
                    cx.new(|_| Dragged {
                        grabbed,
                        ..dragged.clone()
                    })
                })
            })
            .drag_over::<Dragged>(move |style, _, _, _| style.bg(chosen))
            .on_drop(cx.listener(move |panel, dragged: &Dragged, _, cx| {
                cx.stop_propagation();
                panel.put(dragged, Some(id), cx);
            }))
            .drag_over::<Asset>(move |style, _, _, _| style.bg(chosen))
            .on_drop(cx.listener(move |panel, asset: &Asset, _, cx| {
                cx.stop_propagation();
                panel.model.update(cx, |model, cx| {
                    model.put(&asset.path, asset.kind, Some(id), cx);
                });
            }));
        let acts = [Act::Focus, Act::Rename, Act::Duplicate, Act::Delete];
        let menu = [
            MenuItem::submenu("Add Child", self.presets(Some(id), cx)),
            MenuItem::separator(),
        ]
        .into_iter()
        .chain(acts.map(|act| action_item(act.row(), known)))
        .chain(known.instanced(id).into_iter().flat_map(|file| {
            let (panel, path) = (cx.entity(), self.model.read(cx).project.join(file));
            let open = MenuItem::new(format!("Open {file}"))
                .leading(|_, _| icon("clapperboard").size(ICON))
                .on_select(move |_, cx| {
                    panel.update(cx, |_, cx| cx.emit(OpenScene(path.clone())));
                });
            [MenuItem::separator(), open]
        }));
        ContextMenu::new(("entity-menu", id.0))
            .action_context(self.home.clone())
            .child(row)
            .items(menu)
            .into_any_element()
    }
}

impl Render for ScenePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = &self.model.read(cx).known;
        let ready = known.status.is_some();
        let nothing = known.entities.is_empty();
        let bar = bar().child(
            DropdownMenu::new("add-entity")
                .trigger(
                    Button::new("add-entity-button")
                        .icon(icon("plus").size(ICON))
                        .label("Add Entity")
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Small)
                        .disabled(!ready),
                )
                .items(self.presets(None, cx)),
        );
        let panel = cx.entity();
        let scroll = self.tree.read(cx).scroll_handle().clone();
        let tree = UnstyledTree::new(&self.tree)
            .item(move |_, entry, _, _, cx| panel.update(cx, |panel, cx| panel.row(entry, cx)))
            .list_style(parallax::gpui::StyleRefinement::default().size_full())
            .size_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .child(bar)
            .child(
                div()
                    .id("scene-tree")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // Below the last row: to the top of the scene.
                    .on_drop(cx.listener(|panel, dragged: &Dragged, _, cx| {
                        panel.put(dragged, None, cx);
                    }))
                    .on_drop(cx.listener(|panel, asset: &Asset, _, cx| {
                        panel.model.update(cx, |model, cx| {
                            model.put(&asset.path, asset.kind, None, cx);
                        });
                    }))
                    .map(|this| match (ready, nothing) {
                        (false, _) => this.child(empty("unplug", "The engine does not run", cx)),
                        (true, true) => this.child(empty(
                            "shapes",
                            "The scene is empty. Add an entity, or drag a scene or a model here from the assets.",
                            cx,
                        )),
                        (true, false) => this.child(tree).child(
                            div()
                                .absolute()
                                .size_full()
                                .child(Scrollbar::new("scene-scrollbar", &scroll)),
                        ),
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_hold_json_and_real_icons() {
        for (name, image, components) in PRESETS {
            assert!(
                parallax::icons::lookup(image).is_some(),
                "{name}: no icon {image}"
            );
            for (component, value) in components {
                let value: Result<Value, _> = serde_json::from_str(value);
                assert!(value.is_ok(), "{name}: {component}: {value:?}");
            }
        }
    }
}
