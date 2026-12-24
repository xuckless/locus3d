//! The console panel: what the engine and its scripts say, by level.

use locus_protocol::Level;
use parallax::{
    gpui::{FollowMode, ListAlignment, ListState, list},
    icons::icon,
    prelude::*,
    widgets::{ControlSize, Scrollbar},
};

use crate::{
    model::{Model, ShowText},
    panel::{dock_panel, empty},
    source::Spot,
};

/// The levels, each with its icon and its button's name.
const LEVELS: [(Level, &str, &str); 3] = [
    (Level::Info, "info", "Messages"),
    (Level::Warn, "triangle-alert", "Warnings"),
    (Level::Error, "circle-x", "Errors"),
];

pub struct Console {
    model: Entity<Model>,
    /// The levels not shown.
    hidden: Vec<Level>,
    /// The lines on show, counted from the first one ever.
    lines: Vec<usize>,
    errors: usize,
    list: ListState,
    focus: FocusHandle,
}

// Another tab may be in front when something goes wrong.
dock_panel!(Console, "console", |console| match console.errors {
    0 => "Console".to_string(),
    errors => format!("Console ({errors})"),
});

impl Console {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |console, _, cx| console.sync(cx))
            .detach();
        let list = ListState::new(0, ListAlignment::Top, px(200.));
        list.set_follow_mode(FollowMode::Tail);
        Self {
            model,
            hidden: Vec::new(),
            lines: Vec::new(),
            errors: 0,
            list,
            focus: cx.focus_handle(),
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let lines: Vec<usize> = (model.log.iter().enumerate())
            .filter(|(_, log)| !self.hidden.contains(&log.level))
            .map(|(index, _)| model.log_cut + index)
            .collect();
        self.errors = (model.log.iter())
            .filter(|log| log.level == Level::Error)
            .count();
        if lines == self.lines {
            return;
        }
        // New lines at the end keep the place read; anything else starts over.
        match lines.starts_with(&self.lines) {
            true => (self.list).splice(
                self.lines.len()..self.lines.len(),
                lines.len() - self.lines.len(),
            ),
            false => self.list.reset(lines.len()),
        }
        self.lines = lines;
        cx.notify();
    }

    fn toggle(&mut self, level: Level, cx: &mut Context<Self>) {
        match self.hidden.iter().position(|hidden| *hidden == level) {
            Some(index) => {
                self.hidden.remove(index);
            }
            None => self.hidden.push(level),
        }
        self.sync(cx);
        cx.notify();
    }

    fn line(&self, index: usize, cx: &App) -> AnyElement {
        let model = self.model.read(cx);
        let line = (self.lines.get(index))
            .and_then(|line| model.log.get(line.checked_sub(model.log_cut)?));
        let Some(log) = line else {
            return div().into_any_element();
        };
        let colors = cx.theme().colors;
        let place = Spot::of_log(log);
        div()
            .id(("line", index))
            .w_full()
            .flex()
            .items_start()
            .gap_2()
            .px_2()
            .py(px(3.))
            .text_sm()
            .child(
                div()
                    .flex_none()
                    .pt(px(3.))
                    .child(level_icon(log.level, cx)),
            )
            .child(div().flex_1().min_w_0().child(log.text.clone()))
            .child(
                div()
                    .flex_none()
                    .max_w(px(220.))
                    .truncate()
                    .text_color(colors.muted_foreground)
                    .child(log.from.clone()),
            )
            .when_some(place, |this, place| {
                let model = self.model.clone();
                this.cursor_pointer()
                    .hover(|style| style.bg(colors.accent.opacity(0.6)))
                    .on_click(move |_, _, cx| {
                        model.update(cx, |_, cx| cx.emit(ShowText(place.clone())));
                    })
            })
            .into_any_element()
    }
}

fn level_icon(level: Level, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let color = match level {
        Level::Info => theme.colors.muted_foreground,
        Level::Warn => hsla(0.11, 0.9, 0.6, 1.),
        Level::Error => theme.colors.danger,
    };
    let image = LEVELS
        .iter()
        .find(|(found, ..)| *found == level)
        .map_or("info", |(_, image, _)| image);
    icon(image).size(px(14.)).color(color)
}

impl Render for Console {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let model = self.model.read(cx);
        let filters = LEVELS.map(|(level, _, name)| {
            let count = model.log.iter().filter(|log| log.level == level).count();
            let on = !self.hidden.contains(&level);
            Button::new(name)
                .icon(level_icon(level, cx))
                .label(count.to_string())
                .accessibility_label(format!("{name}: {count}"))
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .toggled(on)
                .when(!on, |button| button.opacity(0.4))
                .on_click(cx.listener(move |console, _, _, cx| console.toggle(level, cx)))
        });
        let silent = match model.log.is_empty() {
            true => "Nothing has been said",
            false => "Every line is hidden by the filter",
        };
        let console = cx.entity();
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .p_1()
            .border_b_1()
            .border_color(colors.border)
            .children(filters)
            .child(div().flex_1())
            .child(
                Button::new("clear")
                    .label("Clear")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Small)
                    .disabled(model.log.is_empty())
                    .on_click(cx.listener(|console, _, _, cx| {
                        console.model.update(cx, |model, cx| model.clear_log(cx));
                    })),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .child(bar)
            .child(div().relative().flex_1().min_h_0().map(|this| {
                match self.lines.is_empty() {
                    true => this.child(empty(silent, cx)),
                    false => this
                        .child(
                            list(self.list.clone(), move |index, _, cx| {
                                console.read(cx).line(index, cx)
                            })
                            .size_full(),
                        )
                        .child(
                            div()
                                .absolute()
                                .size_full()
                                .child(Scrollbar::new("console-scrollbar", &self.list)),
                        ),
                }
            }))
    }
}
