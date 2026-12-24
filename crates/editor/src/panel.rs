//! What every panel of the editor shares: its place in the docks, and small looks.

use parallax::{
    ext::text_selection::Selection,
    gpui::{Div, KeyDownEvent, Point},
    icons::icon,
    prelude::*,
    widgets::{
        ControlSize, SearchBar, SearchBarPart,
        text_field::{TextField, TextFieldPart},
    },
};

use crate::look::{BAR, BOX, FIELD, ICON, LARGE_ICON, SMALL_ICON, Tone, WORDS};

/// Makes a view with a `focus: FocusHandle` a dock panel that draws to its edges.
macro_rules! dock_panel {
    ($view:ty, $name:literal, $title:literal) => {
        dock_panel!($view, $name, |_| $title);
    };
    // With a title that tells something of the panel.
    ($view:ty, $name:literal, $title:expr) => {
        impl EventEmitter<parallax_dock_panels::PanelEvent> for $view {}

        impl Focusable for $view {
            fn focus_handle(&self, _: &App) -> FocusHandle {
                self.focus.clone()
            }
        }

        impl parallax_dock_panels::BasePanel for $view {
            fn panel_name(&self) -> &'static str {
                $name
            }

            // There is no menu yet to bring a closed one back.
            fn closable(&self, _: &App) -> bool {
                false
            }
        }

        impl parallax_dock_panels::Panel for $view {
            fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let title: fn(&Self) -> _ = $title;
                title(self)
            }

            fn inner_padding(&self, _: &App) -> bool {
                false
            }
        }
    };
}
pub(crate) use dock_panel;

/// A text field as high as the boxes and rows it stands in for, with `text` selected and the keyboard on it.
pub fn small_field(
    label: &'static str,
    text: &str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextField> {
    let field = cx.new(|cx| {
        TextField::new(label, cx)
            .label(label)
            .part(TextFieldPart::Field, |style| {
                style.h(BOX).min_h(BOX).px_1p5().py_0()
            })
    });
    field.update(cx, |field, cx| {
        field.set_text(text, window, cx);
        let all = Selection {
            base: 0,
            extent: text.len(),
        };
        field.set_selection(all, window, cx);
        field.focus(window, cx);
    });
    field
}

/// A search in a panel's bar: as high as the buttons beside it, not as a page's.
/// Escape and the button at its end empty it.
pub fn small_search(id: &'static str, field: &Entity<TextField>, cx: &App) -> Div {
    fn clear(field: &Entity<TextField>, window: &mut Window, cx: &mut App) {
        field.update(cx, |field, cx| field.set_text("", window, cx));
    }
    let (key, button) = (field.clone(), field.clone());
    let button = Button::new("clear")
        .icon(icon("x").size(SMALL_ICON).color(Tone::Quiet.of(cx)))
        .accessibility_label("Show all again")
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::Small)
        .my_neg_1()
        .on_click(move |_, window, cx| clear(&button, window, cx));
    let search = SearchBar::new(id, field)
        .when(!field.read(cx).text().is_empty(), |this| {
            this.trailing(button)
        })
        .min_h(BOX)
        .px_2()
        .gap_1()
        .part(SearchBarPart::Leading, |style| style.size(ICON))
        .part(SearchBarPart::Input, |style| style.h(BOX).py_0());
    (div().child(search)).on_key_down(move |event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape" {
            clear(&key, window, cx);
        }
    })
}

/// What the pointer carries while something is dragged. It is laid where that was; `grabbed`, where in it the pointer took
/// it, brings it to the pointer.
pub fn carried(label: impl IntoElement, grabbed: Point<Pixels>, cx: &App) -> Div {
    let words = div()
        .px_2()
        .py_1()
        .rounded(FIELD)
        .border_1()
        .border_color(Tone::Line.of(cx))
        .bg(Tone::Float.of(cx))
        .text_sm()
        .text_color(Tone::Text.of(cx))
        .whitespace_nowrap()
        .child(label);
    div()
        .flex()
        .pl(grabbed.x + SMALL_ICON)
        .pt(grabbed.y)
        .child(words)
}

/// The row of buttons above a panel's content.
pub fn bar() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .h(BAR)
        .px_1()
}

/// Quiet words in the middle of an empty panel, that say what would fill it.
pub fn empty(image: &'static str, text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .p_4()
        .text_sm()
        .text_center()
        .text_color(Tone::Quiet.of(cx))
        .child(icon(image).size(LARGE_ICON).color(Tone::Line.of(cx)))
        .child(div().max_w(WORDS).child(text.into()))
}
