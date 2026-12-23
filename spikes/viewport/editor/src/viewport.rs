//! The panel that shows the engine: its picture at its own size, a toolbar of glass over it, and what to do when the
//! engine is gone.

use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use parallax::{
    gpui::{
        BackdropMaterial, Bounds, LiveImage, MouseButton, MouseDownEvent, MouseMoveEvent,
        MouseUpEvent, Point, ScrollEvent, canvas, live_image,
    },
    prelude::*,
};
use parallax_dock_panels::{BasePanel, Panel, PanelEvent};
use viewport_wire::Input;

use crate::engine::{Engine, EngineNews};

pub enum EngineState {
    /// The process runs and no frame has come.
    Starting(Engine),
    Running {
        engine: Engine,
        per_second: f32,
        size: (u32, u32),
    },
    /// Why, for a person.
    Stopped(String),
}

pub struct Viewport {
    pub engine: EngineState,
    pub picked: Option<String>,
    picture: LiveImage,
    news: UnboundedSender<EngineNews>,
    /// Where the panel's content is in the window.
    bounds: Bounds<Pixels>,
    /// The size the engine was last asked for, in device pixels.
    asked: Option<(u32, u32)>,
    focus: FocusHandle,
}

impl Viewport {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (news, mut heard) = unbounded();
        cx.spawn(async move |viewport, cx| {
            while let Some(news) = heard.next().await {
                if viewport
                    .update(cx, |viewport, cx| viewport.hear(news, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        let picture = LiveImage::new();
        Self {
            engine: start(&picture, &news),
            picked: None,
            picture,
            news,
            bounds: Bounds::default(),
            asked: None,
            focus: cx.focus_handle(),
        }
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.engine = start(&self.picture, &self.news);
        (self.asked, self.picked) = (None, None);
        cx.notify();
    }

    fn hear(&mut self, news: EngineNews, cx: &mut Context<Self>) {
        match news {
            EngineNews::Picked(cube) => self.picked = cube,
            EngineNews::Ended(why) => {
                log::warn!("the engine is gone. {why}");
                self.engine = EngineState::Stopped(why);
            }
            EngineNews::Frames { per_second, size } => {
                let before =
                    std::mem::replace(&mut self.engine, EngineState::Stopped(String::new()));
                self.engine = match before {
                    EngineState::Starting(engine) | EngineState::Running { engine, .. } => {
                        EngineState::Running {
                            engine,
                            per_second,
                            size,
                        }
                    }
                    stopped => stopped,
                };
            }
        }
        cx.notify();
    }

    fn send(&mut self, input: Input) {
        match &mut self.engine {
            EngineState::Starting(engine) | EngineState::Running { engine, .. } => {
                engine.input(input);
            }
            EngineState::Stopped(_) => {}
        }
    }

    /// The panel was laid out: the engine draws at its size.
    fn laid_out(&mut self, bounds: Bounds<Pixels>, scale: f32) {
        self.bounds = bounds;
        let side = |length: Pixels| ((f32::from(length) * scale).round() as u32).max(1);
        let size = (side(bounds.size.width), side(bounds.size.height));
        if self.asked != Some(size) {
            self.asked = Some(size);
            let (width, height) = size;
            self.send(Input::Resize { width, height });
        }
    }

    fn device(&self, at: Point<Pixels>, window: &Window) -> (f32, f32) {
        let at = (at - self.bounds.origin) * window.scale_factor();
        (at.x.into(), at.y.into())
    }

    fn button(&mut self, at: Point<Pixels>, pressed: bool, window: &Window) {
        let (x, y) = self.device(at, window);
        self.send(Input::PointerButton { x, y, pressed });
    }

    fn toolbar(&self) -> impl IntoElement + use<> {
        let status = match &self.engine {
            EngineState::Starting(_) => "Starting".to_string(),
            EngineState::Running { per_second, .. } => format!("{per_second:.0} frames/s"),
            EngineState::Stopped(_) => "Stopped".to_string(),
        };
        div()
            .absolute()
            .top_3()
            .left_3()
            .flex()
            .gap_4()
            .px_4()
            .py_2()
            .rounded(px(14.))
            .text_sm()
            .text_color(rgb(0xffffff))
            .backdrop(BackdropMaterial::glass())
            // A press on the toolbar is not one on the scene.
            .occlude()
            .children(["Select", "Move", "Rotate", "Scale"])
            .child(status)
    }

    fn stopped(&self, why: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .text_color(rgb(0xffffff))
            .child("The engine stopped")
            .child(div().text_sm().child(why.to_string()))
            .child(
                Button::new("restart")
                    .label("Restart the engine")
                    .on_click(cx.listener(|viewport, _, _, cx| viewport.restart(cx))),
            )
    }
}

fn start(picture: &LiveImage, news: &UnboundedSender<EngineNews>) -> EngineState {
    match Engine::start(picture.clone(), news.clone()) {
        Ok(engine) => EngineState::Starting(engine),
        Err(error) => EngineState::Stopped(format!("It did not start: {error}")),
    }
}

impl Render for Viewport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = cx.entity();
        // One picture pixel on one screen pixel, whatever the panel's size is by now: while the engine catches up with
        // a resize its last frame is cut or leaves a margin, and is never stretched.
        let scale = window.scale_factor();
        let picture = self.picture.size().map(|size| {
            live_image(&self.picture)
                .absolute()
                .top_0()
                .left_0()
                .w(px(size.width.0 as f32 / scale))
                .h(px(size.height.0 as f32 / scale))
        });
        let stopped = match &self.engine {
            EngineState::Stopped(why) => Some(self.stopped(why, cx)),
            EngineState::Starting(_) | EngineState::Running { .. } => None,
        };
        div()
            .id("viewport")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x15181e))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let scale = window.scale_factor();
                        viewport.update(cx, |viewport, _| viewport.laid_out(bounds, scale));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(picture)
            .child(self.toolbar())
            .children(stopped)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|viewport, event: &MouseDownEvent, window, _| {
                    viewport.button(event.position, true, window);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|viewport, event: &MouseUpEvent, window, _| {
                    viewport.button(event.position, false, window);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|viewport, event: &MouseUpEvent, window, _| {
                    viewport.button(event.position, false, window);
                }),
            )
            .on_mouse_move(cx.listener(|viewport, event: &MouseMoveEvent, window, _| {
                let (x, y) = viewport.device(event.position, window);
                viewport.send(Input::PointerMove { x, y });
            }))
            .on_scroll(cx.listener(|viewport, event: &ScrollEvent, window, _| {
                let line = window.line_height();
                let lines = event.delta.pixel_delta(line).y / line;
                viewport.send(Input::Wheel { lines });
            }))
    }
}

impl EventEmitter<PanelEvent> for Viewport {}

impl Focusable for Viewport {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BasePanel for Viewport {
    fn panel_name(&self) -> &'static str {
        "viewport"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for Viewport {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Viewport"
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
