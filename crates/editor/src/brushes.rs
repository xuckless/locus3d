//! The bar of the brushes beside the toolbar, while the tool is the one that shapes the ground: which brush, how wide, how
//! strong and, to paint, with which of the terrain's surfaces.

use locus_protocol::{Brush, Command, Stroke};
use parallax::{
    prelude::*,
    widgets::{ControlSize, Slider, SliderEvent, SliderState, Tooltip, ValueMapping},
};
use serde_json::Value;

use crate::{
    known::Known,
    look::{ICON, Tone},
    model::Model,
    viewport::{line, slip, switch},
};

/// How strong a brush can be, and is at first.
struct Strength {
    least: f32,
    most: f32,
    usual: f32,
    unit: &'static str,
}

const METRES: Strength = Strength {
    least: 0.2,
    most: 100.,
    usual: 5.,
    unit: " m/s",
};
const SHARE: Strength = Strength {
    least: 0.02,
    most: 1.,
    usual: 0.3,
    unit: "",
};

const BRUSHES: [(&str, &str, Brush, Strength); 5] = [
    ("Raise", "trending-up", Brush::Raise, METRES),
    ("Lower", "shovel", Brush::Lower, METRES),
    ("Smooth", "waves", Brush::Smooth, SHARE),
    ("Flatten", "equal", Brush::Flatten { height: None }, SHARE),
    ("Paint", "paintbrush", Brush::Paint { surface: 0 }, SHARE),
];

/// How wide, in metres.
const RADII: (f32, f32) = (0.5, 500.);
/// How much a key changes that.
const WIDER: f32 = 1.25;

/// The row of a brush, whatever is chosen for it.
fn row(brush: Brush) -> &'static (&'static str, &'static str, Brush, Strength) {
    let kind = std::mem::discriminant(&brush);
    (BRUSHES
        .iter()
        .find(|(.., of, _)| std::mem::discriminant(of) == kind))
    .expect("every brush has a row, which a test checks")
}

fn command(
    Stroke {
        brush,
        radius,
        strength,
    }: Stroke,
) -> Command {
    Command::UseBrush {
        brush,
        radius,
        strength,
    }
}

/// The brush a step wider or narrower.
pub fn resized(known: &Known, wider: bool) -> Option<Command> {
    let stroke = known.brush()?;
    let factor = if wider { WIDER } else { 1. / WIDER };
    let radius = (stroke.radius * factor).clamp(RADII.0, RADII.1);
    Some(command(Stroke { radius, ..stroke }))
}

/// Three digits say enough of a size.
fn short(value: f32) -> String {
    match value {
        ..1. => format!("{value:.2}"),
        ..10. => format!("{value:.1}"),
        _ => format!("{value:.0}"),
    }
}

/// A slider and whether a hand is on it, which then has the last word on where it is.
struct Bar {
    state: Entity<SliderState>,
    held: bool,
    _moved: Subscription,
}

pub struct Brushes {
    model: Entity<Model>,
    radius: Bar,
    strength: Bar,
    /// The brush that `strength` has the range of.
    of: Brush,
}

/// Which of the two sizes a slider is for.
type Size = (fn(&mut Brushes) -> &mut Bar, fn(&mut Stroke) -> &mut f32);
const RADIUS: Size = (|brushes| &mut brushes.radius, |stroke| &mut stroke.radius);
const STRENGTH: Size = (
    |brushes| &mut brushes.strength,
    |stroke| &mut stroke.strength,
);

impl Brushes {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |brushes, model, cx| {
            if let Some(mut stroke) = model.read(cx).known.brush() {
                if row(brushes.of).0 != row(stroke.brush).0 {
                    let Strength { least, most, .. } = row(stroke.brush).3;
                    brushes.strength = Self::bar((least, most), STRENGTH, cx);
                    brushes.of = stroke.brush;
                }
                for (bar, size) in [RADIUS, STRENGTH] {
                    let bar = bar(brushes);
                    if !bar.held {
                        let size = *size(&mut stroke);
                        bar.state.update(cx, |bar, cx| bar.set_value(size, cx));
                    }
                }
            }
            cx.notify();
        })
        .detach();
        let Stroke { brush, .. } = Stroke::default();
        let Strength { least, most, .. } = row(brush).3;
        Self {
            model,
            radius: Self::bar(RADII, RADIUS, cx),
            strength: Self::bar((least, most), STRENGTH, cx),
            of: brush,
        }
    }

    fn bar((least, most): (f32, f32), (bar, size): Size, cx: &mut Context<Self>) -> Bar {
        let state = cx.new(|_| {
            (SliderState::new().min(least).max(most).step(0.)).mapping(ValueMapping::Logarithmic)
        });
        let moved = cx.subscribe(&state, move |brushes, _, event, cx| {
            bar(brushes).held = !matches!(event, SliderEvent::Release(_));
            if let SliderEvent::Change(value) = event {
                brushes.change(|stroke| *size(stroke) = value.end(), cx);
            }
        });
        Bar {
            state,
            held: false,
            _moved: moved,
        }
    }

    fn change(&self, how: impl FnOnce(&mut Stroke), cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            if let Some(mut stroke) = model.known.brush() {
                how(&mut stroke);
                model.tell(command(stroke), cx);
            }
        });
    }

    /// A button for each surface to paint with.
    fn surfaces(&self, chosen: u8, cx: &Context<Self>) -> Vec<Tooltip> {
        let known = &self.model.read(cx).known;
        let surfaces = known
            .terrain()
            .and_then(|terrain| terrain.components["Terrain"]["surfaces"].as_array());
        let button = |(index, surface): (usize, &Value)| {
            let index = index as u8;
            let title = format!("Surface {}", index + 1);
            let about = match surface["color"].as_str() {
                Some(file) if !file.is_empty() => format!("{title}: {file}"),
                _ => title.clone(),
            };
            let button = switch(&title, None, index == chosen, cx)
                .label((index + 1).to_string())
                .on_click(cx.listener(move |brushes, _, _, cx| {
                    brushes.change(|stroke| stroke.brush = Brush::Paint { surface: index }, cx);
                }));
            Tooltip::new(SharedString::from(format!("{title}-tip")), about).trigger(button)
        };
        surfaces
            .into_iter()
            .flatten()
            .enumerate()
            .map(button)
            .collect()
    }
}

impl Render for Brushes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(stroke) = self.model.read(cx).known.brush() else {
            return div();
        };
        let (chosen, .., strength) = row(stroke.brush);
        let brushes = BRUSHES.iter().map(|(title, image, brush, strength)| {
            let button = switch(title, Some(image), title == chosen, cx).on_click(cx.listener(
                move |brushes, _, _, cx| {
                    brushes.change(
                        |stroke| {
                            // Metres are no share.
                            if row(stroke.brush).3.unit != strength.unit {
                                stroke.strength = strength.usual;
                            }
                            stroke.brush = *brush;
                        },
                        cx,
                    );
                },
            ));
            Tooltip::new(*title, *title).trigger(button)
        });
        let slider = |name: &'static str, bar: &Bar, value: String| {
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .px_1p5()
                .child(div().text_color(Tone::Quiet.of(cx)).child(name))
                .child(
                    div().w(ICON * 6.).child(
                        Slider::new(&bar.state)
                            .size(ControlSize::Small)
                            .accessibility_label(name),
                    ),
                )
                .child(div().w(ICON * 3.5).child(value))
        };
        let radius = format!("{} m", short(stroke.radius));
        let power = format!("{}{}", short(stroke.strength), strength.unit);
        slip(cx)
            .gap_0p5()
            .children(brushes)
            .child(line(cx))
            .when_some(
                match stroke.brush {
                    Brush::Paint { surface } => Some(self.surfaces(surface, cx)),
                    _ => None,
                },
                |this, surfaces| this.children(surfaces).child(line(cx)),
            )
            .child(slider("Radius", &self.radius, radius))
            .child(slider("Strength", &self.strength, power))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::known::tests::known;

    #[test]
    fn every_brush_has_a_row_that_its_usual_strength_fits() {
        for brush in [
            Brush::Raise,
            Brush::Lower,
            Brush::Smooth,
            Brush::Flatten { height: Some(2.) },
            Brush::Paint { surface: 3 },
        ] {
            let (title, image, _, strength) = row(brush);
            assert!(parallax::icons::lookup(image).is_some(), "no icon {image}");
            assert!(
                strength.least < strength.usual && strength.usual < strength.most,
                "{title}"
            );
        }
    }

    #[test]
    fn a_brush_grows_and_shrinks_within_bounds() {
        let mut scene = known(&[(1, None)], &[]);
        for (radius, wider, expected) in [
            (10., true, 12.5),
            (12.5, false, 10.),
            (500., true, 500.),
            (0.5, false, 0.5),
        ] {
            scene.status.as_mut().unwrap().brush.radius = radius;
            let Some(Command::UseBrush { radius: new, .. }) = resized(&scene, wider) else {
                panic!("the engine is there");
            };
            assert_eq!(new, expected, "{radius} {wider}");
        }
    }
}
