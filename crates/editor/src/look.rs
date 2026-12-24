//! How the editor looks: every colour, corner and distance, as tables. A panel names a `Tone`, never a colour.

use parallax::{
    gpui::Div,
    icons::{Icon, icon},
    platform::behaviour::Behaviour,
    prelude::*,
    widgets::{
        ChartTokens, CodeTokens, ColorTokens, DockTokens, MaterialTokens, ShadowTokens,
        TableTokens, theme_feedback::FeedbackTokens,
    },
};

/// Between the panels, which lie on the frame as cards.
pub const GAP: Pixels = px(6.);
/// The corners of a panel, of a field or button, and of what floats: menus and dialogs.
pub const CARD: Pixels = px(8.);
pub const FIELD: Pixels = px(6.);
pub const FLOAT: Pixels = px(10.);
/// The corners of what lies in a field: a swatch, a picture.
pub const INNER: Pixels = px(3.);
/// A panel's title row, and the row of buttons under it.
pub const BAR: Pixels = px(32.);
/// A row of a list, everywhere the same height.
pub const ROW: Pixels = px(24.);
/// A box that holds a value, in a row.
pub const BOX: Pixels = px(22.);
/// How far a level of the tree stands in, and the width of the arrow that folds one.
pub const INDENT: Pixels = px(14.);
pub const FOLD: Pixels = px(18.);
/// Where the inspector's values begin. A longer name takes a second line.
pub const LABEL: Pixels = px(96.);
/// A file in the assets, and the picture of it.
pub const TILE: Pixels = px(92.);
pub const PICTURE: Pixels = px(56.);
/// The start screen, and the mark on it.
pub const PAGE: Pixels = px(860.);
pub const MARK: Pixels = px(52.);
/// What stands behind the name of something that was changed.
pub const DOT: Pixels = px(6.);
/// An icon in a row, one that only helps the row, and one that stands alone.
pub const ICON: Pixels = px(14.);
pub const SMALL_ICON: Pixels = px(12.);
pub const LARGE_ICON: Pixels = px(30.);
/// As wide as a few words that explain may run.
pub const WORDS: Pixels = px(260.);
/// The scrollbar lies over the end of what scrolls.
pub const SCROLLBAR: Pixels = px(12.);
/// Around the view while a game runs.
pub const EDGE: Pixels = px(2.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The window behind the panels, with its title bar.
    Frame,
    Panel,
    /// Under a text and the view.
    Ground,
    /// Fields, buttons and the open tab.
    Raised,
    /// The same under the pointer.
    Lit,
    /// Menus and dialogs.
    Float,
    Line,
    Text,
    Quiet,
    /// What is selected, focused or playing, and nothing else.
    Accent,
    OnAccent,
    Warning,
    Danger,
    // What an entity, a component or a file is.
    Mesh,
    Light,
    Camera,
    Body,
    Script,
    Model,
    Scene,
    Picture,
    Sound,
    // The axes, in the colours of Godot and Blender.
    X,
    Y,
    Z,
}

/// Each tone on a dark desktop and on a light one. The texts' contrast is tested below.
const TONES: [(Tone, u32, u32); 25] = [
    (Tone::Frame, 0x181b22, 0xd8dce4),
    (Tone::Panel, 0x252933, 0xf3f4f7),
    (Tone::Ground, 0x1e222a, 0xfcfcfd),
    (Tone::Raised, 0x323845, 0xe5e8ee),
    (Tone::Lit, 0x3d4453, 0xd9dde6),
    (Tone::Float, 0x2c313d, 0xfafbfc),
    (Tone::Line, 0x383f4d, 0xd2d7e0),
    (Tone::Text, 0xdde1ea, 0x262b36),
    (Tone::Quiet, 0xa1aabb, 0x545d6f),
    (Tone::Accent, 0x55cbb4, 0x0a6a5c),
    (Tone::OnAccent, 0x10211d, 0xfafdfc),
    (Tone::Warning, 0xe3b566, 0x815300),
    (Tone::Danger, 0xf28b92, 0xb02a38),
    (Tone::Mesh, 0x9bacc9, 0x51627c),
    (Tone::Light, 0xe8cb70, 0x7a5a00),
    (Tone::Camera, 0x74b6f2, 0x1b629f),
    (Tone::Body, 0xefa172, 0x994514),
    (Tone::Script, 0x8dcd92, 0x276b31),
    (Tone::Model, 0xb9a1f1, 0x6a45b5),
    (Tone::Scene, 0xe898bf, 0xa6336f),
    (Tone::Picture, 0x72ccd2, 0x0e6b75),
    (Tone::Sound, 0xd5a9e2, 0x833a96),
    (Tone::X, 0xf28b96, 0xb52a3a),
    (Tone::Y, 0x9ccf72, 0x366919),
    (Tone::Z, 0x7fb7f5, 0x1d60b4),
];

/// The colours of a text, by the start of what the grammar calls a piece of it. The others stay plain.
const SYNTAX: [(&str, Tone); 17] = [
    ("comment", Tone::Quiet),
    ("punctuation", Tone::Quiet),
    ("operator", Tone::Quiet),
    ("keyword", Tone::Model),
    ("preproc", Tone::Model),
    ("string", Tone::Script),
    ("text.", Tone::Script),
    ("number", Tone::Body),
    ("boolean", Tone::Body),
    ("constant", Tone::Body),
    ("function", Tone::Camera),
    ("constructor", Tone::Camera),
    ("link", Tone::Camera),
    ("type", Tone::Light),
    ("enum", Tone::Light),
    ("variant", Tone::Light),
    ("attribute", Tone::Light),
];

impl Tone {
    fn on(self, appearance: Appearance) -> Hsla {
        let row = TONES.iter().find(|(tone, ..)| *tone == self);
        let (_, dark, light) = row.expect("every tone has a row, which a test checks");
        rgb(match appearance {
            Appearance::Dark => *dark,
            Appearance::Light => *light,
        })
        .into()
    }

    pub fn of(self, cx: &App) -> Hsla {
        self.on(cx.theme().appearance)
    }

    /// Behind words of this tone, or over what is selected.
    pub fn faint(self, cx: &App) -> Hsla {
        self.of(cx).opacity(0.14)
    }
}

/// Parallax's theme, in our tones.
pub fn theme(
    appearance: Appearance,
    behaviour: &Behaviour,
    mono: Option<&'static [&'static str]>,
) -> Theme {
    let tone = |tone: Tone| tone.on(appearance);
    // A pressed or lit button of a full colour: a step towards the text's side.
    let step = |color: Hsla, by: f32| {
        let up = match appearance {
            Appearance::Dark => by,
            Appearance::Light => -by,
        };
        hsla(color.h, color.s, (color.l + up).clamp(0., 1.), color.a)
    };
    let mut theme = Theme::neutral(appearance, behaviour);
    let colors: &mut ColorTokens = &mut theme.colors;
    for (role, color) in [
        (&mut colors.background, Tone::Frame),
        (&mut colors.foreground, Tone::Text),
        (&mut colors.surface, Tone::Float),
        (&mut colors.surface_foreground, Tone::Text),
        (&mut colors.primary, Tone::Accent),
        (&mut colors.primary_foreground, Tone::OnAccent),
        (&mut colors.secondary, Tone::Raised),
        (&mut colors.secondary_foreground, Tone::Text),
        (&mut colors.secondary_hover, Tone::Lit),
        (&mut colors.secondary_active, Tone::Line),
        (&mut colors.muted, Tone::Raised),
        (&mut colors.muted_foreground, Tone::Quiet),
        (&mut colors.accent, Tone::Lit),
        (&mut colors.accent_foreground, Tone::Text),
        (&mut colors.danger, Tone::Danger),
        (&mut colors.danger_foreground, Tone::OnAccent),
        // Docks draw it between them, where only the frame should be seen (PARALLAX.md); on what floats it is a groove.
        (&mut colors.border, Tone::Frame),
        (&mut colors.input, Tone::Line),
        (&mut colors.ring, Tone::Accent),
    ] {
        *role = tone(color);
    }
    colors.primary_hover = step(colors.primary, 0.05);
    colors.primary_active = step(colors.primary, 0.1);
    colors.danger_hover = step(colors.danger, 0.05);
    colors.danger_active = step(colors.danger, 0.1);
    colors.selection = colors.primary.opacity(0.24);
    // An editor is dense, and worked with a mouse.
    theme.size.min_touch_target = ROW;
    theme.radius.sm = px(5.);
    theme.radius.md = FIELD;
    theme.radius.lg = FLOAT;
    // The groups that Parallax derives from the colours.
    let (colors, size) = (&theme.colors, &theme.size);
    theme.shadow = ShadowTokens::elevations(colors.shadow);
    theme.material = MaterialTokens::solid(colors);
    theme.feedback = FeedbackTokens::neutral(appearance, colors);
    theme.charts = ChartTokens::derive(colors, &theme.motion);
    theme.dock = DockTokens::derive(colors);
    theme.table = TableTokens::derive(colors, size);
    theme.code = CodeTokens::derive(colors, size);
    theme.code.gutter_background = tone(Tone::Ground);
    for (name, style) in &mut theme.code.syntax {
        let row = SYNTAX.iter().find(|(start, _)| name.starts_with(start));
        style.color = tone(row.map_or(Tone::Text, |(_, tone)| *tone));
        style.bold = false;
    }
    theme.size.overlay_padding = px(14.);
    // The frame has one tone with its bar.
    theme.layout.scaffold.title_bar_height = px(40.);
    theme.layout.scaffold.title_bar_border_width = px(0.);
    if let Some(mono) = mono {
        theme.text.mono_families = mono;
    }
    theme
}

/// An icon with the colour of what it stands for.
pub fn glyph(image: &'static str, tone: Tone, cx: &App) -> Icon {
    icon(image).size(ICON).color(tone.of(cx))
}

/// The mark of locus3d: a point on the circle that is its locus. `size` is the circle's.
pub fn mark(size: Pixels, cx: &App) -> Div {
    let (line, dot) = (size * 0.1, size * 0.34);
    // The point stands on the middle of the line, up to the right.
    let away = (size - line) * 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    let middle = size * 0.5;
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(
            div()
                .absolute()
                .size_full()
                .rounded_full()
                .border(line)
                .border_color(Tone::Quiet.of(cx)),
        )
        .child(
            div()
                .absolute()
                .left(middle + away - dot * 0.5)
                .top(middle - away - dot * 0.5)
                .size(dot)
                .rounded_full()
                .bg(Tone::Accent.of(cx)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use parallax::gpui::Rgba;

    /// WCAG 2's contrast of two colours.
    fn contrast(one: Hsla, other: Hsla) -> f32 {
        let light = |color: Hsla| {
            let Rgba { r, g, b, .. } = color.into();
            let [r, g, b] = [r, g, b].map(|channel| match channel <= 0.04045 {
                true => channel / 12.92,
                false => ((channel + 0.055) / 1.055).powf(2.4),
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (one, other) = (light(one), light(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn words_can_be_read_on_what_they_stand_on() {
        use Tone::*;
        let grounds = [Frame, Panel, Ground, Raised, Float];
        let words = [
            Text, Quiet, Accent, Warning, Danger, Light, Camera, Body, Script, Model, Scene, Mesh,
            Picture, Sound, X, Y, Z,
        ];
        let pairs = (words.iter())
            .flat_map(|word| grounds.map(|ground| (*word, ground)))
            .chain([(Text, Lit), (OnAccent, Accent), (OnAccent, Danger)]);
        for (word, ground) in pairs {
            for appearance in [Appearance::Dark, Appearance::Light] {
                let found = contrast(word.on(appearance), ground.on(appearance));
                assert!(
                    found >= 4.5,
                    "{word:?} on {ground:?}, {appearance:?}: {found:.2}"
                );
            }
        }
    }

    #[test]
    fn every_tone_has_one_row_in_its_order() {
        for (index, (tone, ..)) in TONES.iter().enumerate() {
            assert_eq!(*tone as usize, index, "{tone:?}");
        }
        assert_eq!(Tone::Z as usize + 1, TONES.len());
    }
}
