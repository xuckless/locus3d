//! The shown material on a sphere, drawn by the engine anew when the material or one of its pictures changes.

use std::{path::Path, sync::Arc, time::SystemTime};

use locus_protocol::{Command, Reply};
use parallax::{
    gpui::{RenderImage, img},
    prelude::*,
};
use serde_json::Value;

use crate::{assets::thumbnail, look::INNER, model::Model, project::ASSETS};

/// How wide it is, and at most how many pixels.
const WIDE: Pixels = px(128.);
const MOST: u32 = 256;

/// The file, what the engine has of it, and when each of its pictures changed.
type Look = (String, Value, Vec<Option<SystemTime>>);

pub struct Ball {
    model: Entity<Model>,
    picture: Option<Arc<RenderImage>>,
    /// What `picture` shows, or why there is none.
    of: Option<Look>,
    /// Whether one is being drawn. What changes meanwhile is drawn after it.
    drawing: bool,
}

impl Ball {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            picture: None,
            of: None,
            drawing: false,
        }
    }

    fn show(&mut self, picture: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        if let Some(old) = std::mem::replace(&mut self.picture, picture) {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    fn now(&self, cx: &App) -> Option<Look> {
        let model = self.model.read(cx);
        let file = model.known.material.as_ref()?.file.clone();
        let value = model.known.materials.as_ref()?.value.clone()?;
        let named = value["pictures"].as_object()?.values();
        let pictures = named.filter_map(|name| {
            let path = Path::new(ASSETS).join(name.as_str()?);
            let mut files = model.files.files.iter();
            Some(files.find(|file| file.path == path)?.changed)
        });
        let pictures = pictures.collect();
        Some((file, value, pictures))
    }

    /// Drawing the panel asks for it, so a hidden one costs nothing.
    fn draw(&mut self, cx: &mut Context<Self>) {
        let now = self.now(cx);
        if self.drawing || now == self.of {
            return;
        }
        let file = |look: &Option<Look>| look.as_ref().map(|(file, ..)| file.clone());
        if file(&now) != file(&self.of) {
            self.show(None, cx);
        }
        self.of = now;
        let Some(file) = file(&self.of) else {
            return;
        };
        let preview = Command::Preview {
            file: format!("{ASSETS}/{file}"),
        };
        let drawn = self.model.read(cx).quietly(preview, None);
        self.drawing = true;
        cx.spawn(async move |ball, cx| {
            let path = match drawn.await {
                Some(Ok(Reply::Picture(path))) => Some(path),
                _ => None,
            };
            let read = cx
                .background_executor()
                .spawn(async move { path.and_then(|path| thumbnail(&path, MOST)) });
            let picture = read.await;
            ball.update(cx, |ball, cx| {
                ball.drawing = false;
                ball.show(picture, cx);
            })
        })
        .detach();
    }
}

impl Render for Ball {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draw(cx);
        div()
            .flex()
            .justify_center()
            .h(WIDE)
            .children((self.picture.clone()).map(|picture| img(picture).size(WIDE).rounded(INNER)))
    }
}
