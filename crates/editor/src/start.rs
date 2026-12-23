//! The start screen: the projects that were open lately, another one from the disk, or a new one.

use std::{
    env,
    path::{Path, PathBuf},
};

use locus_project::{Language, RUST, TYPESCRIPT};
use parallax::{
    icons::icon,
    prelude::*,
    widgets::{
        ControlSize, ScrollView,
        text_field::{TextField, TextFieldEvent},
    },
};

use crate::{
    editor::{choose_directory, frame, warn},
    project::{self, Entry},
    shell::Shell,
};

/// What the first script of a new project can be written in.
const LANGUAGES: [(&str, &Language); 2] = [("TypeScript", &TYPESCRIPT), ("Rust", &RUST)];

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

    fn row(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.theme().colors;
        let (open, forgotten) = (entry.project.clone(), entry.project.clone());
        div()
            .id(("project", index))
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded(px(8.))
            .hover(|style| style.bg(colors.accent.opacity(0.6)))
            // It may be on a disk that is not there now.
            .when(!entry.project.is_dir(), |this| this.opacity(0.45))
            .child(icon("folder").size(px(18.)).color(colors.muted_foreground))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(project::name(&entry.project)))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(colors.muted_foreground)
                            .child(entry.project.display().to_string()),
                    ),
            )
            .child(
                Button::new(("forget", index))
                    .icon(icon("x").size(px(14.)))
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
                    })),
            )
            .on_click(cx.listener(move |start, _, window, cx| {
                start.start(open.clone(), window, cx);
            }))
    }
}

impl Render for Start {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.shell.read(cx).recent.entries.clone();
        let colors = cx.theme().colors;
        let head = |text: &'static str| {
            div()
                .text_sm()
                .text_color(colors.muted_foreground)
                .child(text)
        };
        let rows: Vec<_> = (entries.iter().enumerate())
            .map(|(index, entry)| self.row(index, entry, cx))
            .collect();
        let recent = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(head("Recent projects"))
            .child(match rows.is_empty() {
                true => div()
                    .text_sm()
                    .child("The projects you open are listed here.")
                    .into_any_element(),
                false => ScrollView::new("projects")
                    .flex_1()
                    .min_h_0()
                    .child(div().flex().flex_col().gap_1().children(rows))
                    .into_any_element(),
            });
        let place = match self.wanted(cx) {
            Some(project) => project.display().to_string(),
            None => self.within.display().to_string(),
        };
        let languages = LANGUAGES.iter().enumerate().map(|(index, (name, _))| {
            Button::new(*name)
                .label(*name)
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .toggled(index == self.language)
                .on_click(cx.listener(move |start, _, _, cx| {
                    start.language = index;
                    cx.notify();
                }))
        });
        let languages: Vec<_> = languages.collect();
        let new = div()
            .w(px(320.))
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .child(head("New project"))
            .child(self.name.clone())
            .child(div().flex().gap_1().children(languages))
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
                            .text_color(colors.muted_foreground)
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
            .child(div().h(px(16.)))
            .child(head("On this computer"))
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
        let content = div().size_full().flex().justify_center().p_8().child(
            div()
                .w_full()
                .max_w(px(900.))
                .flex()
                .gap_8()
                .child(recent)
                .child(new),
        );
        let title = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_sm();
        frame(title.child("locus3d"), content, window)
    }
}
