//! Models made from words or a picture, in the asset browser: the question what to make, and what is under way. Who makes
//! them is the engine's to know.

use std::path::{Path, PathBuf};

use locus_protocol::{Command, Made, MadeState};
use parallax::{
    prelude::*,
    widgets::{
        ControlSize, Modals,
        text_field::{TextField, TextFieldEvent},
    },
};

use crate::{
    editor::report,
    files,
    look::{SMALL_ICON, Tone},
    model::Model,
    project,
};
use parallax::icons::icon;

/// Asks for the words, and has the model made in this folder. An image's path counts from the project's directory.
pub fn ask(
    model: &Entity<Model>,
    folder: &Path,
    image: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) {
    let field = cx.new(|cx| {
        TextField::new("make-words", cx)
            .label("What it is")
            .placeholder("An old wooden crate with rusty corners")
    });
    let folder = match folder.starts_with(project::ASSETS) {
        true => folder.to_path_buf(),
        // The engine finds it nowhere else.
        false => Path::new(project::ASSETS).join("models"),
    };
    let make = {
        let (model, field, image) = (model.clone(), field.clone(), image.clone());
        move |cx: &mut App| {
            let text = field.read(cx).text().trim().to_string();
            if text.is_empty() && image.is_none() {
                return false;
            }
            model.update(cx, |model, cx| {
                let words = match (&image, text.is_empty()) {
                    (Some(image), true) => image
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    _ => text.clone(),
                };
                let name = files::new_model(&model.project.join(&folder), &words);
                let file = folder.join(name);
                let file = file.strip_prefix(project::ASSETS).expect("it is in it");
                let make = Command::MakeModel {
                    file: file.to_string_lossy().into_owned(),
                    text,
                    image: (image.as_ref()).map(|image| image.to_string_lossy().into_owned()),
                };
                model.tell(make, cx);
            });
            true
        }
    };
    let words = field.clone();
    // Enter is the field's own while it has the keyboard.
    let by_key = make.clone();
    let submitted = window.subscribe(&field, cx, move |_, event: &TextFieldEvent, window, cx| {
        if matches!(event, TextFieldEvent::Submit) && by_key(cx) {
            report(Modals::close(window, cx));
        }
    });
    submitted.detach();
    let opened = Modals::open(window, cx, move |dialog, _, _| {
        let from = match &image {
            Some(image) => format!(
                "From {}. Words may say what the picture does not show.",
                image.display()
            ),
            None => "By the program on this machine that makes models. It may take minutes.".into(),
        };
        let (field, make) = (field.clone(), make.clone());
        dialog
            .title("Make a Model")
            .description(from)
            .content(move |_, _, _| field)
            .footer(
                Button::new("make-cancel")
                    .label("Cancel")
                    .variant(ButtonVariant::Ghost)
                    .on_click(|_, window, cx| report(Modals::close(window, cx))),
            )
            .footer(
                Button::new("make")
                    .label("Make")
                    .variant(ButtonVariant::Primary)
                    .on_click(move |_, window, cx| {
                        if make(cx) {
                            report(Modals::close(window, cx));
                        }
                    }),
            )
    });
    report(opened);
    words.update(cx, |words, cx| words.focus(window, cx));
}

/// A line for each that is not done: what it is, how it stands, and a button to be rid of it.
pub fn under_way(model: &Entity<Model>, made: &[Made], cx: &App) -> Vec<Div> {
    let line = |made: &Made| {
        let (word, tone) = match &made.state {
            MadeState::Done => return None,
            MadeState::Waiting => ("Waits".to_string(), Tone::Quiet),
            MadeState::Working => ("Being made".to_string(), Tone::Accent),
            MadeState::Stopping => ("Stops".to_string(), Tone::Quiet),
            MadeState::Failed(why) => (format!("Failed: {why}"), Tone::Warning),
        };
        let (model, file) = (model.clone(), made.file.clone());
        let label = if made.state.is_open() {
            "Stop"
        } else {
            "Dismiss"
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .text_xs()
                .child(icon("box").size(SMALL_ICON).color(tone.of(cx)))
                .child(div().flex_none().child(made.file.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(tone.of(cx))
                        .child(word),
                )
                .child(
                    Button::new(SharedString::from(format!("stop-{file}")))
                        .label(label)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Small)
                        .on_click(move |_, _, cx| {
                            let stop = Command::StopMaking { file: file.clone() };
                            model.update(cx, |model, cx| model.tell(stop, cx));
                        }),
                ),
        )
    };
    made.iter().filter_map(line).collect()
}
