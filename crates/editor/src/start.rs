//! The start screen: the projects that were open lately, another one from the disk, or a new one.

use std::{
    env,
    path::{Path, PathBuf},
};

use locus_project::{Language, RUST, TYPESCRIPT};
use parallax::{
    gpui::{FontWeight, transparent_black},
    icons::icon,
    prelude::*,
    widgets::{
        ControlSize, ScrollView,
        list::{List, ListPart, ListRow, ListSection, Separators},
        segmented::{SegmentItem, SegmentedControl},
        text_field::{TextField, TextFieldEvent},
    },
};

use crate::{
    editor::{choose_directory, frame, warn},
    look::{CARD, FIELD, GAP, ICON, MARK, PAGE, SMALL_ICON, Tone, WORDS, glyph, mark},
    project::{self, Entry},
    shell::Shell,
};

/// What the first script of a new project can be written in.
const LANGUAGES: [(&str, &Language); 2] = [("TypeScript", &TYPESCRIPT), ("Rust", &RUST)];

/// For who has no project yet.
const FIRST: [(&str, Tone, &str, &str); 3] = [
    (
        "folder-plus",
        Tone::Model,
        "Create a project",
        "Give it a name on the right. It begins with a small scene and a player that runs and jumps.",
    ),
    (
        "play",
        Tone::Accent,
        "Play it",
        "F5 starts the game in the view, F8 stops it and puts everything back.",
    ),
    (
        "file-code",
        Tone::Script,
        "Change it while it runs",
        "Open a script from the assets. What you save is in the game at once.",
    ),
];

pub struct Start {
    shell: Entity<Shell>,
    name: Entity<TextField>,
    /// Where a new project's directory is made.
    within: PathBuf,
    /// Of `LANGUAGES`.
    language: usize,
    /// A new project is on its way.
    making: bool,
}

impl Start {
    pub fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.set_window_title("locus3d");
        cx.observe(&shell, |_, _, cx| cx.notify()).detach();
        let name = cx.new(|cx| {
            TextField::new("project-name", cx)
                .label("Name of the new project")
                .placeholder("Name")
        });
        cx.subscribe_in(&name, window, |start, _, event, window, cx| match event {
            TextFieldEvent::Submit => start.create(window, cx),
            TextFieldEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        name.update(cx, |name, cx| name.focus(window, cx));
        // Projects tend to lie side by side.
        let beside = shell.read(cx).recent.entries.first();
        let within = beside
            .and_then(|entry| entry.project.parent())
            .filter(|within| within.is_dir())
            .map(Path::to_path_buf);
        Self {
            shell,
            name,
            within: within.or_else(env::home_dir).unwrap_or_default(),
            language: 0,
            making: false,
        }
    }

    fn start(&self, project: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !project.is_dir() {
            return warn(&format!("{} is not there.", project.display()), window, cx);
        }
        self.shell
            .update(cx, |shell, cx| shell.start(project, None, window, cx));
    }

    /// The directory the new project gets, once it has a name.
    fn wanted(&self, cx: &App) -> Option<PathBuf> {
        let name = self.name.read(cx).text().trim().to_string();
        let plain = !name.is_empty() && !name.starts_with('.') && !name.contains('/');
        plain.then(|| self.within.join(name))
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.wanted(cx).filter(|_| !self.making) else {
            return;
        };
        self.making = true;
        cx.notify();
        let (_, language) = LANGUAGES[self.language];
        let (directory, engine) = (project.clone(), self.shell.read(cx).binary.clone());
        // The engine runs for a moment, to write the typings.
        let made = (cx.background_executor())
            .spawn(async move { locus_project::create(&directory, language, &engine) });
        cx.spawn_in(window, async move |start, cx| {
            let made = made.await;
            start.update_in(cx, |start, window, cx| {
                start.making = false;
                cx.notify();
                match made {
                    Ok(()) => start.start(project, window, cx),
                    Err(error) => warn(&error.to_string(), window, cx),
                }
            })
        })
        .detach();
    }

    fn row(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> ListRow {
        let (open, forgotten) = (entry.project.clone(), entry.project.clone());
        let forget = Button::new(("forget", index))
            .icon(icon("x").size(SMALL_ICON))
            .accessibility_label("Take off this list")
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Small)
            .on_click(cx.listener(move |start, _, window, cx| {
                cx.stop_propagation();
                let forget = |shell: &mut Shell, cx: &mut Context<Shell>| {
                    cx.notify();
                    shell.recent.forget(&forgotten)
                };
                if let Err(error) = start.shell.update(cx, forget) {
                    warn(&format!("The list was not saved: {error}"), window, cx);
                }
            }));
        ListRow::new(("project", index))
            .leading(icon("folder").size(ICON * 1.25).color(Tone::Quiet.of(cx)))
            .title(project::name(&entry.project))
            .subtitle(entry.project.display().to_string())
            .part(ListPart::Row, {
                let raised = Tone::Raised.of(cx);
                move |style| style.bg(raised).rounded(FIELD)
            })
            .part(ListPart::Subtitle, |style| style.truncate())
            .trailing(forget)
            // It may be on a disk that is not there now.
            .when(!entry.project.is_dir(), |row| row.opacity(0.45))
            .on_click(cx.listener(move |start, _, window, cx| {
                start.start(open.clone(), window, cx);
            }))
    }
}

impl Render for Start {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.shell.read(cx).recent.entries.clone();
        let (quiet, panel) = (Tone::Quiet.of(cx), Tone::Panel.of(cx));
        let head = |text: &'static str| div().text_sm().text_color(quiet).child(text);
        let card = || {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_5()
                .rounded(CARD)
                .bg(panel)
        };
        let rows: Vec<_> = (entries.iter().enumerate())
            .map(|(index, entry)| self.row(index, entry, cx))
            .collect();
        let left = card().flex_1().min_w_0().map(|this| match rows.is_empty() {
            true => this.child(head("What to do first")).children(FIRST.map(
                |(image, tone, title, about)| {
                    div()
                        .flex()
                        .gap_3()
                        .py_1()
                        .child(div().pt_0p5().child(glyph(image, tone, cx)))
                        .child(
                            (div().flex_1().min_w_0())
                                .child(title)
                                .child(div().text_sm().text_color(quiet).child(about)),
                        )
                },
            )),
            false => this.child(head("Recent projects")).child(
                ScrollView::new("projects").flex_1().min_h_0().child(
                    List::new("projects-list")
                        .accessibility_label("Recent projects")
                        .separators(Separators::None)
                        .part(ListPart::Section, |style| style.bg(transparent_black()))
                        .section(ListSection::new("recent").rows(rows)),
                ),
            ),
        });
        let place = match self.wanted(cx) {
            Some(project) => project.display().to_string(),
            None => self.within.display().to_string(),
        };
        let start = cx.entity();
        let languages = SegmentedControl::new("language")
            .accessibility_label("Language of the first script")
            .segments(LANGUAGES.map(|(name, _)| SegmentItem::new(name)))
            .selected(self.language)
            .on_change(move |index, _, cx| {
                start.update(cx, |start, cx| {
                    start.language = index;
                    cx.notify();
                });
            });
        let new = card()
            .w(WORDS * 1.25)
            .flex_none()
            .child(head("New project"))
            .child(self.name.clone())
            .child(languages)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(quiet)
                            .child(place),
                    )
                    .child(
                        Button::new("within")
                            .label("Change…")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|_, _, window, cx| {
                                choose_directory(
                                    "Make it in",
                                    window,
                                    cx,
                                    |start, within, _, cx| {
                                        start.within = within;
                                        cx.notify();
                                    },
                                );
                            })),
                    ),
            )
            .child(
                Button::new("create")
                    .label(if self.making { "Creating…" } else { "Create" })
                    .disabled(self.making || self.wanted(cx).is_none())
                    .on_click(cx.listener(|start, _, window, cx| start.create(window, cx))),
            )
            .child(div().h_px().bg(Tone::Line.of(cx)))
            .child(
                Button::new("open")
                    .label("Open Project…")
                    .variant(ButtonVariant::Secondary)
                    .on_click(cx.listener(|_, _, window, cx| {
                        choose_directory(
                            "Open Project",
                            window,
                            cx,
                            |start, project, window, cx| {
                                start.start(project, window, cx);
                            },
                        );
                    })),
            );
        let name = div()
            .flex()
            .items_center()
            .gap_4()
            .child(mark(MARK, cx))
            .child(
                div()
                    .child((div().text_2xl().font_weight(FontWeight::SEMIBOLD)).child("locus3d"))
                    .child(head("Make 3D games, by hand, by script or with an agent")),
            );
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_8()
            .p_8()
            .child(div().w_full().max_w(PAGE).child(name))
            .child(
                (div().w_full().max_w(PAGE).max_h(PAGE * 0.5).min_h_0())
                    .flex()
                    .gap(GAP)
                    .child(left)
                    .child(new),
            );
        let title = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(quiet);
        frame(title.child("Projects"), content, window)
    }
}
