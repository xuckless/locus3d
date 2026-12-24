//! A script or another text of the project in a tab of the docks. The code editor is Parallax's; here is what ties a text to
//! its file and to the engine.

use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use locus_protocol::ScriptError;
use parallax::{
    gpui::{Action, relative},
    icons::icon,
    prelude::*,
    widgets::{ContextMenu, ControlSize, MenuItem},
};
use parallax_code_editor::{
    editor_view::{self, EditorState, InputEditsEvent, InputEvent, RopeExt},
    input::{Diagnostic, DiagnosticSeverity, Position, TabSize},
};
use parallax_dock_panels::{BasePanel, Panel, PanelEvent};

use crate::{
    actions::{Act, Do},
    files,
    kept::Kept,
    model::{Model, Refused},
    source::Spot,
    typings::Typings,
};

/// How long after one look at the file comes the next.
const LOOK: Duration = Duration::from_secs(1);
/// A file with more bytes is data, and too much for a text editor that is read back every second.
const MOST: u64 = 2 << 20;

/// How a kind of text is coloured, by its extensions, and how many spaces a tab is. Others are plain.
const LANGUAGES: [(&[&str], &str, usize); 5] = [
    (&["ts"], "typescript", 2),
    (&["js"], "javascript", 2),
    (&["rs"], "rust", 4),
    (&["json", "jsonl"], "json", 2),
    (&["toml"], "toml", 2),
];
/// Those that the project's typings are for.
const TYPED: [&str; 2] = ["typescript", "javascript"];

pub enum TextEvent {
    /// The person is in it now.
    Used,
    /// Its tab was closed. Parallax asks nobody before (PARALLAX.md).
    Closed,
}

pub struct Text {
    model: Entity<Model>,
    /// From the project's directory.
    pub file: PathBuf,
    /// The tab's, which hands the keyboard on to the text. Were it the text's own, the docks and the text would both draw
    /// it, and its keys would now and then find the docks (PARALLAX.md).
    focus: FocusHandle,
    state: Entity<EditorState>,
    kept: Kept,
    /// What the engine says is wrong, and where that is in the text by now.
    error: Option<(ScriptError, Range<usize>)>,
}

impl EventEmitter<TextEvent> for Text {}
impl EventEmitter<PanelEvent> for Text {}

impl Text {
    /// Opens a file of the project, or tells why it can't be shown.
    pub fn open(
        model: Entity<Model>,
        file: &Path,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, String> {
        let path = model.read(cx).project.join(file);
        let read = || {
            if fs::metadata(&path)?.len() > MOST {
                return Err(std::io::Error::other("it is too large to edit here"));
            }
            fs::read_to_string(&path)
        };
        let text = read().map_err(|error| format!("{}: {error}", file.display()))?;
        let file = file.to_path_buf();
        Ok(cx.new(|cx| Self::new(model, file, text, window, cx)))
    }

    fn new(
        model: Entity<Model>,
        file: PathBuf,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let extension = file.extension().unwrap_or_default().to_string_lossy();
        let (_, language, tab_size) = (LANGUAGES.into_iter())
            .find(|(extensions, ..)| extensions.contains(&&*extension))
            .unwrap_or((&[], "text", 4));
        let typings = TYPED
            .contains(&language)
            .then(|| Rc::new(Typings::new(&model.read(cx).project)));
        let state = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(language)
                .tab_size(TabSize {
                    tab_size,
                    hard_tabs: false,
                })
                .soft_wrap(false)
                .default_value(text.clone());
            if let Some(typings) = typings {
                let lsp = state.lsp_mut();
                lsp.completion_provider = Some(typings.clone());
                lsp.hover_provider = Some(typings);
            }
            state
        });
        cx.subscribe(&state, |_, _, event, cx| match event {
            InputEvent::Focus => cx.emit(TextEvent::Used),
            // The tab's mark.
            InputEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        cx.subscribe(&state, |text, _, event: &InputEditsEvent, cx| {
            if let Some((_, at)) = &mut text.error {
                for (edit, _) in event.edits() {
                    let move_along = |place: &mut usize| {
                        if *place >= edit.old_end_byte {
                            *place = *place - edit.old_end_byte + edit.new_end_byte;
                        } else {
                            *place = (*place).min(edit.start_byte);
                        }
                    };
                    move_along(&mut at.start);
                    move_along(&mut at.end);
                }
            }
            // An edit takes the marks away.
            text.mark(cx);
        })
        .detach();
        cx.observe(&model, |text, _, cx| text.hear(cx)).detach();
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, |text, window, cx| {
            text.state.focus_handle(cx).focus(window, cx);
        })
        .detach();
        cx.spawn_in(window, async move |text, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                if (text.update_in(cx, |text, window, cx| text.look(window, cx))).is_err() {
                    return;
                }
            }
        })
        .detach();
        let mut opened = Self {
            model,
            file,
            focus,
            state,
            kept: Kept::new(text),
            error: None,
        };
        opened.hear(cx);
        opened
    }

    pub fn name(&self) -> String {
        let name = self.file.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    /// A file or folder of the project has another name now. This text may be there.
    pub fn renamed(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        if let Ok(rest) = self.file.strip_prefix(from) {
            // Joining nothing would end the path with a slash.
            self.file = match rest.as_os_str().is_empty() {
                true => to.into(),
                false => to.join(rest),
            };
            cx.notify();
        }
    }

    pub fn unsaved(&self, cx: &App) -> bool {
        self.kept.unsaved(&self.state.read(cx).value())
    }

    /// Where the person is in it.
    pub fn spot(&self, cx: &App) -> Spot {
        let at = self.state.read(cx).cursor_position();
        Spot {
            file: self.file.clone(),
            line: Some(at.line + 1),
            column: Some(at.character + 1),
        }
    }

    /// Goes to a line and column, or stays where it was if none is given, and takes the keyboard.
    pub fn go(&self, place: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| match place.line {
            Some(line) => {
                let column = place.column.unwrap_or(1);
                let place = Position::new(line.saturating_sub(1), column.saturating_sub(1));
                state.set_cursor_position(place, window, cx);
            }
            None => state.focus(window, cx),
        });
    }

    /// Looks at the file. Here and not in the background: what was read before a save must not be heard after it.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = match fs::read_to_string(self.path(cx)) {
            Ok(found) => Some(found),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            // It is there, and may be readable the next time.
            Err(_) => return,
        };
        let text = self.state.read(cx).value();
        let before = (self.kept.disputed(), self.kept.unsaved(&text));
        let new = self.kept.see(found, &text);
        if before != (self.kept.disputed(), self.kept.unsaved(&text)) {
            cx.notify();
        }
        if let Some(new) = new {
            self.become_text(new, window, cx);
        }
    }

    fn path(&self, cx: &App) -> PathBuf {
        self.model.read(cx).project.join(&self.file)
    }

    /// Takes over what somebody else wrote. The place stays, and undo brings the old text back.
    fn become_text(&mut self, new: String, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let (at, scroll) = (state.cursor_position(), state.scroll_offset());
            state.replace_all(new, window, cx);
            let at = state.text().position_to_offset(&at);
            state.set_selected_range(at..at, cx);
            state.set_scroll_offset(scroll, cx);
        });
        self.error = None;
        self.hear(cx);
        cx.notify();
    }

    /// Writes the text to its file. False, and the person knows why, if that can't be.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Somebody may have written since the last look.
        self.look(window, cx);
        let name = self.name();
        let text = self.state.read(cx).value().to_string();
        let failed = if self.kept.disputed() {
            Some(format!(
                "{name} was changed by somebody else too. Say above the text which one counts."
            ))
        } else if self.kept.unsaved(&text) {
            let written = files::write_whole(&self.path(cx), &text);
            written.err().map(|error| format!("{name}: {error}"))
        } else {
            None
        };
        let saved = failed.is_none();
        match failed {
            Some(why) => self
                .model
                .update(cx, |_, cx| cx.emit(Refused::Because(why))),
            None => self.kept.saved(text),
        }
        cx.notify();
        saved
    }

    /// Takes the engine's word on this script.
    fn hear(&mut self, cx: &mut Context<Self>) {
        let scripts = &self.model.read(cx).known.scripts;
        let error = (scripts.iter())
            .find(|script| Path::new(&script.file) == self.file)
            .and_then(|script| script.error.as_ref());
        if self.error.as_ref().map(|(error, _)| error) == error {
            return;
        }
        let text = self.state.read(cx).text();
        self.error = error.map(|error| {
            let at = |line, column| text.position_to_offset(&Position::new(line, column));
            let line = error.line.unwrap_or(1).saturating_sub(1);
            let end = text.line_end_offset((line as usize).min(text.lines_len().saturating_sub(1)));
            let start = at(line, error.column.unwrap_or(1).saturating_sub(1));
            let word = text.word_range(start).unwrap_or(start..start);
            // A line's end, where something is missing, can't be underlined.
            let place = match (word.is_empty(), start < end) {
                (false, true) => start..word.end,
                (true, true) => start..end,
                (_, false) => at(line, 0)..end,
            };
            (error.clone(), place)
        });
        self.mark(cx);
    }

    fn mark(&self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let found = self.error.as_ref().map(|(error, at)| {
                let place = |at| state.text().offset_to_position(at);
                Diagnostic::new(place(at.start)..place(at.end), error.text.clone())
                    .with_severity(DiagnosticSeverity::Error)
                    .with_source("engine")
            });
            if found.is_none() {
                // The words stay under a pointer that rests.
                state.clear_diagnostic_popover(cx);
            }
            if let Some(marks) = state.diagnostics_mut() {
                marks.clear();
                marks.extend(found);
            }
            cx.notify();
        });
    }

    /// Asks which one counts, when the text and its file have both changed.
    fn dispute(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        type Answer = fn(&mut Text, &mut Window, &mut Context<Text>);
        let answers: [(_, Answer); 2] = [
            ("Take the File's", |text, window, cx| {
                if let Some(theirs) = text.kept.settle() {
                    text.become_text(theirs, window, cx);
                }
            }),
            ("Keep Mine", |text, _, cx| {
                text.kept.settle();
                cx.notify();
            }),
        ];
        let answers = answers.map(|(label, answer)| {
            Button::new(label)
                .label(label)
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Small)
                .on_click(cx.listener(move |text, _, window, cx| answer(text, window, cx)))
        });
        let danger = cx.theme().colors.danger;
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .text_sm()
            .bg(danger.opacity(0.12))
            .child(icon("triangle-alert").size(px(14.)).color(danger))
            .child(
                (div().flex_1().min_w(px(160.)))
                    .child("Somebody else has changed this file, and you have changed the text."),
            )
            .children(answers)
    }
}

impl Focusable for Text {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BasePanel for Text {
    fn panel_name(&self) -> &'static str {
        "text"
    }

    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(TextEvent::Closed);
    }
}

impl Panel for Text {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mark = if self.unsaved(cx) { "• " } else { "" };
        format!("{mark}{}", self.name())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for Text {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu: [(_, Box<dyn Action>); 6] = [
            ("Undo", Box::new(editor_view::Undo)),
            ("Redo", Box::new(editor_view::Redo)),
            ("Cut", Box::new(editor_view::Cut)),
            ("Copy", Box::new(editor_view::Copy)),
            ("Paste", Box::new(editor_view::Paste)),
            ("Select All", Box::new(editor_view::SelectAll)),
        ];
        let menu = menu.map(|(title, action)| MenuItem::new(title).action(action));
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|text, Do(act), window, cx| match act {
                Act::Save => {
                    text.save(window, cx);
                }
                _ => cx.propagate(),
            }))
            .when(self.kept.disputed(), |this| this.child(self.dispute(cx)))
            .child(
                // In a grid, as a context menu takes no size, and only a grid's cell gives it one (PARALLAX.md).
                (div().flex_1().min_h_0().grid().grid_cols(1).grid_rows(1)).child(
                    ContextMenu::new("text-menu").items(menu).child(
                        editor_view::Editor::new(&self.state)
                            .h(relative(1.))
                            .appearance(false)
                            .bordered(false)
                            // Its own one is as large as the editor.
                            .context_menu(|menu, _, _| menu)
                            .aria_label(self.name()),
                    ),
                ),
            )
    }
}
