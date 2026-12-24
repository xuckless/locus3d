//! The game's words in the languages that it knows: a file of Fluent messages for each in the project's `locales/`, such as
//! `de.ftl`. What a language lacks is said in the first of English and the others. The language is the player's own setting
//! and no part of a saved game; a replay is played in the one it was recorded in.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use bevy::prelude::*;
use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast::Entry;
use locus_protocol::{CommandError, Level};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unic_langid::LanguageIdentifier;

use crate::edit::History;
use crate::instance::{Stamp, stamp};
use crate::interface::Label;
use crate::scene::{file_error, write_whole};
use crate::script::{Project, own_files};
use crate::{Screen, replay, server};

const DIRECTORY: &str = "locales";
const ENDING: &str = "ftl";
const OWN_FILE: &str = "language.user.json";
/// Said where a language lacks something, if there is a file of it.
const FALLBACK: &str = "en";

struct Tongue {
    bundle: FluentBundle<FluentResource>,
    keys: BTreeSet<String>,
}

#[derive(Resource, Default)]
struct Words {
    /// By their files' names without the ending, each in the last version that made sense.
    tongues: BTreeMap<String, (Stamp, Option<Tongue>)>,
    /// What is wrong with a file now.
    troubles: BTreeMap<String, String>,
    wanted: Wanted,
    /// The player's file, as it was read.
    own: Stamp,
    /// That of a game that is recorded or replayed.
    lent: Option<String>,
    /// That of the system. Only who plays has one that says anything: elsewhere it has to be the same on every machine.
    system: Option<String>,
}

/// What the player's file holds. None: that of the system.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Wanted {
    language: Option<String>,
}

pub fn plugin(app: &mut App) {
    let system = match app.world().resource::<Screen>() {
        Screen::Window => sys_locale::get_locale(),
        Screen::Editor | Screen::Headless | Screen::NoGpu => None,
    };
    app.insert_resource(Words {
        system,
        ..default()
    })
    .add_systems(Startup, refresh)
    .add_systems(PreUpdate, refresh.before(crate::execute::work));
}

fn parse(name: &str, text: String) -> Result<Tongue, String> {
    let language: LanguageIdentifier = name.parse().map_err(|_| {
        format!("{name:?} is no language; a file is called as such as \"de.{ENDING}\" or \"pt-BR.{ENDING}\"")
    })?;
    let resource = FluentResource::try_new(text).map_err(|(resource, errors)| {
        let error = &errors[0];
        let line = resource.source()[..error.pos.start].matches('\n').count() + 1;
        format!("line {line}: {}", error.kind)
    })?;
    let keys = resource.entries().filter_map(|entry| match entry {
        Entry::Message(message) if message.value.is_some() => Some(message.id.name.to_owned()),
        _ => None,
    });
    let keys = keys.collect();
    let mut bundle = FluentBundle::new_concurrent(vec![language]);
    // The marks around what is put in are for texts of two directions, and fonts show them as boxes.
    bundle.set_use_isolating(false);
    (bundle.add_resource(resource)).map_err(|errors| errors[0].to_string())?;
    Ok(Tongue { bundle, keys })
}

/// Reads the files anew that changed.
fn refresh(world: &mut World) {
    let project = world.resource::<Project>().0.clone();
    let own = own_files(world).to_owned();
    let found = fs::read_dir(project.join(DIRECTORY)).into_iter().flatten();
    let name = |entry: fs::DirEntry| {
        let path = entry.path();
        let is_one = path.extension().is_some_and(|ending| ending == ENDING);
        is_one.then(|| path.file_stem()?.to_str().map(str::to_owned))?
    };
    let names: BTreeSet<String> = found.flatten().filter_map(name).collect();
    let mut told = Vec::new();
    let mut words = world.resource_mut::<Words>();
    words.tongues.retain(|name, _| names.contains(name));
    words.troubles.retain(|name, _| names.contains(name));
    for name in names {
        let file = format!("{DIRECTORY}/{name}.{ENDING}");
        let now = stamp(&project, &file);
        if words
            .tongues
            .get(&name)
            .is_some_and(|(stamp, _)| *stamp == now)
        {
            continue;
        }
        let text = fs::read_to_string(project.join(&file)).map_err(|error| error.to_string());
        let tongue = text.and_then(|text| parse(&name, text));
        words.troubles.remove(&name);
        if let Err(trouble) = &tongue {
            words.troubles.insert(name.clone(), trouble.clone());
            told.push((file, format!("{trouble}. It stays as it was")));
        }
        let (stamp, known) = words.tongues.entry(name).or_default();
        *stamp = now;
        *known = tongue.ok().or(known.take());
    }
    let now = stamp(&own, OWN_FILE);
    if words.own != now {
        words.own = now;
        let read = fs::read_to_string(own.join(OWN_FILE)).unwrap_or_default();
        words.wanted = serde_json::from_str(&read).unwrap_or_default();
    }
    for (file, trouble) in told {
        server::say(world, Level::Error, &file, trouble);
    }
}

/// Of those there are, the one that a wish comes nearest to: "de-AT" is content with "de".
fn nearest(words: &Words, wish: &str) -> Option<String> {
    let wish = wish.replace('_', "-");
    let first = wish.split('-').next()?;
    let mut names = words.tongues.keys();
    (names.clone().find(|name| **name == wish))
        .or_else(|| names.clone().find(|name| *name == first))
        .or_else(|| names.find(|name| name.split('-').next() == Some(first)))
        .cloned()
}

fn fallback(words: &Words) -> Option<String> {
    nearest(words, FALLBACK).or_else(|| words.tongues.keys().next().cloned())
}

/// The one that is spoken.
pub fn current(world: &World) -> Option<String> {
    let words = world.resource::<Words>();
    let wanted = words.lent.clone().or_else(|| words.wanted.language.clone());
    let wish = wanted.or_else(|| words.system.clone());
    let found = wish.and_then(|wish| nearest(words, &wish));
    found.or_else(|| fallback(words))
}

/// The one that is spoken, and all there are.
pub fn languages(world: &World) -> (Option<String>, Vec<String>) {
    let words = world.resource::<Words>();
    (current(world), words.tongues.keys().cloned().collect())
}

/// A message in the player's language, else in the fallback. None if both lack it.
pub fn say(world: &World, key: &str, with: &BTreeMap<String, Value>) -> Option<String> {
    let words = world.resource::<Words>();
    let mut args = FluentArgs::new();
    for (name, value) in with {
        let value: FluentValue = match value {
            Value::Number(number) => number.as_f64().unwrap_or_default().into(),
            Value::String(text) => text.clone().into(),
            other => other.to_string().into(),
        };
        args.set(name.clone(), value);
    }
    let names = [current(world), fallback(words)];
    names.into_iter().flatten().find_map(|name| {
        let (_, tongue) = words.tongues.get(&name)?;
        let bundle = &tongue.as_ref()?.bundle;
        let pattern = bundle.get_message(key)?.value()?;
        // What is missing in it is named in its place.
        let text = bundle.format_pattern(pattern, Some(&args), &mut Vec::new());
        Some(text.into_owned())
    })
}

/// For a script: the message, or the key itself where no language has it.
pub fn translate(world: &World, key: &str, with: &str) -> Result<String, CommandError> {
    let with = serde_json::from_str(with);
    let with = with.map_err(|error| CommandError::BadValue(format!("values: {error}")))?;
    Ok(say(world, key, &with).unwrap_or_else(|| key.into()))
}

/// What a translator still has to do, and which files are broken.
pub fn missing(world: &mut World) -> Vec<String> {
    let mut labels = world.query::<&Label>();
    let mut keys: BTreeSet<String> = labels.iter(world).map(|label| label.key.clone()).collect();
    keys.remove("");
    let words = world.resource::<Words>();
    let tongue = |name: &String| {
        words
            .tongues
            .get(name)
            .and_then(|(_, tongue)| tongue.as_ref())
    };
    if let Some(tongue) = fallback(words).as_ref().and_then(tongue) {
        keys.extend(tongue.keys.iter().cloned());
    }
    let broken = words.troubles.iter();
    let broken = broken.map(|(name, trouble)| format!("{DIRECTORY}/{name}.{ENDING}: {trouble}"));
    let lacking = words.tongues.keys().filter_map(|name| {
        let known = &tongue(name)?.keys;
        let lacks: Vec<&str> = keys.difference(known).map(String::as_str).collect();
        (!lacks.is_empty())
            .then(|| format!("{DIRECTORY}/{name}.{ENDING} lacks {}", lacks.join(", ")))
    });
    let none = (words.tongues.is_empty() && !keys.is_empty())
        .then(|| format!("there is no file in {DIRECTORY}/, such as {DIRECTORY}/en.{ENDING}"));
    broken.chain(lacking).chain(none).collect()
}

/// The `UseLanguage` command: for this player, until another is chosen. None: that of the system.
pub fn choose(world: &mut World, language: Option<String>) -> Result<(), CommandError> {
    let words = world.resource::<Words>();
    if let Some(wish) = &language
        && nearest(words, wish).is_none()
    {
        let known: Vec<&String> = words.tongues.keys().collect();
        return Err(CommandError::BadValue(format!(
            "there is no {DIRECTORY}/{wish}.{ENDING}; there are {known:?}"
        )));
    }
    // Boxes are now as wide as other words are.
    world.resource_mut::<History>().revision += 1;
    if replay::is_on(world) {
        world.resource_mut::<Words>().lent = language;
        return Ok(());
    }
    let path = own_files(world).join(OWN_FILE);
    let wanted = Wanted { language };
    let text = serde_json::to_string(&wanted).expect("plain data");
    write_whole(&path, &text).map_err(|error| file_error(&path, error))?;
    let now = stamp(own_files(world), OWN_FILE);
    let mut words = world.resource_mut::<Words>();
    (words.wanted, words.own) = (wanted, now);
    Ok(())
}

/// For a game that is recorded or replayed: speaks this language, whatever the player's is, until it is lent None.
pub fn lend(world: &mut World, language: Option<String>) {
    world.resource_mut::<Words>().lent = language;
}
