//! The window: the menu bar over the docked panels, the command palette, and the questions before work is lost.

use std::path::{Path, PathBuf};

use locus_protocol::Command;
use parallax::{
    gpui::{Div, Keystroke, PathFilter, PathPromptOptions},
    icons::icon,
    platform::behaviour::device_behaviour,
    prelude::*,
    widgets::{
        ControlSize, DropdownMenu, MenuItem, Modals, Status, Toast, Toasts, Tooltip, WindowChrome,
        menu::shortcut_text,
    },
};
use parallax_command_palette::{Command as Palette, CommandItem, CommandState};
use parallax_dock_panels::{
    DockArea, DockLayout, DockPlacement, InsertTarget, Panel, PanelId, panel_handle,
};
use parallax_kit_base::Placement;

use crate::{
    actions::{ACTIONS, Act, Do, MENUS, Row, Run},
    assets::{Assets, Renamed},
    console::Console,
    docks,
    film::Film,
    inspector::Inspector,
    known::Known,
    look::{self, BAR, GAP, ICON, Tone, glyph, mark},
    model::{Model, OpenScene, Refused, ShowText},
    project,
    scene::ScenePanel,
    shell::{Desk, Opening, Shell},
    source::Spot,
    staging,
    text::{Text, TextEvent},
    viewport::{self, Viewport},
};

const SCENE_FILE: &str = "bsn";
/// For the texts, the first that is installed: what the desktops bring along. Parallax's code editor takes the first of the
/// theme's, installed or not (PARALLAX.md).
const MONO: &[&str] = &[
    "JetBrains Mono",
    "Adwaita Mono",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Ubuntu Mono",
    "Liberation Mono",
    "Consolas",
    "Menlo",
];

/// The docks around the view, by the action that shows and hides each.
const SIDES: [(Act, DockPlacement); 3] = [
    (Act::Left, DockPlacement::Left),
    (Act::Below, DockPlacement::Bottom),
    (Act::Right, DockPlacement::Right),
];

/// What was asked for that would lose unsaved changes.
#[derive(Clone, Debug)]
pub enum After {
    New,
    /// A scene still to be chosen.
    Open,
    OpenScene(PathBuf),
    OpenProject(PathBuf),
    CloseProject,
    /// The tab of a text.
    CloseText(Entity<Text>),
    Quit,
}

pub struct Editor {
    shell: Entity<Shell>,
    model: Entity<Model>,
    docks: Entity<DockArea>,
    scene: Entity<ScenePanel>,
    viewport: Entity<Viewport>,
    /// The open texts, the last used one at the end.
    texts: Vec<Entity<Text>>,
    palette: Entity<CommandState>,
    /// Where the actions are heard. Panels' menus and buttons send them here.
    home: FocusHandle,
}

/// Opens the window.
pub fn open(shell: Entity<Shell>, opening: Opening, cx: &mut App) {
    let behaviour = match device_behaviour() {
        Ok(behaviour) => behaviour,
        Err(error) => return log::error!("no window: {error}"),
    };
    let installed = cx.text_system().all_font_names();
    let is_there = |family: &&str| installed.iter().any(|name| name == family);
    let mono = MONO.iter().position(is_there).map(|first| &MONO[first..]);
    let options = WindowChrome::Client.options(WindowOptions {
        app_id: Some("locus3d".into()),
        window_min_size: Some(size(px(800.), px(500.))),
        ..Default::default()
    });
    cx.open_window(options, move |window, cx| {
        let theme = move |appearance| look::theme(appearance, &behaviour, mono);
        Theme::sync_system_appearance(window, cx, theme).detach();
        let desk = cx.new(|cx| Desk::new(shell, opening, window, cx));
        cx.new(|cx| Root::new(desk, window, cx))
    })
    .detach_and_log_err(cx);
}

/// A menu's row for an action, with its key.
pub fn action_item(row: &'static Row, known: &Known) -> MenuItem {
    MenuItem::new(row.title)
        .leading(|_, _| icon(row.icon).size(ICON))
        .action(Box::new(Do(row.act)))
        .disabled(!row.possible(known))
}

/// The palette's row for an action. Its own rows have their keys under the list's scrollbar (PARALLAX.md).
fn palette_row(row: &'static Row) -> impl Fn(&mut Window, &mut App) -> Div + 'static {
    move |_, cx| {
        let key = row.key.and_then(|key| Keystroke::parse(key).ok());
        let quiet = Tone::Quiet.of(cx);
        div()
            .flex()
            .w_full()
            .items_center()
            .gap_2()
            // Clear of the list's scrollbar.
            .pr_5()
            .child(icon(row.icon).size(ICON).color(quiet))
            .child(div().flex_1().child(row.title))
            .children(key.map(|key| {
                let os = cx.platform_info().os;
                div()
                    .text_xs()
                    .text_color(quiet)
                    .child(shortcut_text(&key.modifiers, &key.key, os))
            }))
    }
}

impl Editor {
    pub fn new(
        shell: Entity<Shell>,
        model: Entity<Model>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let home = cx.focus_handle();
        home.focus(window, cx);
        // Keys reach the actions through the focus, so it is never nowhere.
        cx.on_focus_lost(window, |editor, window, cx| editor.home.focus(window, cx))
            .detach();
        cx.observe_in(&model, window, |editor, _, window, cx| {
            window.set_window_title(&editor.title(cx));
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &model,
            window,
            |editor, _, refused, window, cx| match refused {
                Refused::Because(why) => warn(why, window, cx),
                Refused::PartOfScene(scene) => editor.explain(scene, window, cx),
            },
        )
        .detach();
        cx.subscribe_in(&model, window, |editor, _, ShowText(place), window, cx| {
            editor.show_text(place, window, cx);
        })
        .detach();
        cx.subscribe_in(&model, window, |editor, _, OpenScene(path), window, cx| {
            editor.open_file(path, window, cx);
        })
        .detach();
        let closing = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let quit = |editor: &mut Self, cx: &mut Context<Self>| {
                editor.guard(After::Quit, window, cx);
            };
            closing.update(cx, quit).is_err()
        });
        let scene = cx.new(|cx| ScenePanel::new(model.clone(), home.clone(), cx));
        let viewport = cx.new(|cx| Viewport::new(model.clone(), home.clone(), window, cx));
        let inspector = cx.new(|cx| Inspector::new(model.clone(), window, cx));
        let console = cx.new(|cx| Console::new(model.clone(), cx));
        let assets = cx.new(|cx| Assets::new(model.clone(), cx));
        let film = cx.new(|cx| Film::new(model.clone(), cx));
        cx.subscribe(&assets, |editor, _, Renamed { from, to }, cx| {
            for text in &editor.texts {
                text.update(cx, |text, cx| text.renamed(from, to, cx));
            }
        })
        .detach();
        fn tabs<P: Panel>(panel: Entity<P>, cx: &mut App) -> DockLayout {
            DockLayout::tabs().panel_view(panel_handle(panel), cx)
        }
        let docks = docks::area(window, cx);
        docks.update(cx, |docks, cx| {
            docks.set_center(tabs(viewport.clone(), cx), window, cx);
            let below = tabs(assets, cx).panel_view(panel_handle(console), cx);
            let below = below.panel_view(panel_handle(film), cx);
            let sides = [
                (DockPlacement::Left, tabs(scene.clone(), cx), 250.),
                (DockPlacement::Right, tabs(inspector, cx), 360.),
                (DockPlacement::Bottom, below, 220.),
            ];
            for (at, layout, size) in sides {
                docks.set_dock(at, layout, window, cx);
                docks.set_dock_size(at, px(size), window, cx);
            }
        });
        Self {
            shell,
            model,
            docks,
            scene,
            viewport,
            texts: Vec::new(),
            palette: cx.new(|cx| CommandState::new(window, cx)),
            home,
        }
    }

    /// The scene's name, with a dot when it differs from its file, and the project's.
    fn title(&self, cx: &App) -> String {
        let model = self.model.read(cx);
        let mark = if model.known.unsaved() { "• " } else { "" };
        let project = project::name(&model.project);
        format!("{mark}{} – {project}", self.file_name(cx))
    }

    fn file_name(&self, cx: &App) -> String {
        let scene = self.model.read(cx).scene().and_then(Path::file_name);
        scene.map_or("Untitled scene".into(), |name| {
            name.to_string_lossy().into_owned()
        })
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let known = &self.model.read(cx).known;
        match act.row().run {
            Run::Command(command) => {
                if let Some(command) = command(known) {
                    self.model.update(cx, |model, cx| model.tell(command, cx));
                    if act == Act::Play {
                        // Who starts the game wants to play it. A text may be in front of the view.
                        let view = PanelId::from(self.viewport.entity_id());
                        (self.docks).update(cx, |docks, cx| docks.select_panel(view, window, cx));
                        self.viewport.focus_handle(cx).focus(window, cx);
                    }
                }
            }
            Run::Editor(allows) if allows(known) => self.do_here(act, window, cx),
            Run::Editor(_) => {}
        }
    }

    /// The table's `Run::Editor` rows.
    fn do_here(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::New => self.guard(After::New, window, cx),
            Act::Open => self.guard(After::Open, window, cx),
            Act::Quit => self.guard(After::Quit, window, cx),
            Act::OpenProject => choose_directory(
                "Open Project",
                window,
                cx,
                |editor: &mut Self, project, window, cx| {
                    editor.guard(After::OpenProject(project), window, cx);
                },
            ),
            Act::CloseProject => self.guard(After::CloseProject, window, cx),
            Act::Save => self.save(None, window, cx),
            Act::SaveAs => self.save_as(None, window, cx),
            Act::External => match self.texts.last() {
                Some(text) => {
                    let place = text.read(cx).spot(cx);
                    (self.model).update(cx, |model, cx| model.open_external(&place, cx));
                }
                None => warn("Open a script or another text first.", window, cx),
            },
            Act::Duplicate => self.model.update(cx, |model, cx| model.duplicate(cx)),
            Act::Rename => self.scene.update(cx, |scene, cx| scene.rename(window, cx)),
            Act::Pack => {
                let ids = self.model.read(cx).known.selected_roots();
                self.new_file(
                    ("scenes", "piece", ".bsn"),
                    move |file| Command::Pack { ids, file },
                    window,
                    cx,
                );
            }
            Act::SavePose => {
                if let Some(id) = self.model.read(cx).known.posed() {
                    self.new_file(
                        ("poses", "pose", ".pose.json"),
                        move |file| Command::SavePose { id, file },
                        window,
                        cx,
                    );
                }
            }
            Act::Palette => self.find_action(window, cx),
            Act::Left | Act::Below | Act::Right => {
                for (_, at) in SIDES.iter().filter(|(side, _)| *side == act) {
                    self.docks
                        .update(cx, |docks, cx| docks.toggle_dock(*at, window, cx));
                }
            }
            Act::Controls => report(Modals::open(window, cx, |dialog, _, _| {
                (dialog.title("Controls of the View")).content(|_, _, cx| viewport::controls(cx))
            })),
            // Theirs are commands.
            Act::Undo
            | Act::Redo
            | Act::Swing
            | Act::Delete
            | Act::Focus
            | Act::Select
            | Act::Move
            | Act::Rotate
            | Act::Scale
            | Act::Sculpt
            | Act::Pose
            | Act::PutDown
            | Act::Join
            | Act::Through
            | Act::Narrower
            | Act::Wider
            | Act::Play
            | Act::Pause
            | Act::Step
            | Act::Stop => {}
        }
    }

    /// Shows a text in its tab, at a place.
    fn show_text(&mut self, place: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        let open = |text: &&Entity<Text>| text.read(cx).file == place.file;
        let text = match self.texts.iter().find(open).cloned() {
            Some(text) => text,
            None => match Text::open(self.model.clone(), &place.file, window, cx) {
                Ok(text) => {
                    cx.subscribe_in(&text, window, |editor, text, event, window, cx| {
                        let Some(at) = editor.texts.iter().position(|open| open == text) else {
                            return;
                        };
                        match event {
                            TextEvent::Used => editor.texts[at..].rotate_left(1),
                            // Closed already. It comes back until the person has said what to do.
                            TextEvent::Closed if text.read(cx).unsaved(cx) => {
                                editor.dock(text, window, cx);
                                editor.guard(After::CloseText(text.clone()), window, cx);
                            }
                            TextEvent::Closed => drop(editor.texts.remove(at)),
                        }
                    })
                    .detach();
                    text
                }
                Err(why) => return warn(&why, window, cx),
            },
        };
        self.dock(&text, window, cx);
        text.update(cx, |text, cx| text.go(place, window, cx));
    }

    /// Puts a text's tab in front: where it is, else with the other texts, else beside the view, so that the game is seen
    /// while its scripts change.
    fn dock(&mut self, text: &Entity<Text>, window: &mut Window, cx: &mut Context<Self>) {
        let (id, view) = (
            PanelId::from(text.entity_id()),
            PanelId::from(self.viewport.entity_id()),
        );
        let others: Vec<_> = (self.texts.iter())
            .map(|text| PanelId::from(text.entity_id()))
            .filter(|other| *other != id)
            .collect();
        if others.len() == self.texts.len() {
            self.texts.push(text.clone());
        }
        self.docks.update(cx, |docks, cx| {
            let group = |docks: &DockArea, panel| {
                [
                    DockPlacement::Center,
                    DockPlacement::Left,
                    DockPlacement::Right,
                    DockPlacement::Bottom,
                ]
                .into_iter()
                .find_map(|at| docks.layout(at)?.find_panel_node(panel))
            };
            if docks.panel(id).is_some() {
                return docks.select_panel(id, window, cx);
            }
            let handle = panel_handle(text.clone());
            docks.add_panel_view(handle, DockPlacement::Center, None, window, cx);
            let beside = others.iter().rev().find_map(|other| group(docks, *other));
            let target = match (beside, group(docks, view)) {
                (Some(node), _) => InsertTarget::Tabs {
                    node,
                    ix: None,
                    activate: true,
                },
                (None, Some(node)) => InsertTarget::Split {
                    node,
                    placement: Placement::Right,
                    size: None,
                },
                (None, None) => return,
            };
            docks.move_panel(id, target, window, cx);
        });
    }

    /// What would be lost: texts, and whether the scene.
    fn at_stake(&self, after: &After, cx: &App) -> (Vec<Entity<Text>>, bool) {
        let scene = self.model.read(cx).known.unsaved();
        let texts = |lost: &[Entity<Text>]| {
            let unsaved = lost.iter().filter(|text| text.read(cx).unsaved(cx));
            unsaved.cloned().collect()
        };
        match after {
            After::CloseText(text) => (texts(std::slice::from_ref(text)), false),
            After::New | After::Open | After::OpenScene(_) => (Vec::new(), scene),
            After::OpenProject(_) | After::CloseProject | After::Quit => {
                (texts(&self.texts), scene)
            }
        }
    }

    /// Does it at once, or asks first when it would lose changes.
    pub fn guard(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        let (texts, scene) = self.at_stake(&after, cx);
        let names: Vec<_> = (texts.iter().map(|text| text.read(cx).name()))
            .chain(scene.then(|| self.file_name(cx)))
            .collect();
        if names.is_empty() {
            return self.go_on(after, window, cx);
        }
        let (editor, name) = (cx.entity(), names.join(", "));
        let opened = Modals::open(window, cx, move |dialog, _, _| {
            let answer =
                |id: &'static str,
                 label: &'static str,
                 variant,
                 then: fn(&mut Self, After, &mut Window, &mut Context<Self>)| {
                    let (editor, after) = (editor.clone(), after.clone());
                    Button::new(id)
                        .label(label)
                        .variant(variant)
                        .on_click(move |_, window, cx| {
                            report(Modals::close(window, cx));
                            let after = after.clone();
                            editor.update(cx, |editor, cx| then(editor, after, window, cx));
                        })
                };
            dialog
                .alert()
                .title(format!("Save the changes to {name}?"))
                .description("They are lost if you don't.")
                .footer(answer(
                    "cancel",
                    "Cancel",
                    ButtonVariant::Ghost,
                    |_, _, _, _| {},
                ))
                .footer(answer(
                    "discard",
                    "Don't Save",
                    ButtonVariant::Secondary,
                    Self::go_on,
                ))
                .footer(answer(
                    "save",
                    "Save",
                    ButtonVariant::Primary,
                    Self::save_all,
                ))
        });
        report(opened);
    }

    /// Saves what is at stake, and goes on if that worked.
    fn save_all(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        let (texts, scene) = self.at_stake(&after, cx);
        for text in texts {
            if !text.update(cx, |text, cx| text.save(window, cx)) {
                return self.dock(&text, window, cx);
            }
        }
        match scene {
            true => self.save(Some(after), window, cx),
            false => self.go_on(after, window, cx),
        }
    }

    fn go_on(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            After::CloseText(text) => {
                self.texts.retain(|open| *open != text);
                (self.docks).update(cx, |docks, cx| docks.remove_panel(text, window, cx));
            }
            After::New => self
                .model
                .update(cx, |model, cx| model.tell(Command::NewScene {}, cx)),
            After::Open => self.open_scene(window, cx),
            After::OpenScene(path) => {
                let open = Command::Open { path };
                self.model.update(cx, |model, cx| model.tell(open, cx));
            }
            After::OpenProject(project) => {
                (self.shell).update(cx, |shell, cx| shell.start(project, None, window, cx))
            }
            After::CloseProject => self.shell.update(cx, |shell, cx| shell.close(cx)),
            After::Quit => {
                self.shell.update(cx, |shell, cx| shell.close(cx));
                cx.quit();
            }
        }
    }

    /// Opens a scene that was chosen by its file.
    fn open_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        // The same row that the menu asks.
        if Act::Open.row().possible(&self.model.read(cx).known) {
            self.guard(After::OpenScene(path.into()), window, cx);
        } else {
            warn("Stop the game before you open another scene.", window, cx);
        }
    }

    /// Nothing went wrong: what was asked for is done in another file, one click away.
    fn explain(&self, scene: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (editor, path) = (cx.entity(), self.model.read(cx).project.join(scene));
        let toast = Toast::new("Part of another scene")
            .description(format!(
                "Delete or move it in {scene}. Here, Visibility can hide it."
            ))
            .status(Status::Info)
            .action("Open Scene", move |window, cx| {
                editor.update(cx, |editor, cx| editor.open_file(&path, window, cx));
            });
        report(Toasts::show(window, cx, toast).map(drop));
    }

    fn open_scene(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open Scene".into()),
        };
        let chosen = cx.prompt_for_paths_filtered(options, scene_files());
        cx.spawn_in(window, async move |editor, cx| {
            let chosen = chosen.await;
            editor.update_in(cx, |editor, window, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        editor
                            .model
                            .update(cx, |model, cx| model.tell(Command::Open { path }, cx));
                    }
                }
                Ok(Err(error)) => warn(&format!("No file dialog: {error}"), window, cx),
                // Cancelled.
                Ok(Ok(None)) | Err(_) => {}
            })
        })
        .detach();
    }

    /// Saves to the scene's file, or to one the person chooses when it has none.
    fn save(&mut self, after: Option<After>, window: &mut Window, cx: &mut Context<Self>) {
        match self.model.read(cx).scene() {
            Some(_) => self.save_to(None, after, window, cx),
            None => self.save_as(after, window, cx),
        }
    }

    /// Asks for a file of the project that is to be made, in a folder, with a name to begin with and its ending, and for the
    /// command that makes it.
    fn new_file(
        &mut self,
        (folder, name, ending): (&str, &str, &'static str),
        make: impl FnOnce(String) -> Command + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.model.read(cx).project.clone();
        // The dialog begins only in one that is there.
        let folder = project.join(folder);
        let folder = if folder.is_dir() {
            folder
        } else {
            project.clone()
        };
        let name = format!("{name}{ending}");
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |editor, cx| {
            let chosen = chosen.await;
            editor.update_in(cx, |editor, window, cx| match chosen {
                Ok(Ok(Some(path))) => match staging::within(&project, &path, ending) {
                    Ok(file) => (editor.model).update(cx, |model, cx| model.tell(make(file), cx)),
                    Err(why) => warn(&why, window, cx),
                },
                Ok(Err(error)) => warn(&format!("No file dialog: {error}"), window, cx),
                // Cancelled.
                Ok(Ok(None)) | Err(_) => {}
            })
        })
        .detach();
    }

    fn save_as(&mut self, after: Option<After>, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let scene = model.scene();
        let directory = match scene.and_then(Path::parent) {
            Some(parent) => parent.to_path_buf(),
            None => project::scenes(&model.project),
        };
        let name = match scene {
            Some(_) => self.file_name(cx),
            None => format!("scene.{SCENE_FILE}"),
        };
        let chosen = cx.prompt_for_new_path_filtered(&directory, Some(&name), scene_files());
        cx.spawn_in(window, async move |editor, cx| {
            let chosen = chosen.await;
            editor.update_in(cx, |editor, window, cx| match chosen {
                Ok(Ok(Some(path))) => {
                    let named = match path.extension() {
                        Some(_) => path,
                        None => path.with_extension(SCENE_FILE),
                    };
                    editor.save_to(Some(named), after, window, cx);
                }
                Ok(Err(error)) => warn(&format!("No file dialog: {error}"), window, cx),
                // Cancelled.
                Ok(Ok(None)) | Err(_) => {}
            })
        })
        .detach();
    }

    /// Saves, and goes on with `after` once the file is written. If it fails, nothing is lost and the engine says why.
    fn save_to(
        &mut self,
        path: Option<PathBuf>,
        after: Option<After>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = self
            .model
            .update(cx, |model, cx| model.ask(Command::Save { path }, cx));
        cx.spawn_in(window, async move |editor, cx| {
            if saved.await.is_some()
                && let Some(after) = after
            {
                editor
                    .update_in(cx, |editor, window, cx| editor.go_on(after, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn find_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (model, palette, home) = (self.model.clone(), self.palette.clone(), self.home.clone());
        palette.update(cx, |palette, cx| palette.set_query("", window, cx));
        let opened = Modals::open(window, cx, move |dialog, _, cx| {
            let known = &model.read(cx).known;
            let items = (ACTIONS.iter())
                .filter(|row| row.act != Act::Palette && row.possible(known))
                .map(|row| {
                    CommandItem::new()
                        .label(row.title)
                        .keywords([format!("{:?}", row.menu)])
                        .action(Box::new(Do(row.act)))
                        .child(palette_row(row))
                });
            let list = Palette::new(&palette)
                .bordered(false)
                .placeholder("Find an action")
                .action_context(home.clone())
                .items(items.collect::<Vec<_>>());
            dialog.close_button(false).content(move |_, _, _| list)
        });
        report(opened);
        self.palette
            .clone()
            .update(cx, |palette, cx| palette.focus(window, cx));
    }

    fn menu_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let known = &self.model.read(cx).known;
        let menus = MENUS.map(|menu| {
            let name = format!("{menu:?}");
            let items = ACTIONS
                .iter()
                .filter(|row| row.menu == menu)
                .flat_map(|row| {
                    let line = row.starts_group.then(MenuItem::separator);
                    line.into_iter().chain([action_item(row, known)])
                });
            DropdownMenu::new(SharedString::from(name.clone()))
                .action_context(self.home.clone())
                .trigger(
                    Button::new(SharedString::from(format!("{name}-button")))
                        .label(name)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Small),
                )
                .items(items.collect::<Vec<_>>())
        });
        let sides = SIDES.map(|(act, at)| {
            let (row, home) = (act.row(), self.home.clone());
            let tone = match self.docks.read(cx).is_dock_open(at) {
                true => Tone::Text,
                false => Tone::Quiet,
            };
            let button = Button::new(row.title)
                .icon(glyph(row.icon, tone, cx))
                .accessibility_label(row.title)
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .on_click(move |_, window, cx| home.dispatch_action(&Do(act), window, cx));
            let tip = format!("Show or hide: {}", row.title);
            Tooltip::new(SharedString::from(format!("{}-tip", row.title)), tip).trigger(button)
        });
        div()
            .relative()
            .flex()
            .items_center()
            .size_full()
            .child(div().mx(GAP).child(mark(ICON, cx)))
            .children(menus)
            .child(div().flex_1())
            .children(sides)
            // Apart from the window's own buttons.
            .child(div().w(GAP * 2.))
            // In the middle, whatever the menus take.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(Tone::Quiet.of(cx))
                    .child(self.title(cx)),
            )
    }
}

/// Asks the person for a directory, and goes on with it.
pub fn choose_directory<T: 'static>(
    prompt: &'static str,
    window: &mut Window,
    cx: &mut Context<T>,
    then: fn(&mut T, PathBuf, &mut Window, &mut Context<T>),
) {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(prompt.into()),
    });
    cx.spawn_in(window, async move |view, cx| {
        let chosen = chosen.await;
        view.update_in(cx, |view, window, cx| match chosen {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    then(view, path, window, cx);
                }
            }
            Ok(Err(error)) => warn(&format!("No file dialog: {error}"), window, cx),
            // Cancelled.
            Ok(Ok(None)) | Err(_) => {}
        })
    })
    .detach();
}

/// The window's frame around a title bar and the content, whoever draws the bar.
pub fn frame(bar: impl IntoElement, content: impl IntoElement, window: &Window) -> Scaffold {
    let chrome = WindowChrome::Client;
    let scaffold = Scaffold::new("window").window_chrome(chrome).fixed();
    match chrome.draws_bar(window) {
        true => scaffold.title_bar_child(bar).child(content),
        false => scaffold.child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().h(BAR).flex_none().child(bar))
                .child(div().flex_1().min_h_0().child(content)),
        ),
    }
}

fn scene_files() -> Vec<PathFilter> {
    vec![PathFilter::new("Scenes").extensions([SCENE_FILE])]
}

pub fn warn(why: &str, window: &mut Window, cx: &mut App) {
    let toast = Toast::new("That did not work")
        .description(why.to_string())
        .status(Status::Warning);
    report(Toasts::show(window, cx, toast).map(drop));
}

/// Overlays fail only in a window without `Root`, which ours has.
pub fn report(result: Result<(), parallax::widgets::Error>) {
    if let Err(error) = result {
        log::error!("{error}");
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = self.menu_bar(cx);
        let docks = div().size_full().child(self.docks.clone());
        // Around the title bar too: its menus take the focus, and the keys must still be heard.
        div()
            .id("editor")
            .size_full()
            .key_context("Editor")
            .track_focus(&self.home)
            .on_action(cx.listener(|editor, Do(act), window, cx| {
                // Only the palette's come from a dialog. It has to go first: the action may open another, or move the focus.
                report(Modals::close_all(window, cx));
                editor.act(*act, window, cx);
            }))
            .child(frame(bar, docks, window))
    }
}
