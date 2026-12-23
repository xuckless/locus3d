//! What every panel of the editor shares: its place in the docks, and small looks.

use parallax::{
    ext::text_selection::Selection,
    gpui::{Div, Point},
    prelude::*,
    widgets::text_field::{TextField, TextFieldPart},
};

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

/// A box that holds a value, in a row.
pub const BOX: Pixels = px(24.);
/// A row of a list or a field, everywhere the same height.
pub const ROW: Pixels = px(26.);

/// What the pointer carries while something is dragged. It is laid where that was; `grabbed`, where in it the pointer took
/// it, brings it to the pointer.
pub fn carried(label: SharedString, grabbed: Point<Pixels>, cx: &App) -> Div {
    let colors = cx.theme().colors;
    let words = div()
        .px_2()
        .py_1()
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .text_sm()
        .text_color(colors.surface_foreground)
        .whitespace_nowrap()
        .child(label);
    div()
        .flex()
        .pl(grabbed.x + px(12.))
        .pt(grabbed.y)
        .child(words)
}

/// Quiet words in the middle of an empty panel.
pub fn empty(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .text_sm()
        .text_center()
        .text_color(cx.theme().colors.muted_foreground)
        .child(text.into())
}
