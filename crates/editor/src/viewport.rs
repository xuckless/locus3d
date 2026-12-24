//! The panel that shows the engine's picture at its own size, with a toolbar over it, and says so when the engine
//! is not well. Ported from spikes/viewport/editor/src/viewport.rs.

use locus_protocol::Mode;
use locus_view::{Button as Side, Input};
use parallax::{
    gpui::{
        Bounds, DispatchPhase, Div, FontWeight, KeyUpEvent, Keystroke, LiveImage, Modifiers,
        ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
        MouseUpEvent, ObjectFit, Point, ScrollEvent, canvas, live_image, transparent_black,
    },
    icons::icon,
    prelude::*,
    widgets::{ButtonPart, ControlSize, State, Tooltip},
};

use crate::{
    actions::{Act, Do, steers_game},
    assets::Asset,
    brushes::Brushes,
    editor::warn,
    keys::Keys,
    life::{Happening, Life, Stuck},
    look::{CARD, EDGE, FLOAT, ICON, MARK, SMALL_ICON, Tone, WORDS, mark},
    model::Model,
    panel::dock_panel,
    staging,
};

/// The toolbar's buttons, a list for each group between two lines.
const TOOLBAR: [&[Act]; 2] = [
    &[
        Act::Select,
        Act::Move,
        Act::Rotate,
        Act::Scale,
        Act::Pose,
        Act::Sculpt,
    ],
    &[Act::Play, Act::Pause, Act::Step, Act::Stop],
];

/// The buttons the engine hears of.
const BUTTONS: [(MouseButton, Side); 3] = [
    (MouseButton::Left, Side::Left),
    (MouseButton::Middle, Side::Middle),
    (MouseButton::Right, Side::Right),
];

/// Gives the keys back to the editor while the game plays: one that games don't use, as they do Escape.
const WAY_OUT: &str = "shift-escape";

/// What the view does with the hand, as the engine has it (crates/engine/src/pointer.rs).
const CONTROLS: [(&str, &[(&str, &str)]); 2] = [
    (
        "While editing",
        &[
            ("Click", "Select"),
            ("Drag a handle", "Move, turn or scale, by the tool in use"),
            (
                "Drag, or Alt and drag",
                "Orbit; with Alt also over ground that the brush would shape",
            ),
            ("Shift and drag, or middle drag", "Pan"),
            ("Right drag", "Look around"),
            ("Right button and W A S D", "Fly; Q goes down, E up"),
            ("Wheel", "Zoom towards the pointer"),
            ("F", "Look at the selection"),
            (
                "Y, then drag a joint",
                "Bend an arm or a leg of the chosen model",
            ),
            ("T, then drag", "Shape and paint the ground of a terrain"),
            ("[ and ]", "Make the brush narrower and wider"),
        ],
    ),
    (
        "While the game plays",
        &[
            ("Click in the view", "The game gets the keys"),
            ("Shift+Esc", "The editor has them again"),
            ("F5, F7, F10, F8", "Play, pause, step and stop, at any time"),
        ],
    ),
];

/// Who gets the keys while the view has the focus.
#[derive(Clone, Copy, PartialEq)]
enum Listener {
    /// Its shortcuts. The engine hears the modifiers all the same, as they change what a drag does.
    Editor,
    /// The right button is held.
    Flight,
    Game,
}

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
    keys: Keys,
    /// Where the engine last heard the pointer, in the window.
    pointer: Point<Pixels>,
    brushes: Entity<Brushes>,
    focus: FocusHandle,
    /// Where the editor's actions are heard.
    home: FocusHandle,
    _listening: Subscription,
}

dock_panel!(Viewport, "viewport", "Viewport");

impl Viewport {
    pub fn new(
        model: Entity<Model>,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |view, _, cx| {
            // The game may have stopped.
            view.share_keys(cx);
            cx.notify();
        })
        .detach();
        // The other window gets the releases.
        cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.let_go(window, cx);
                view.leave_keys(cx);
            }
        })
        .detach();
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, |view, window, cx| {
            view.hold(window.modifiers(), cx);
            cx.notify();
        })
        .detach();
        cx.on_blur(&focus, window, |view, _, cx| {
            view.leave_keys(cx);
            cx.notify();
        })
        .detach();
        // Before the editor's own bindings, which would take W for a tool.
        let view = cx.weak_entity();
        let listening = cx.intercept_keystrokes(move |event, window, cx| {
            view.update(cx, |view, cx| view.key_down(&event.keystroke, window, cx))
                .ok();
        });
        Self {
            brushes: cx.new(|cx| Brushes::new(model.clone(), cx)),
            picture: model.read(cx).picture.clone(),
            model,
            bounds: Bounds::default(),
            asked: None,
            held: Vec::new(),
            keys: Keys::default(),
            _listening: listening,
            pointer: Point::default(),
            focus,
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
        self.share_keys(cx);
    }

    /// Ends a drag whose release will not be heard.
    fn let_go(&mut self, window: &Window, cx: &mut Context<Self>) {
        for (button, _) in BUTTONS {
            self.pressed(button, false, self.pointer, window, cx);
        }
    }

    fn listener(&self, cx: &App) -> Listener {
        match self.model.read(cx).known.mode() {
            Some(Mode::Playing) => Listener::Game,
            Some(Mode::Edit) if self.held.contains(&Side::Right) => Listener::Flight,
            _ => Listener::Editor,
        }
    }

    fn key_down(&mut self, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        let listener = self.listener(cx);
        if listener == Listener::Game && Keystroke::parse(WAY_OUT).is_ok_and(|out| out == *stroke) {
            cx.stop_propagation();
            return self.home.focus(window, cx);
        }
        if listener != Listener::Editor && !steers_game(&stroke.key) {
            cx.stop_propagation();
            let input = self.keys.press(stroke);
            self.send_all(input, cx);
        } else if self.keys.is_spent(stroke) {
            cx.stop_propagation();
        }
    }

    fn key_up(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) {
        let input = self.keys.release(stroke);
        self.send_all(input, cx);
    }

    fn hold(&mut self, held: Modifiers, cx: &mut Context<Self>) {
        let inputs = self.keys.hold(&held);
        self.send_all(inputs, cx);
    }

    /// Lets go of the keys that have become the editor's.
    fn share_keys(&mut self, cx: &mut Context<Self>) {
        if self.listener(cx) == Listener::Editor {
            let inputs = self.keys.give_back();
            self.send_all(inputs, cx);
        }
    }

    fn leave_keys(&mut self, cx: &mut Context<Self>) {
        let inputs = self.keys.let_go();
        self.send_all(inputs, cx);
    }

    fn send_all(&self, inputs: impl IntoIterator<Item = Input>, cx: &mut Context<Self>) {
        for input in inputs {
            self.send(input, cx);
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

    fn toolbar(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let model = self.model.read(cx);
        let rate = (model.frames_per_second).map_or("–".into(), |rate| format!("{rate:.0} fps"));
        let button = |act: Act| {
            let row = act.row();
            let home = self.home.clone();
            let on = act.is_on(&model.known);
            let button = switch(row.title, Some(row.icon), on, cx)
                .disabled(!row.possible(&model.known) && !on)
                .on_click(move |_, window, cx| home.dispatch_action(&Do(act), window, cx));
            let tip = match row.key {
                Some(key) => format!("{} ({})", row.title, key.to_uppercase()),
                None => row.title.into(),
            };
            let tip = match row.act {
                Act::Sculpt => format!("{tip}. Alt and drag orbits"),
                _ => tip,
            };
            Tooltip::new(SharedString::from(format!("{}-tip", row.title)), tip).trigger(button)
        };
        let running = model.known.runs();
        let whose_keys =
            (self.listener(cx) == Listener::Game).then(|| match self.focus.is_focused(window) {
                true => "The game has the keys. Shift+Esc gives them back",
                false => "Click in the view to give the game the keys",
            });
        let tools = slip(cx)
            .gap_0p5()
            .children(TOOLBAR.iter().flat_map(|group| {
                (group.iter().map(|act| button(*act).into_any_element()))
                    .chain([line(cx).into_any_element()])
            }))
            .children(staging::steps(&self.model, cx))
            .child(
                div()
                    .min_w_12()
                    .px_1()
                    .text_center()
                    .text_color(Tone::Quiet.of(cx))
                    .child(rate),
            );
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
            .when(Act::Sculpt.is_on(&model.known) && !running, |this| {
                // A row of its own, as only some of the brushes would fit beside the tools.
                this.child(div().w_full().flex().child(self.brushes.clone()))
            })
            .when(Act::Pose.is_on(&model.known) && !running, |this| {
                this.child(staging::poses(&self.model, &self.home, cx))
            })
            .children(staging::seat(&self.model, cx).filter(|_| !running))
            .when(running, |this| {
                this.child(slip(cx).px_2p5().child("Changes made now are lost at Stop"))
            })
            .when_some(model.foreign(), |this, place| {
                let allow = Button::new("trust")
                    .label("Allow")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Small)
                    .on_click({
                        let model = self.model.clone();
                        move |_, window, cx| {
                            if let Err(why) = model.read(cx).allow() {
                                warn(&format!("It can't be allowed: {why}"), window, cx);
                            }
                        }
                    });
                this.child(
                    slip(cx)
                        .gap_2()
                        .pl_2p5()
                        .child(icon("shield-alert").size(SMALL_ICON).color(Tone::Warning.of(cx)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child("This project came from elsewhere. Its scripts could run any program, so none is built or run.")
                                .child(div().text_color(Tone::Quiet.of(cx)).child(place.display().to_string())),
                        )
                        .child(allow),
                )
            })
            .children(whose_keys.map(|words| slip(cx).px_2p5().child(words)))
            .when(model.working, |this| {
                this.child(slip(cx).px_2p5().child("Working…"))
            })
            .when(model.life == Life::WaitedFor, |this| {
                let restart = self.asks(Happening::Restart, "Restart", ButtonVariant::Ghost);
                this.child(
                    slip(cx)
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
                .bg(Tone::Ground.of(cx).opacity(0.85))
                // The toolbar's and the picture's clicks mean nothing now.
                .occlude()
                .child(mark(MARK, cx))
                .child(div().text_lg().child(title))
                .children(about.map(|about: String| {
                    div()
                        .max_w(WORDS * 1.6)
                        .text_sm()
                        .text_center()
                        .text_color(Tone::Quiet.of(cx))
                        .child(about)
                }))
                .child(div().flex().gap_2().children(choices)),
        )
    }
}

impl Render for Viewport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let runs = self.model.read(cx).known.runs();
        div()
            .id("viewport")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(Tone::Ground.of(cx))
            .track_focus(&self.focus)
            .on_key_up(cx.listener(|view, event: &KeyUpEvent, _, cx| {
                view.key_up(&event.keystroke, cx);
            }))
            .on_modifiers_changed(cx.listener(|view, event: &ModifiersChangedEvent, _, cx| {
                view.hold(event.modifiers, cx);
            }))
            .child(
                live_image(&self.picture)
                    .absolute()
                    .size_full()
                    // At its own pixels: between a resize and its first frame it is cut, never stretched.
                    .object_fit(ObjectFit::None),
            )
            .child(self.follow(cx))
            .on_any_mouse_down(cx.listener(|view, event: &MouseDownEvent, window, cx| {
                // The press brings the focus, and with it a Shift held since before, but only after itself.
                view.hold(event.modifiers, cx);
                view.pressed(event.button, true, event.position, window, cx);
            }))
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, window, cx| {
                if view.held.is_empty() {
                    view.moved(event.position, window, cx);
                }
            }))
            // Else what follows the pointer, as the ring of a brush, would stay behind. A game would see a jump.
            .on_hover(cx.listener(|view, over: &bool, _, cx| {
                if !over && view.held.is_empty() && view.listener(cx) == Listener::Editor {
                    view.send(Input::PointerMove { x: -1., y: -1. }, cx);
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
            // So that nobody takes the running game for the scene.
            .when(runs, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_b(CARD)
                        .border(EDGE)
                        .border_color(Tone::Accent.of(cx)),
                )
            })
            .children(staging::guides(&self.model, self.bounds.size, cx).filter(|_| !runs))
            .child(self.toolbar(window, cx))
            .children(self.unwell(cx))
    }
}

/// What floats over the view.
pub fn slip(cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .p_1()
        .rounded(FLOAT)
        .bg(Tone::Float.of(cx))
        .shadow_sm()
        .text_xs()
        // A press on it is not one on the scene.
        .occlude()
}

/// Between two groups of buttons.
pub fn line(cx: &App) -> Div {
    div().w_px().h(ICON).mx_1().bg(Tone::Line.of(cx))
}

/// A button on such a slip for one of several things, of which one is on.
pub fn switch(title: &str, image: Option<&'static str>, on: bool, cx: &App) -> Button {
    let (tone, ground) = match on {
        true => (Tone::Accent.of(cx), Tone::Accent.faint(cx)),
        false => (Tone::Text.of(cx), transparent_black()),
    };
    Button::new(SharedString::from(title.to_string()))
        .when_some(image, |button, image| {
            button.icon(icon(image).size(ICON).color(tone))
        })
        .accessibility_label(title.to_string())
        .part_state(ButtonPart::Surface, State::Selected, move |style| {
            style.bg(ground)
        })
        // The theme's grey would stand out; an impossible one should fall back.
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
}

/// The table of `CONTROLS`, for a dialog.
pub fn controls(cx: &App) -> impl IntoElement + use<> {
    let quiet = Tone::Quiet.of(cx);
    let groups = CONTROLS.map(|(when, rows)| {
        let rows = rows.iter().map(|(hand, what)| {
            div()
                .flex()
                .gap_4()
                .child(div().w(WORDS * 0.8).flex_none().child(*hand))
                .child(div().flex_1().text_color(quiet).child(*what))
        });
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(when))
            .children(rows)
    });
    div().flex().flex_col().gap_4().text_sm().children(groups)
}
