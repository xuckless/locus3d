//! Cooks the models that are shown, beside the game.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use bevy::asset::AssetTrackingSystems;
use bevy::prelude::*;
use locus_cook::{Did, Format, Report, Source};

use crate::player::is_packed;
use crate::preview::Drawing;
use crate::script::Project;
use crate::{instance, model};

pub struct Kitchen {
    project: PathBuf,
    format: Format,
    /// Files to be cooked, by their paths in the project.
    orders: Sender<String>,
}

impl Kitchen {
    pub fn open(app: &mut App, format: Format) -> Option<Self> {
        let world = app.world();
        let project = world.resource::<Project>().0.clone();
        if is_packed(&project) {
            return None;
        }
        let draws = world.contains_resource::<Drawing>();
        let (orders, asked) = channel();
        let (tell, done) = channel();
        let kitchen = Self {
            project: project.clone(),
            format,
            orders,
        };
        // One that is there for a single picture would end before a model is cooked.
        if !draws {
            thread::spawn(move || work(project, format, asked, tell));
            app.insert_resource(Done {
                reports: Mutex::new(done),
                ready: Vec::new(),
            });
            let after_loading = serve.after(AssetTrackingSystems);
            app.add_systems(PreUpdate, after_loading.before(instance::refresh));
        }
        Some(kitchen)
    }

    /// What was cooked from exactly this. If there is nothing, it is ordered.
    pub fn find(&self, path: &Path, bytes: &[u8]) -> Option<(PathBuf, Vec<u8>)> {
        let file = path.strip_prefix(&self.project).ok()?.to_str()?;
        // One that is broken is better explained by the loader.
        let source = Source::open(&self.project, file, bytes).ok()?;
        let cooked = source.cooked(&self.project, self.format);
        match fs::read(&cooked) {
            Ok(bytes) => Some((cooked, bytes)),
            Err(_) => {
                // Fails only when the engine is about to end.
                let _ = self.orders.send(file.into());
                None
            }
        }
    }
}

/// Cooks what is asked for, one after the other, with a part of the machine that a game can spare.
fn work(project: PathBuf, format: Format, asked: Receiver<String>, tell: Sender<Report>) {
    let threads = thread::available_parallelism().map_or(1, |all| all.get().div_ceil(4));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let pool = match pool {
        Ok(pool) => pool,
        Err(error) => return warn!("models are not cooked: {error}"),
    };
    for file in asked {
        let report = pool.install(|| locus_cook::cook(&project, &file, format));
        if tell.send(report).is_err() {
            return;
        }
    }
}

#[derive(Resource)]
struct Done {
    reports: Mutex<Receiver<Report>>,
    /// Those to be shown, once what they take the place of is there.
    ready: Vec<String>,
}

fn serve(world: &mut World) {
    let mut done = world.resource_mut::<Done>();
    let Done { reports, ready } = &mut *done;
    for Report { file, did } in reports.get_mut().expect("nobody panics with it").try_iter() {
        match did {
            Did::Fresh { .. } | Did::Cooked { .. } => {
                info!("{file} is cooked");
                ready.push(file);
            }
            Did::Failed { error } => warn!("{file} can't be cooked: {error}"),
        }
    }
    let ready = std::mem::take(ready);
    let waiting = ready
        .into_iter()
        .filter(|file| !model::swap(world, file))
        .collect();
    world.resource_mut::<Done>().ready = waiting;
}
