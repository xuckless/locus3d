//! Parallax's `plugins/code-editor` as it is, from its own files, but for one line: `actions` are the widgets' own. The
//! plugin declares the same ones again, under the same names, and then no window opens (crates/editor/PARALLAX.md). When
//! Parallax has that, this crate goes, and the dependency in the workspace's `Cargo.toml` names the plugin itself.
//!
//! Ported from: https://github.com/xuckless/parallax, commit bf147518, plugins/code-editor/src/lib.rs. Apache-2.0.
#![allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::collapsible_if,
    clippy::needless_borrow,
    clippy::new_without_default,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    dead_code,
    unused_variables,
    unused_imports,
    unreachable_pub,
    clippy::module_inception,
    clippy::single_range_in_vec_init,
    clippy::needless_return,
    clippy::let_unit_value,
    clippy::field_reassign_with_default,
    clippy::question_mark,
    clippy::useless_conversion,
    clippy::ptr_arg,
    clippy::len_zero,
    clippy::unnecessary_mut_passed,
    clippy::wrong_self_convention,
    clippy::match_result_ok,
    clippy::manual_map,
    clippy::single_match,
    clippy::default_constructed_unit_structs,
    clippy::should_implement_trait,
    reason = "GPUI Kit's code kept as written, so its fixes diff in"
)]

pub(crate) use parallax::widgets::actions;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/beyond_window.rs"]
mod beyond_window;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/editor_view/mod.rs"]
pub mod editor_view;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/highlighter/mod.rs"]
pub mod highlighter;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/index_path.rs"]
mod index_path;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/input/mod.rs"]
pub mod input;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/kit_glue.rs"]
mod kit_glue;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/list/mod.rs"]
mod list;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/menu/mod.rs"]
mod menu;
pub(crate) use parallax_kit_base::text_boundary;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/touch_overlay/mod.rs"]
mod touch_overlay;
pub(crate) use parallax_kit_base::touch_selection;
#[path = "../../../../parallax-locus3d/plugins/code-editor/src/ui_glue.rs"]
mod ui_glue;

pub(crate) use parallax_kit_base::auto_scroll::AutoScroll;

pub(crate) use kit_glue::*;
pub use kit_glue::{NumberStep, ScrollbarPlacement, Side, StepAction};
pub(crate) use kit_glue::{overscroll, scroll_bounce, state_style};
pub(crate) use list::{ListDelegate, ListState};
pub(crate) use parallax::widgets::{Placement, Positioner};
pub(crate) use touch_selection::{SelectionEdge, TouchHandle, TouchSelectionSnapshot};
pub(crate) use ui_glue::*;
pub(crate) use ui_glue::{button, label, native_menu, root, scroll, skeleton, spinner, text};

/// Binds the editor's keys: call once at start-up, with the rest of the widgets' `init`.
pub fn init(cx: &mut parallax::gpui::App) {
    parallax_rich_text::init(cx);
    input::init(cx);
    editor_view::init(cx);
    list::init(cx);
}

/// The highlighter an editor takes with [`input::InputState::ensure_highlighter_factory`]: tree-sitter for the languages
/// whose grammar feature is on, `syntect` with that feature, else plain text.
pub fn highlighter_factory() -> input::InputHighlighterFactory {
    highlighter::input_highlighter_factory()
}

/// GPUI Kit's `t!`: the editor's own text (one table per language, in `parallax::widgets::i18n`).
macro_rules! t {
    ($key:literal) => {
        crate::ui_text($key)
    };
}
pub(crate) use t;

/// The text of a GPUI Kit key, in the app's language: one row of the widgets' text table each.
pub(crate) fn ui_text(key: &str) -> parallax::gpui::SharedString {
    use parallax::widgets::i18n::{Text, text};
    let row = match key {
        "Input.Clear" => Text::Clear,
        "Input.Cut" => Text::EditorCut,
        "Input.Copy" => Text::EditorCopy,
        "Input.Paste" => Text::EditorPaste,
        "Input.Select All" => Text::EditorSelectAll,
        "Input.Replace" => Text::EditorReplace,
        "Input.Replace All" => Text::EditorReplaceAll,
        "Input.Whole Word" => Text::EditorWholeWord,
        "Input.Go to Definition" => Text::EditorGoToDefinition,
        "Input.Show Code Actions" => Text::EditorShowCodeActions,
        "Input.Learn Spelling" => Text::EditorLearnSpelling,
        "Input.No Guesses Found" => Text::EditorNoGuessesFound,
        "Input.Show Password" => Text::EditorShowPassword,
        "Input.Hide Password" => Text::EditorHidePassword,
        "List.search_placeholder" => Text::EditorSearch,
        other => return other.to_string().into(),
    };
    text(row).into()
}
