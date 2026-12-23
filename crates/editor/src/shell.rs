//! What outlives a window: the project that is open, with its engine, and the list of those that were. The window shows
//! the editor, or the start screen when no project is open.

use std::path::{Path, PathBuf};

use parallax::{gpui::EntityId, prelude::*};

use crate::{
    editor::{After, Editor},
    model::Model,
    project::Recent,
    start::Start,
};

pub struct Shell {
    /// The engine.
    pub binary: PathBuf,
    pub open: Option<Entity<Model>>,
    pub recent: Recent,
}

impl Shell {
    pub fn new(binary: PathBuf) -> Self {
        Self {
            binary,
            open: None,
            recent: Recent::load(),
        }
    }

    /// Ends the engine of the open project, if there is one, and starts one in this. Unsaved changes are asked about
    /// before. The window tells which GPU the engine has to use.
    pub fn start(
        &mut self,
        project: PathBuf,
        scene: Option<PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.close(cx);
        let scene = scene.or_else(|| self.recent.scene(&project));
        self.saw(&project, scene.as_deref());
        let gpu = window.gpu_specs().map(|gpu| gpu.device_name);
        let binary = self.binary.clone();
        let model = cx.new(|cx| Model::new(binary, project, scene, gpu, cx));
        cx.observe(&model, |shell, model, cx| {
            let model = model.read(cx);
            shell.saw(&model.project, model.scene());
        })
        .detach();
        self.open = Some(model);
        cx.notify();
    }

    fn saw(&mut self, project: &Path, scene: Option<&Path>) {
        if let Err(error) = self.recent.saw(project, scene) {
            log::warn!("the list of projects was not saved: {error}");
        }
    }

    /// Back to the start screen.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(model) = self.open.take() {
            model.update(cx, |model, _| model.leave());
        }
        cx.notify();
    }

    pub fn unsaved(&self, cx: &App) -> bool {
        (self.open.as_ref()).is_some_and(|model| model.read(cx).known.unsaved())
    }
}

/// What a new window begins with.
pub enum Opening {
    Nothing,
    Project {
        project: PathBuf,
        scene: Option<PathBuf>,
    },
    /// A question about the project that is open.
    Asking(After),
}

enum Face {
    Start(Entity<Start>),
    Editor(Entity<Editor>),
}

/// The window's content.
pub struct Desk {
    /// The model that `face` shows.
    shown: Option<EntityId>,
    face: Face,
}

impl Desk {
    pub fn new(
        shell: Entity<Shell>,
        opening: Opening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let asking = match opening {
            Opening::Nothing => None,
            Opening::Project { project, scene } => {
                shell.update(cx, |shell, cx| shell.start(project, scene, window, cx));
                None
            }
            Opening::Asking(after) => Some(after),
        };
        cx.observe_in(&shell, window, |desk, shell, window, cx| {
            let open = shell.read(cx).open.as_ref().map(Entity::entity_id);
            if desk.shown != open {
                (desk.shown, desk.face) = Self::face(&shell, window, cx);
                cx.notify();
            }
        })
        .detach();
        let (shown, face) = Self::face(&shell, window, cx);
        if let (Some(after), Face::Editor(editor)) = (asking, &face) {
            // Dialogs open in `Root`, which the window has only after this.
            let editor = editor.clone();
            window.defer(cx, move |window, cx| {
                editor.update(cx, |editor, cx| editor.guard(after, window, cx));
            });
        }
        Self { shown, face }
    }

    fn face(
        shell: &Entity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<EntityId>, Face) {
        let shell = shell.clone();
        match shell.read(cx).open.clone() {
            Some(model) => (
                Some(model.entity_id()),
                Face::Editor(cx.new(|cx| Editor::new(shell, model, window, cx))),
            ),
            None => (
                None,
                Face::Start(cx.new(|cx| Start::new(shell, window, cx))),
            ),
        }
    }
}

impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().map(|this| match &self.face {
            Face::Start(start) => this.child(start.clone()),
            Face::Editor(editor) => this.child(editor.clone()),
        })
    }
}
