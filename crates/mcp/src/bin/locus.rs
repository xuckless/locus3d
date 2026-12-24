//! The command line for agents and people without MCP: one command, or a playtest from a file.

use std::fs;
use std::io::{self, Write};
use std::process::ExitCode;

use locus_mcp::command;
use locus_mcp::engine::{Engines, Life, program};
use locus_project::{Language, RUST, TARGETS, TYPESCRIPT, Wish};
use locus_protocol::Command;
use serde::Deserialize;
use serde_json::{Value, json};

const USAGE: &str = "usage:
  locus new <directory> [--rust]       make a project, with its first script in TypeScript or in Rust
  locus types                          write the project's locus.d.ts again, after an engine update
  locus cook [--target <system>]       make the changed models quick to load, for this system or linux, windows or android
  locus package [--target <system>] [--out <directory>] [--trial] [--key <keystore>]
                                       make a finished game for linux, windows, android or android-x86_64; as a trial it
                                       takes commands, and a keystore signs an APK that is given away
  locus tools [command]                the commands; of one, the schema of its arguments
  locus do [--engine <socket>] <json>  send one command, for example '{\"do\": \"status\"}'
  locus start [scene]                  start a headless engine that stays until quit
  locus run <file>                     play a file of commands against a fresh headless engine";

/// How far a number may be from the expected one, unless its line says otherwise.
const WITHIN: f64 = 0.001;

/// A line of a playtest that expects something of its reply. A line without is the command alone.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expecting {
    command: Value,
    expect: Value,
    within: Option<f64>,
}

/// Whether the reply has everything expected: objects may hold more, lists must be as long.
fn holds(reply: &Value, expected: &Value, within: f64) -> bool {
    match (reply, expected) {
        (Value::Object(reply), Value::Object(expected)) => expected.iter().all(|(key, value)| {
            reply
                .get(key)
                .is_some_and(|found| holds(found, value, within))
        }),
        (Value::Array(reply), Value::Array(expected)) => {
            reply.len() == expected.len()
                && reply.iter().zip(expected).all(|(a, b)| holds(a, b, within))
        }
        (Value::Number(a), Value::Number(b)) => {
            a == b
                || a.as_f64()
                    .zip(b.as_f64())
                    .is_some_and(|(a, b)| (a - b).abs() <= within)
        }
        _ => reply == expected,
    }
}

fn send(engines: &Engines, command: Value) -> Result<Value, String> {
    let command: Command = serde_json::from_value(command)
        .map_err(|error| format!("not a command: {error}. See `locus tools`."))?;
    Ok(json!(engines.send(command)?))
}

fn play(engines: &Engines, line: &str) -> Result<(), String> {
    let line: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let (command, expected) = if line.get("do").is_some() {
        (line, None)
    } else {
        let line: Expecting = serde_json::from_value(line)
            .map_err(|error| format!("neither a command nor one with `expect`: {error}"))?;
        let within = line.within.unwrap_or(WITHIN);
        (line.command, Some((line.expect, within)))
    };
    let reply = send(engines, command)?;
    println!("{reply}");
    match expected {
        Some((expected, within)) if !holds(&reply, &expected, within) => {
            Err(format!("expected {expected} within {within}, got {reply}"))
        }
        _ => Ok(()),
    }
}

fn tools() {
    let mut text = String::new();
    for described in command::all() {
        let required = described.input["required"].as_array();
        let arguments: Vec<String> = described.input["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, _)| {
                let needed = required.is_some_and(|r| r.iter().any(|field| field == name));
                format!("{name}{}", if needed { "" } else { "?" })
            })
            .collect();
        text += &format!(
            "{} ({})\n    {}\n",
            described.name,
            arguments.join(", "),
            described.description.replace('\n', " ")
        );
    }
    // Fails when the reader has seen enough, as `head` has: no reason to complain.
    let _ = io::stdout().write_all(text.as_bytes());
}

fn new(directory: &str, language: &Language) -> Result<(), String> {
    locus_project::create(directory.as_ref(), language, &program()?)
        .map_err(|error| error.to_string())?;
    println!(
        "{directory} is ready. AGENTS.md says how to work in it; `locus run playtest.jsonl` there plays it."
    );
    Ok(())
}

fn cook(target: Option<&str>) -> Result<(), String> {
    let done = locus_project::cook(&program()?, ".".as_ref(), target);
    match done.map_err(|error| error.to_string())? {
        true => Ok(()),
        false => Err("not all was cooked".into()),
    }
}

fn package(mut args: &[&str]) -> Result<(), String> {
    let mut wish = Wish {
        target: &TARGETS[0],
        out: None,
        trial: false,
        key: None,
    };
    loop {
        args = match args {
            [] => break,
            ["--trial", rest @ ..] => {
                wish.trial = true;
                rest
            }
            ["--target", name, rest @ ..] => {
                let known = TARGETS.iter().find(|target| target.name == *name);
                wish.target = known.ok_or_else(|| {
                    let names = TARGETS.each_ref().map(|target| target.name).join(", ");
                    format!("there is no target {name:?}, only {names}")
                })?;
                rest
            }
            ["--out", place, rest @ ..] => {
                wish.out = Some(place.as_ref());
                rest
            }
            ["--key", file, rest @ ..] => {
                wish.key = Some(file.as_ref());
                rest
            }
            _ => return Err(USAGE.into()),
        };
    }
    let made = locus_project::package(&program()?, ".".as_ref(), &wish);
    println!("{}", made.map_err(|error| error.to_string())?.display());
    Ok(())
}

fn run(engines: &Engines, args: &[&str]) -> Result<(), String> {
    match args {
        ["new", directory] if !directory.starts_with('-') => new(directory, &TYPESCRIPT)?,
        ["new", directory, "--rust"] | ["new", "--rust", directory] => new(directory, &RUST)?,
        ["types"] => locus_project::write_typings(&program()?, ".".as_ref())
            .map_err(|error| error.to_string())?,
        ["cook"] => cook(None)?,
        ["cook", "--target", target] => cook(Some(target))?,
        ["package", args @ ..] => package(args)?,
        ["tools"] => tools(),
        ["tools", name] => {
            let described = command::all()
                .into_iter()
                .find(|command| command.name == *name);
            let described = described
                .ok_or_else(|| format!("there is no command {name:?}. See `locus tools`."))?;
            println!("{}\n{:#}", described.description, json!(described.input));
        }
        ["do", "--engine", socket, command] => {
            engines.connect(socket.as_ref())?;
            return run(engines, &["do", command]);
        }
        ["do", command] => {
            let command = serde_json::from_str(command).map_err(|error| error.to_string())?;
            println!("{}", send(engines, command)?);
        }
        ["start"] => println!("{}", engines.start(None, Life::Stays)?),
        ["start", scene] => println!("{}", engines.start(Some(scene.as_ref()), Life::Stays)?),
        ["run", file] => {
            let lines = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
            engines.start(None, Life::WithUs)?;
            for (number, line) in lines.lines().enumerate() {
                if !line.trim().is_empty() {
                    play(engines, line)
                        .map_err(|error| format!("{file}:{}: {error}", number + 1))?;
                }
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let engines = Engines::default();
    let done = run(&engines, &args);
    engines.shutdown();
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
