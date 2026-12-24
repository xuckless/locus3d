//! The scene panel: the entities as a tree, to choose, rename, move, add, copy and delete.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use locus_protocol::{Command, Components, Entity as Thing, Id, Mode};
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
use serde_json::Value;

use crate::{
    actions::Act,
    assets::Asset,
    editor::action_item,
    known::{Branch, entity_icon, label, sifted},
    look::{DOT, FIELD, FOLD, ICON, INDENT, ROW, SMALL_ICON, Tone, glyph},
    model::Model,
    panel::{bar, carried, dock_panel, empty, small_field, small_search},
    presets::PRESETS,
};

pub struct ScenePanel {
    model: Entity<Model>,
    tree: Entity<TreeState>,
    /// Entities that were opened or folded: all are open at first but the models, whose bones can be hundreds.
    turned: HashSet<Id>,
    /// Entities to be marked, as something in them is not as in its file.
    changed: HashSet<Id>,
    /// The first selected one, once it was scrolled to.
    revealed: Option<Id>,
    /// Only what has these words in its name is shown.
    words: String,
    filter: Entity<TextField>,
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

fn tree_id(id: Id) -> SharedString {
    id.0.to_string().into()
}

/// Whether its children are seen when nobody has opened or folded it.
fn opens(entity: &Thing) -> bool {
    !entity.components.contains_key("Model")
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
        cx.subscribe(&tree, |panel, _, event: &TreeEvent, cx| {
            let (TreeEvent::Expanded(id) | TreeEvent::Collapsed(id)) = event;
            if let Ok(id) = id.parse().map(Id) {
                panel.turn(id, matches!(event, TreeEvent::Expanded(_)), cx);
            }
        })
        .detach();
        let filter = cx.new(|cx| {
            TextField::new("filter-entities", cx)
                .label("Find entities")
                .placeholder("Find")
        });
        // It tells of its changes only when a person types them.
        cx.observe(&filter, |panel, filter, cx| {
            let words = filter.read(cx).text().trim().to_lowercase();
            if words != panel.words {
                panel.words = words;
                // The chosen one may be anywhere in what is shown now.
                panel.revealed = None;
                panel.sync(cx);
            }
        })
        .detach();
        Self {
            model,
            tree,
            turned: HashSet::new(),
            changed: HashSet::new(),
            revealed: None,
            words: String::new(),
            filter,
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
        fn items(
            branches: Vec<Branch>,
            entities: &HashMap<Id, &Thing>,
            is_open: &impl Fn(&Thing) -> bool,
        ) -> Vec<TreeItem> {
            let item = |Branch { id, children }| {
                let entity = entities[&id];
                TreeItem::new(tree_id(id), label(entity))
                    .expanded(is_open(entity))
                    .children(items(children, entities, is_open))
            };
            branches.into_iter().map(item).collect()
        }
        let known = &self.model.read(cx).known;
        let entities: HashMap<Id, &Thing> = (known.entities.iter())
            .map(|entity| (entity.id, entity))
            .collect();
        let words = &self.words;
        let tree = match words.is_empty() {
            true => known.tree(),
            false => sifted(known.tree(), &|id| {
                label(entities[&id]).to_lowercase().contains(words)
            }),
        };
        let is_open =
            |entity: &Thing| !words.is_empty() || opens(entity) != self.turned.contains(&entity.id);
        let items = items(tree, &entities, &is_open);
        // In a game nearly all of it moves.
        let changed = (known.entities.iter())
            .filter(|entity| known.mode() == Some(Mode::Edit) && !entity.changed.is_empty());
        self.changed = changed
            .flat_map(|entity| known.line(entity.id))
            .map(|entity| entity.id)
            .collect();
        let first = known.selected().first().copied();
        let is_new = std::mem::replace(&mut self.revealed, first) != first;
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            if let Some(first) = first.map(tree_id) {
                if is_new {
                    tree.reveal_item(&first, ScrollStrategy::Nearest, cx);
                }
                tree.set_selected_index(tree.index_of(&first), cx);
            }
        });
        cx.notify();
    }

    /// Opens or folds an entity.
    fn turn(&mut self, id: Id, open: bool, cx: &mut Context<Self>) {
        let known = &self.model.read(cx).known;
        let entity = known.entities.iter().find(|entity| entity.id == id);
        match entity.is_some_and(|entity| opens(entity) != open) {
            true => self.turned.insert(id),
            false => self.turned.remove(&id),
        };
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
        (PRESETS.iter().filter(|preset| preset.fits(known)))
            .map(|preset| {
                let model = self.model.clone();
                MenuItem::new(preset.pieces[0].0)
                    .leading(|_, _| icon(preset.icon).size(ICON))
                    .on_select(move |_, cx| {
                        model.update(cx, |model, cx| model.add_preset(preset, parent, cx));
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
        let is_open = entry.is_expanded();
        let chevron = if is_open {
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
                        panel.turn(id, !is_open, cx);
                        panel.sync(cx);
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
            .when(self.changed.contains(&id), |this| {
                let own = entity.is_some_and(|entity| !entity.changed.is_empty());
                // Its own changes, or only those further in.
                let tone = if own { Tone::Accent } else { Tone::Quiet };
                this.child(
                    div()
                        .flex_none()
                        .size(DOT)
                        .mr_2()
                        .rounded_full()
                        .bg(tone.of(cx)),
                )
            })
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
        .chain(self.changed.contains(&id).then(|| {
            let model = self.model.clone();
            MenuItem::new("Take Back Changes")
                .leading(|_, _| icon("undo-2").size(ICON))
                .on_select(move |_, cx| model.update(cx, |model, cx| model.revert_in(id, cx)))
        }))
        .chain(known.instanced(id).into_iter().flat_map(|file| {
            let (model, path) = (self.model.clone(), PathBuf::from(file));
            let open = MenuItem::new(format!("Open {file}"))
                .leading(|_, _| icon("clapperboard").size(ICON))
                .on_select(move |_, cx| {
                    model.update(cx, |model, cx| model.open(&path, cx));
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
        let bar = bar()
            .child(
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
            )
            .child(
                small_search("find-entity", &self.filter, cx)
                    .flex_1()
                    .min_w_0(),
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
                        (true, false) if self.tree.read(cx).entry(0).is_none() => {
                            this.child(empty("search", "Nothing here has that in its name", cx))
                        }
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
