//! The panel that shows the engine's picture at its own size, with a toolbar of glass over it, and says so when the engine
//! is not well. Ported from spikes/viewport/editor/src/viewport.rs.

use locus_protocol::Mode;
use locus_view::Input;
use parallax::{
    gpui::{
        BackdropMaterial, Bounds, DispatchPhase, LiveImage, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, ObjectFit, Point, ScrollEvent, canvas, live_image,
        transparent_black,
    },
    icons::icon,
    prelude::*,
    widgets::{ButtonPart, ControlSize, State, Tooltip},
};

use crate::{
    actions::{Act, Do},
    life::{Happening, Life},
    model::Model,
    panel::dock_panel,
};

/// The toolbar's buttons, a list for each group between two lines.
const TOOLBAR: [&[Act]; 2] = [
    &[Act::Select, Act::Move, Act::Rotate, Act::Scale],
    &[Act::Play, Act::Pause, Act::Step, Act::Stop],
];

/// Whether a press that began on the picture still goes on. The engine then hears the pointer wherever it is.
#[derive(Clone, Copy, PartialEq)]
enum Press {
    None,
    Held,
}

pub struct Viewport {
    model: Entity<Model>,
    picture: LiveImage,
    /// Where the panel's content is in the window.
    bounds: Bounds<Pixels>,
    /// Which process was last asked for which size, in device pixels.
    asked: Option<(u32, (u32, u32))>,
    press: Press,
    focus: FocusHandle,
    /// Where the editor's actions are heard.
    home: FocusHandle,
}

dock_panel!(Viewport, "viewport", "Viewport");

impl Viewport {
    pub fn new(model: Entity<Model>, home: FocusHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            picture: model.read(cx).picture.clone(),
            model,
            bounds: Bounds::default(),
            asked: None,
            press: Press::None,
            focus: cx.focus_handle(),
            home,
        }
    }

    fn send(&self, input: Input, cx: &mut Context<Self>) {
        self.model.update(cx, |model, _| model.input(input));
    }

    /// The panel was laid out: the engine draws at its size.
    fn laid_out(&mut self, bounds: Bounds<Pixels>, scale: f32, cx: &mut Context<Self>) {
        self.bounds = bounds;
        let side = |length: Pixels| ((f32::from(length) * scale).round() as u32).max(1);
        let (width, height) = (side(bounds.size.width), side(bounds.size.height));
        let asked = Some((self.model.read(cx).run, (width, height)));
        if self.asked != asked {
            self.asked = asked;
            self.send(Input::Resize { width, height }, cx);
        }
    }

    fn device(&self, at: Point<Pixels>, window: &Window) -> (f32, f32) {
        let at = (at - self.bounds.origin) * window.scale_factor();
        (at.x.into(), at.y.into())
    }

    fn moved(&self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let (x, y) = self.device(at, window);
        self.send(Input::PointerMove { x, y }, cx);
    }

    fn pressed(
        &mut self,
        press: Press,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.press == press {
            return;
        }
        self.press = press;
        let (x, y) = self.device(at, window);
        let pressed = press == Press::Held;
        self.send(Input::PointerButton { x, y, pressed }, cx);
    }

    /// Tells the engine the size, and follows a held pointer out of the panel: the window's own listeners hear it
    /// everywhere, an element's only over itself.
    fn follow(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (measured, moving, releasing) = (cx.entity(), cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                let scale = window.scale_factor();
                measured.update(cx, |view, cx| view.laid_out(bounds, scale, cx));
            },
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    moving.update(cx, |view, cx| match (phase, view.press) {
                        (DispatchPhase::Capture, Press::Held) => {
                            view.moved(event.position, window, cx);
                        }
                        (DispatchPhase::Capture, Press::None) | (DispatchPhase::Bubble, _) => {}
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        releasing.update(cx, |view, cx| {
                            view.pressed(Press::None, event.position, window, cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn toolbar(&self, cx: &App) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let rate = (model.frames_per_second).map_or("–".into(), |rate| format!("{rate:.0} fps"));
        let line = || div().w(px(1.)).h(px(16.)).mx_1().bg(hsla(0., 0., 1., 0.25));
        let button = |act: Act| {
            let row = act.row();
            let home = self.home.clone();
            let on = act.is_on(&model.known);
            let button = Button::new(row.title)
                .icon(icon(row.icon).size(px(16.)).color(rgb(0xffffff)))
                .accessibility_label(row.title)
                // The theme's solid states would stand out of the glass; an impossible one should fall back.
                .part_state(ButtonPart::Surface, State::Selected, |style| {
                    style.bg(hsla(0., 0., 1., 0.28))
                })
                .part_state(ButtonPart::Surface, State::Disabled, |style| {
                    style
                        .bg(transparent_black())
                        .border_color(transparent_black())
                })
                .part_state(ButtonPart::Icon, State::Disabled, |style| {
                    style.opacity(0.35)
                })
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .selected(on)
                .disabled(!row.possible(&model.known) && !on)
                .on_click(move |_, window, cx| home.dispatch_action(&Do(act), window, cx));
            let tip = match row.key {
                Some(key) => format!("{} ({})", row.title, key.to_uppercase()),
                None => row.title.into(),
            };
            Tooltip::new(SharedString::from(format!("{}-tip", row.title)), tip).trigger(button)
        };
        let glass = || {
            div()
                .flex()
                .items_center()
                .p_1()
                .rounded(px(10.))
                .text_xs()
                .text_color(rgb(0xffffff))
                .backdrop(BackdropMaterial::glass())
                // A press on it is not one on the scene.
                .occlude()
        };
        let running = matches!(model.known.mode(), Some(Mode::Playing | Mode::Paused));
        let tools = glass()
            .gap_0p5()
            .children(TOOLBAR.iter().flat_map(|group| {
                (group.iter().map(|act| button(*act).into_any_element()))
                    .chain([line().into_any_element()])
            }))
            .child(div().min_w(px(48.)).px_1().text_center().child(rate));
        div()
            .absolute()
            .top_2()
            .left_2()
            .right_2()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(tools)
            .when(running, |this| {
                this.child(glass().px_2p5().child("Changes made now are lost at Stop"))
            })
    }

    /// Over the picture while the engine is not running.
    fn unwell(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let model = self.model.read(cx);
        let (title, about) = match &model.life {
            Life::Running => return None,
            Life::Starting => ("Starting the engine…", None),
            Life::NotResponding => (
                "The engine is not responding",
                Some(
                    "It may come back by itself. A restart ends it and opens the last saved scene."
                        .into(),
                ),
            ),
            Life::Ended(why) => ("The engine stopped", Some(why.clone())),
        };
        let restart = model.life.next(Happening::Restart).is_some();
        let colors = cx.theme().colors;
        let model = self.model.clone();
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .bg(colors.background.opacity(0.75))
                // The toolbar's and the picture's clicks mean nothing now.
                .occlude()
                .child(div().text_lg().child(title))
                .children(about.map(|about: String| {
                    div()
                        .max_w(px(420.))
                        .text_sm()
                        .text_center()
                        .text_color(colors.muted_foreground)
                        .child(about)
                }))
                .when(restart, |this| {
                    this.child(Button::new("restart").label("Restart the Engine").on_click(
                        move |_, _, cx| {
                            model.update(cx, |model, cx| model.happen(Happening::Restart, cx));
                        },
                    ))
                }),
        )
    }
}

impl Render for Viewport {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("viewport")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(0x101012))
            .track_focus(&self.focus)
            .child(
                live_image(&self.picture)
                    .absolute()
                    .size_full()
                    // At its own pixels: between a resize and its first frame it is cut, never stretched.
                    .object_fit(ObjectFit::None),
            )
            .child(self.follow(cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.pressed(Press::Held, event.position, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, window, cx| {
                if view.press == Press::None {
                    view.moved(event.position, window, cx);
                }
            }))
            .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                let line = window.line_height();
                let lines = event.delta.pixel_delta(line).y / line;
                view.send(Input::Wheel { lines }, cx);
            }))
            .child(self.toolbar(cx))
            .children(self.unwell(cx))
    }
}
