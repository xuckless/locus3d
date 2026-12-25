//! Models made from words or a picture, by whatever makes them: a provider (`Maker`). What it gives goes through the cooker,
//! and into the project's assets with a file beside it that says how it was made and by which licence. One at a time in the
//! background, as each may take minutes and all of a GPU.
//!
//! To add a provider, add a `Maker` for it and a row to `maker`.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{env, thread};

use bevy::image::CompressedImageFormatSupport;
use bevy::prelude::*;
use locus_cook::{Did, Format, keep};
use locus_protocol::{CommandError, Made, MadeState, ModelsMade};
use serde::Deserialize;
use serde_json::json;

use crate::script::{Project, inside};
use crate::{cooked, model, program, trust};

/// Names the person's own program that makes models.
const VARIABLE: &str = "LOCUS_GENERATOR";
/// The project's file that has a stand-in make them.
const FILE: &str = "generator.json";
/// Where a provider works, and what its program says. Both are written anew for each model.
const BENCH: &str = ".locus/making";
const LOG: &str = ".locus/generator.log";
/// How often is looked whether a program has ended, or is to.
const LOOK: Duration = Duration::from_millis(50);

pub fn plugin(app: &mut App) {
    let program = env::var_os(VARIABLE).map(PathBuf::from);
    app.insert_resource(Generator(program))
        .init_resource::<Models>();
}

/// What the machine names as its program.
#[derive(Resource)]
pub struct Generator(pub Option<PathBuf>);

#[derive(Resource, Default)]
pub struct Models {
    /// In the order they were asked for. The thread that makes them lives while one of them is under way.
    list: List,
    /// Since when somebody waits for them.
    waited: Option<Instant>,
}

#[derive(Clone, Default)]
struct List(Arc<Mutex<Vec<Made>>>);

impl List {
    fn lock(&self) -> MutexGuard<'_, Vec<Made>> {
        self.0.lock().expect("nobody panics with it")
    }

    fn state(&self, file: &str) -> Option<MadeState> {
        let list = self.lock();
        let found = list.iter().find(|made| made.file == file);
        found.map(|made| made.state.clone())
    }
}

/// What a provider is to do. Its paths are whole ones.
struct Order<'a> {
    text: &'a str,
    image: Option<PathBuf>,
    /// To be written by it: a .glb file, and if it can the licence of that.
    model: PathBuf,
    licence: PathBuf,
}

trait Maker {
    fn title(&self) -> String;
    /// As others may read it beside the model, so without where it is on this machine.
    fn name(&self) -> String;
    /// Writes the model. It gives up soon after `goes_on` is false.
    fn make(&self, order: &Order, goes_on: &dyn Fn() -> bool) -> Result<(), String>;
}

/// What `generator.json` holds.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Setting {
    /// Nothing is made: the models are in the project already, and this file says which one fits.
    StandIn(String),
}

fn read<T: for<'a> Deserialize<'a>>(file: &Path) -> Result<T, String> {
    let failed = |error: String| format!("{}: {error}", file.display());
    let text = fs::read_to_string(file).map_err(|error| failed(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| failed(error.to_string()))
}

/// Who makes models here. A project can name no program, nor say how one is started.
fn maker(project: &Path, program: Option<&Path>) -> Result<Box<dyn Maker>, String> {
    let file = project.join(FILE);
    if file.exists() {
        let Setting::StandIn(answers) = read(&file)?;
        if !inside(Path::new(&answers)) {
            return Err(format!("{FILE}: {answers:?} is not inside the project"));
        }
        return Ok(Box::new(StandIn {
            project: project.to_owned(),
            answers,
        }));
    }
    let program = program.ok_or(format!(
        "there is nothing here that makes models: name a program of your own, by its whole path, in the variable \
         {VARIABLE}, and start the engine or the editor anew"
    ))?;
    Ok(Box::new(Program {
        program: program::outside(VARIABLE, program, project)?,
        log: project.join(LOG),
    }))
}

/// Takes the models from files of the project, for tests and for work without a provider.
struct StandIn {
    project: PathBuf,
    answers: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    /// The first that fits is taken.
    models: Vec<Written>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    /// It is for words with this in them; "" is in all.
    #[serde(default)]
    to: String,
    #[serde(flatten)]
    does: Does,
    #[serde(default)]
    licence: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Does {
    /// A file, by its path in the project.
    Model(String),
    Fail(String),
}

impl Maker for StandIn {
    fn title(&self) -> String {
        format!("no generator, but the models in {}", self.answers)
    }

    fn name(&self) -> String {
        format!("a stand-in, {}", self.answers)
    }

    fn make(&self, order: &Order, _: &dyn Fn() -> bool) -> Result<(), String> {
        let Script { models } = read(&self.project.join(&self.answers))?;
        let words = order.text.to_lowercase();
        let mut models = models.iter();
        let fits = models.find(|one| words.contains(&one.to.to_lowercase()));
        let fits = fits.ok_or("the stand-in has no model for this")?;
        let model = match &fits.does {
            Does::Model(model) if inside(Path::new(model)) => model,
            Does::Model(model) => return Err(format!("{model:?} is not inside the project")),
            Does::Fail(why) => return Err(why.clone()),
        };
        let copied = fs::copy(self.project.join(model), &order.model);
        copied.map_err(|error| format!("{model}: {error}"))?;
        match &fits.licence {
            Some(licence) => keep(&order.licence, licence.as_bytes()),
            None => Ok(()),
        }
    }
}

/// A program of the person's own. It reads one line of JSON from its input, and writes the files that this names.
struct Program {
    program: PathBuf,
    log: PathBuf,
}

impl Maker for Program {
    fn title(&self) -> String {
        self.program.display().to_string()
    }

    fn name(&self) -> String {
        let name = self.program.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    fn make(&self, order: &Order, goes_on: &dyn Fn() -> bool) -> Result<(), String> {
        let failed = |why: String| format!("{} {why}", self.name());
        let asked = json!({
            "text": order.text, "image": order.image, "model": order.model, "licence": order.licence,
        });
        let start = || {
            let log = File::create(&self.log)?;
            let mut command = Command::new(&self.program);
            command
                // It may look for its own parts where it is started, so not in the project.
                .current_dir(self.program.parent().expect("a file is in a directory"))
                .stdin(Stdio::piped())
                .stdout(log.try_clone()?)
                .stderr(log);
            // What it starts itself ends with it.
            #[cfg(unix)]
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
            program::tie(&mut command);
            command.spawn()
        };
        let mut child = start().map_err(|error| failed(format!("can't be run: {error}")))?;
        let mut input = child.stdin.take().expect("it is piped");
        // One that needs none of it may have ended.
        let _ = writeln!(input, "{asked}");
        drop(input);
        let ended = loop {
            match child.try_wait() {
                Ok(None) if goes_on() => thread::sleep(LOOK),
                Ok(None) => {
                    end(&mut child);
                    return Err("stopped".into());
                }
                ended => break ended,
            }
        };
        let ended = ended.map_err(|error| failed(format!("can't be run: {error}")))?;
        match ended {
            Some(status) if !status.success() => Err(failed(format!(
                "ended with {status}; what it said is in {LOG}"
            ))),
            _ if !order.model.is_file() => {
                Err(failed(format!("wrote no model; what it said is in {LOG}")))
            }
            _ => Ok(()),
        }
    }
}

fn end(child: &mut Child) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Has a model made. `file` counts from the assets and `image` from the project.
pub fn make(
    world: &mut World,
    file: String,
    text: String,
    image: Option<String>,
) -> Result<(), CommandError> {
    let bad = |why: String| Err(CommandError::BadValue(why));
    if !cfg!(feature = "tools") {
        return bad("a finished game makes no models".into());
    }
    if !inside(Path::new(&file)) || !file.ends_with(".glb") {
        return bad(format!(
            "{file:?} is no .glb file in the project's assets, such as \"models/crate.glb\""
        ));
    }
    if text.trim().is_empty() && image.is_none() {
        return bad("there is no text and no image to make it from".into());
    }
    if !trust::is_given(world) {
        return bad(trust::REFUSED.into());
    }
    let (Project(project), Generator(program)) = (world.resource(), world.resource());
    if project.join(model::ASSETS).join(&file).exists() {
        return bad(format!("there is a {file} already: give another name"));
    }
    if let Some(image) = &image
        && !(inside(Path::new(image)) && project.join(image).is_file())
    {
        return bad(format!(
            "there is no picture {image:?} in the project's directory"
        ));
    }
    maker(project, program.as_deref()).map_err(CommandError::BadValue)?;
    let support = world.get_resource::<CompressedImageFormatSupport>();
    let format = support.and_then(|support| cooked::format(support.0));
    let work = Work {
        project: project.clone(),
        program: program.clone(),
        // Without a GPU it is cooked too: that is how a model shows its faults.
        format: format.unwrap_or(Format::Bc7),
        list: world.resource::<Models>().list.clone(),
    };
    let mut models = work.list.lock();
    let mut others = models.iter().filter(|made| made.state.is_open());
    if others.clone().any(|made| made.file == file) {
        return bad(format!("{file} is being made already"));
    }
    let is_idle = others.next().is_none();
    let made = Made {
        file,
        text,
        image,
        state: match is_idle {
            true => MadeState::Working,
            false => MadeState::Waiting,
        },
    };
    models.retain(|other| other.file != made.file);
    models.push(made.clone());
    drop(models);
    if is_idle {
        thread::spawn(move || work.all(made));
    }
    Ok(())
}

/// Stops the making of a model, or forgets one that is no longer made.
pub fn stop(world: &World, file: &str) -> Result<(), CommandError> {
    let mut models = world.resource::<Models>().list.lock();
    let Some(at) = models.iter().position(|made| made.file == file) else {
        let files: Vec<&str> = models.iter().map(|made| &*made.file).collect();
        return Err(CommandError::BadValue(format!(
            "no model {file:?} is being made; there are: {files:?}"
        )));
    };
    match models[at].state {
        // Its thread sees that, and takes it out.
        MadeState::Working | MadeState::Stopping => models[at].state = MadeState::Stopping,
        _ => drop(models.remove(at)),
    }
    Ok(())
}

pub fn list(world: &World) -> ModelsMade {
    let (Project(project), Generator(program)) = (world.resource(), world.resource());
    let (maker, error) = match maker(project, program.as_deref()) {
        Ok(maker) => (Some(maker.title()), None),
        Err(error) => (None, Some(error)),
    };
    ModelsMade {
        maker,
        error,
        models: world.resource::<Models>().list.lock().clone(),
    }
}

/// Whether some are still under way, for one who waits until they are not.
pub fn waits(world: &mut World) -> bool {
    /// Clients wait for an answer for two minutes.
    const LONGEST: Duration = Duration::from_secs(60);
    let mut models = world.resource_mut::<Models>();
    if !models.list.lock().iter().any(|made| made.state.is_open()) {
        models.waited = None;
        return false;
    }
    let since = *models.waited.get_or_insert_with(Instant::now);
    let waits = since.elapsed() < LONGEST;
    if !waits {
        models.waited = None;
    }
    waits
}

/// What the thread has that makes the models.
struct Work {
    project: PathBuf,
    program: Option<PathBuf>,
    format: Format,
    list: List,
}

impl Work {
    /// Makes this one, which is `Working` already, and then the others, until none waits.
    fn all(&self, first: Made) {
        let mut next = Some(first);
        while let Some(made) = next {
            let done = self.one(&made);
            let mut models = self.list.lock();
            let at = models.iter().position(|one| one.file == made.file);
            let at = at.expect("one under way is taken out only here");
            match (&models[at].state, done) {
                (MadeState::Stopping, Err(_)) => drop(models.remove(at)),
                (_, Ok(())) => {
                    info!("{} is made", made.file);
                    models[at].state = MadeState::Done;
                }
                (_, Err(why)) => {
                    warn!("{} can't be made: {why}", made.file);
                    models[at].state = MadeState::Failed(why);
                }
            }
            // In the same moment, or an order that came between would start another thread.
            let mut waiting = models.iter_mut();
            let waiting = waiting.find(|made| made.state == MadeState::Waiting);
            next = waiting.map(|made| {
                made.state = MadeState::Working;
                made.clone()
            });
        }
    }

    fn one(&self, made: &Made) -> Result<(), String> {
        let maker = maker(&self.project, self.program.as_deref())?;
        let bench = self.project.join(BENCH);
        // What an engine that was ended has left.
        if bench.exists() {
            fs::remove_dir_all(&bench).map_err(|error| error.to_string())?;
        }
        fs::create_dir_all(&bench).map_err(|error| error.to_string())?;
        let whole = |file: &str| self.project.join(file).canonicalize();
        let image = made.image.as_deref().map(whole).transpose();
        let bench = bench.canonicalize().map_err(|error| error.to_string())?;
        let order = Order {
            text: &made.text,
            image: image.map_err(|error| error.to_string())?,
            model: bench.join("model.glb"),
            licence: bench.join("licence.txt"),
        };
        let goes_on = || self.list.state(&made.file) == Some(MadeState::Working);
        maker.make(&order, &goes_on)?;
        if !goes_on() {
            return Err("stopped".into());
        }
        let model = fs::read(&order.model).map_err(|error| error.to_string())?;
        let licence = order.licence.is_file();
        let licence = licence.then(|| fs::read_to_string(&order.licence));
        let licence = licence.transpose();
        let licence = licence.map_err(|error| format!("its licence can't be read: {error}"))?;
        self.keep(made, &model, &note(made, &maker.name(), licence))?;
        // It may be large.
        let _ = fs::remove_dir_all(&bench);
        Ok(())
    }

    /// Puts it into the assets, once the cooker can take it.
    fn keep(&self, made: &Made, model: &[u8], note: &str) -> Result<(), String> {
        let name = format!("{}{}", model::ASSETS, made.file);
        let place = self.project.join(&name);
        if place.exists() {
            return Err("somebody else has put a file there by now".into());
        }
        keep(&place, model)?;
        #[cfg(feature = "tools")]
        if let Did::Failed { error } = locus_cook::cook(&self.project, &name, self.format).did {
            let _ = fs::remove_file(&place);
            return Err(format!("what was made is no good model: {error}"));
        }
        keep(&place.with_extension(LICENCE), note.as_bytes())
    }
}

/// What the file is called by that lies beside the model.
const LICENCE: &str = "licence.txt";

fn note(made: &Made, maker: &str, licence: Option<String>) -> String {
    let licence = licence.filter(|licence| !licence.trim().is_empty());
    let licence = licence.unwrap_or(
        "Not known, as its maker says nothing of it. Find out before you pass it on: the terms of the maker, and of \
         the model that it runs, may hold for this file too."
            .into(),
    );
    let image = made.image.as_ref();
    let image = image.map_or(String::new(), |image| {
        format!("From the picture: {image}\n")
    });
    format!(
        "{}\nMade by: {maker}\nFrom the words: {}\n{image}\nLicence, as its maker gives it:\n{}\n",
        made.file,
        made.text.trim(),
        licence.trim()
    )
}
