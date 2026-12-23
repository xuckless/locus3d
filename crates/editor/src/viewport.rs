//! The panel that shows the engine's picture at its own size, with a toolbar of glass over it, and says so when the engine
//! is not well. Ported from spikes/viewport/editor/src/viewport.rs.

use locus_protocol::Mode;
use locus_view::{Button as Side, Input};
use parallax::{
    gpui::{
        BackdropMaterial, Bounds, DispatchPhase, LiveImage, MouseButton, MouseDownEvent,
        MouseExitEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Point, ScrollEvent, canvas,
        live_image, transparent_black,
    },
    icons::icon,
    prelude::*,
    widgets::{ButtonPart, ControlSize, State, Tooltip},
};

use crate::{
    actions::{Act, Do},
    assets::Asset,
    life::{Happening, Life, Stuck},
    model::Model,
    panel::dock_panel,
};

/// The toolbar's buttons, a list for each group between two lines.
const TOOLBAR: [&[Act]; 2] = [
    &[Act::Select, Act::Move, Act::Rotate, Act::Scale],
    &[Act::Play, Act::Pause, Act::Step, Act::Stop],
];

/// The buttons the engine hears of.
const BUTTONS: [(MouseButton, Side); 3] = [
    (MouseButton::Left, Side::Left),
    (MouseButton::Middle, Side::Middle),
    (MouseButton::Right, Side::Right),
];

pub struct Viewport {
    model: Entity<Model>,
    picture: LiveImage,
    /// Where the panel's content is in the window.
    bounds: Bounds<Pixels>,
    /// Which process was last asked for which size, in device pixels.
    asked: Option<(u32, (u32, u32))>,
    /// The buttons that went down on the picture and are not up yet. While there is one, the engine hears the pointer
    /// wherever it is.
    held: Vec<Side>,
    /// Where the engine last heard the pointer, in the window.
    pointer: Point<Pixels>,
    focus: FocusHandle,
    /// Where the editor's actions are heard.
    home: FocusHandle,
}

dock_panel!(Viewport, "viewport", "Viewport");

impl Viewport {
    pub fn new(
        model: Entity<Model>,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // The other window gets the release.
        cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.let_go(window, cx);
            }
        })
        .detach();
        Self {
            picture: model.read(cx).picture.clone(),
            model,
            bounds: Bounds::default(),
            asked: None,
            held: Vec::new(),
            pointer: Point::default(),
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

    fn moved(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        self.pointer = at;
        let (x, y) = self.device(at, window);
        self.send(Input::PointerMove { x, y }, cx);
    }

    /// A button went down on the picture, or came up anywhere.
    fn pressed(
        &mut self,
        button: MouseButton,
        pressed: bool,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, button)) = BUTTONS.iter().find(|(known, _)| *known == button) else {
            return;
        };
        if self.held.contains(button) == pressed {
            return;
        }
        match pressed {
            true => self.held.push(*button),
            false => self.held.retain(|held| held != button),
        }
        self.pointer = at;
        let (x, y) = self.device(at, window);
        let button = *button;
        self.send(
            Input::PointerButton {
                button,
                x,
                y,
                pressed,
            },
            cx,
        );
    }

    /// Ends a drag whose release will not be heard.
    fn let_go(&mut self, window: &Window, cx: &mut Context<Self>) {
        for (button, _) in BUTTONS {
            self.pressed(button, false, self.pointer, window, cx);
        }
    }

    /// Tells the engine the size, and follows a held pointer out of the panel: the window's own listeners hear it
    /// everywhere, an element's only over itself.
    fn follow(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (measured, moving, releasing, leaving) =
            (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                let scale = window.scale_factor();
                measured.update(cx, |view, cx| view.laid_out(bounds, scale, cx));
            },
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    moving.update(cx, |view, cx| {
                        if phase == DispatchPhase::Capture && !view.held.is_empty() {
                            view.moved(event.position, window, cx);
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        releasing.update(cx, |view, cx| {
                            view.pressed(event.button, false, event.position, window, cx);
                        });
                    }
                });
                // While a button is down the pointer stays ours outside of the window too, unless the system takes it.
                window.on_mouse_event(move |_: &MouseExitEvent, _, window, cx| {
                    leaving.update(cx, |view, cx| view.let_go(window, cx));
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
            .when(model.working, |this| {
                this.child(glass().px_2p5().child("Working…"))
            })
            .when(model.life == Life::WaitedFor, |this| {
                let restart = self.asks(Happening::Restart, "Restart", ButtonVariant::Ghost);
                this.child(
                    glass()
                        .gap_2()
                        .pl_2p5()
                        .child("Still not responding")
                        .child(restart.size(ControlSize::Small)),
                )
            })
    }

    /// A button that decides over a process that is not well.
    fn asks(&self, happening: Happening, label: &'static str, variant: ButtonVariant) -> Button {
        let model = self.model.clone();
        Button::new(label)
            .label(label)
            .variant(variant)
            .on_click(move |_, _, cx| {
                model.update(cx, |model, cx| model.happen(happening.clone(), cx));
            })
    }

    /// Over the picture while the engine is not running.
    fn unwell(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let model = self.model.read(cx);
        let (title, about) = match &model.life {
            Life::Running | Life::WaitedFor => return None,
            Life::Starting => ("Starting the engine…", None),
            Life::NotResponding(how) => (
                "The engine is not responding",
                Some(format!(
                    "{} A restart ends it and opens the scene as it was last saved.",
                    match how {
                        Stuck::Frozen => "Its process stands still.",
                        Stuck::Busy =>
                            "It has been busy with one thing for long: heavy work, or a loop without an end.",
                    }
                )),
            ),
            Life::Ended(why) => ("The engine stopped", Some(why.clone())),
        };
        let choices = [
            (Happening::Wait, "Wait", ButtonVariant::Secondary),
            (
                Happening::Restart,
                "Restart the Engine",
                ButtonVariant::Primary,
            ),
        ];
        let choices = (choices.into_iter())
            .filter(|(happening, ..)| model.life.next(happening.clone()).is_some())
            .map(|(happening, label, variant)| self.asks(happening, label, variant));
        let colors = cx.theme().colors;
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
                .child(div().flex().gap_2().children(choices)),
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
            .on_any_mouse_down(cx.listener(|view, event: &MouseDownEvent, window, cx| {
                view.pressed(event.button, true, event.position, window, cx);
            }))
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, window, cx| {
                if view.held.is_empty() {
                    view.moved(event.position, window, cx);
                }
            }))
            .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                let line = window.line_height();
                let lines = event.delta.pixel_delta(line).y / line;
                view.send(Input::Wheel { lines }, cx);
            }))
            .on_drop(cx.listener(|view, asset: &Asset, window, cx| {
                let at = view.device(window.mouse_position(), window);
                let (path, kind) = (asset.path.clone(), asset.kind);
                view.model
                    .update(cx, |model, cx| model.put_at(path, kind, at, cx));
            }))
            .child(self.toolbar(cx))
            .children(self.unwell(cx))
    }
}
