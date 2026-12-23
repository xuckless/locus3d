//! The editor process: docked panels around a view of the engine, which runs as a process of its own.

mod engine;
mod viewport;

use parallax::prelude::*;
use parallax_dock_panels::{
    BasePanel, DockArea, DockLayout, DockPlacement, DockSkin, Panel, PanelEvent, panel_handle,
};
use viewport::{EngineState, Viewport};

/// A panel of text about the viewport. One row of `READOUTS` each.
struct Readout {
    about: &'static About,
    viewport: Entity<Viewport>,
    focus: FocusHandle,
}

struct About {
    name: &'static str,
    title: &'static str,
    at: DockPlacement,
    size: f32,
    lines: fn(&Viewport) -> Vec<String>,
}

const READOUTS: [About; 2] = [
    About {
        name: "engine",
        title: "Engine",
        at: DockPlacement::Left,
        size: 200.,
        lines: |viewport| match &viewport.engine {
            EngineState::Starting(engine) => vec![format!("Process {} is starting", engine.pid)],
            EngineState::Running {
                engine,
                size: (width, height),
                ..
            } => vec![
                format!("Process {}", engine.pid),
                format!("{width} x {height} pixels"),
            ],
            EngineState::Stopped(why) => vec!["Not running".into(), why.clone()],
        },
    },
    About {
        name: "inspector",
        title: "Inspector",
        at: DockPlacement::Right,
        size: 220.,
        lines: |viewport| {
            let picked = viewport.picked.as_deref();
            vec![picked.unwrap_or("Click a cube to pick it").to_string()]
        },
    },
];

impl Render for Readout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = (self.about.lines)(self.viewport.read(cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .text_sm()
            .children(lines)
    }
}

impl EventEmitter<PanelEvent> for Readout {}

impl Focusable for Readout {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BasePanel for Readout {
    fn panel_name(&self) -> &'static str {
        self.about.name
    }
}

impl Panel for Readout {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.about.title
    }
}

struct Editor {
    docks: Entity<DockArea>,
}

impl Editor {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        parallax_dock_panels::init(cx);
        let viewport = cx.new(Viewport::new);
        let (docks, _) = DockSkin::dock_area("editor", Some(1), window, cx);
        docks.update(cx, |docks, cx| {
            let center = DockLayout::tabs().panel_view(panel_handle(viewport.clone()), cx);
            docks.set_center(center, window, cx);
            for about in &READOUTS {
                let readout = cx.new(|cx| {
                    cx.observe(&viewport, |_, _, cx| cx.notify()).detach();
                    Readout {
                        about,
                        viewport: viewport.clone(),
                        focus: cx.focus_handle(),
                    }
                });
                let layout = DockLayout::tabs().panel_view(panel_handle(readout), cx);
                docks.set_dock(about.at, layout, window, cx);
                docks.set_dock_size(about.at, px(about.size), window, cx);
            }
        });
        Self { docks }
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.docks.clone())
    }
}

fn main() -> Result<(), parallax::Error> {
    env_logger::Builder::from_env(
        env_logger::Env::default()
            .default_filter_or("warn,viewport_editor=info,gpui_renderer_wgpu=info"),
    )
    .init();
    parallax::app_fixed("Locus viewport spike", Editor::new)
}
