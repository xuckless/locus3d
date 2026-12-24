//! Writes the notices that have to go with a program: which crates are in it, and the licences of all of them, from the files
//! in the crates. It fails when one has a licence that we do not take, or V8 something in it that we do not know.
//!
//! `locus-notices <target> <where cargo built it> <arguments of cargo that say what is built>`, such as
//! `target/x86_64-unknown-linux-gnu/player -p locus-engine --features player`

mod built_in;

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::process::Command;
use std::{env, fs, path::Path};

use serde_json::Value;
use spdx::{Expression, Licensee, ParseMode};

use crate::built_in::{BUILT_IN, TEXTS, strangers};

/// The licences that we take, the one that we would rather have first.
const TAKEN: [&str; 14] = [
    "MIT-0",
    "0BSD",
    "MIT",
    "Apache-2.0 WITH LLVM-exception",
    "Apache-2.0",
    "Zlib",
    "ISC",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Unicode-3.0",
    "Unlicense",
    "CC0-1.0",
    "BSL-1.0",
    "bzip2-1.0.6",
];
/// How the names of files with a licence or a notice begin.
const FILES: [&str; 6] = [
    "license",
    "licence",
    "copying",
    "notice",
    "copyright",
    "unlicense",
];

fn ask(arguments: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env::var("CARGO").unwrap_or("cargo".into()))
        .args(arguments)
        .output()?;
    match output.status.success() {
        true => Ok(String::from_utf8(output.stdout)?),
        false => Err(String::from_utf8_lossy(&output.stderr).into()),
    }
}

/// Which of the licences that it may be had under we take.
fn chosen(license: &str) -> Result<Vec<String>, String> {
    let wrong = |error: &dyn std::fmt::Display| format!("{license:?}: {error}");
    let expression =
        Expression::parse_mode(license, ParseMode::LAX).map_err(|error| wrong(&error))?;
    let taken = TAKEN.map(|name| Licensee::parse(name).expect("it is right above"));
    let needed = expression.minimized_requirements(&taken);
    let needed = needed.map_err(|_| wrong(&"it is not one that we take"))?;
    Ok(needed.iter().map(ToString::to_string).collect())
}

/// The licence as everybody has it, for a crate without a file of it.
fn general(license: &str) -> Result<String, String> {
    if let Some((_, text)) = TEXTS.iter().find(|(name, _)| *name == license) {
        return Ok((*text).into());
    }
    let missing = || format!("there is no text for {license}");
    let mut parts = license.split(" WITH ");
    let id = parts
        .next()
        .and_then(spdx::license_id)
        .ok_or_else(missing)?;
    let mut text = id.text().to_owned();
    if let Some(exception) = parts.next() {
        text += "\n\n";
        text += spdx::exception_id(exception).ok_or_else(missing)?.text();
    }
    Ok(text)
}

/// The files of a crate that tell of licences.
fn told(directory: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if FILES.iter().any(|start| name.starts_with(start)) && entry.path().is_file() {
            found.insert(
                name,
                String::from_utf8_lossy(&fs::read(entry.path())?).into_owned(),
            );
        }
    }
    Ok(found.into_values().collect())
}

fn write(target: &str, built: &Path, what: &[&str]) -> Result<String, Box<dyn Error>> {
    let tree = [
        "tree", "--locked", "--target", target, "--edges", "normal", "--prefix", "none",
    ];
    let tree = ask(&[&tree[..], &["--format", "{p}"], what].concat())?;
    // Name and version; behind them is where it is from, or that it was named before.
    let used: BTreeSet<(&str, &str)> = (tree.lines())
        .filter_map(|line| {
            let mut words = line.split(' ');
            Some((words.next()?, words.next()?.strip_prefix('v')?))
        })
        .collect();
    let all: Value =
        serde_json::from_str(&ask(&["metadata", "--locked", "--format-version", "1"])?)?;
    let all = all["packages"]
        .as_array()
        .ok_or("cargo names no packages")?;

    let mut crates = String::new();
    let mut texts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut wrong = Vec::new();
    for package in all {
        let word = |field: &str| package[field].as_str().unwrap_or_default();
        let (name, version, license) = (word("name"), word("version"), word("license"));
        // Those without a source are our own.
        if !used.contains(&(name, version)) || package["source"].is_null() {
            continue;
        }
        let chosen = match chosen(license) {
            Ok(chosen) => chosen,
            Err(error) => {
                wrong.push(format!("{name} {version}: {error}"));
                continue;
            }
        };
        crates += &format!("{name} {version}, {license}, {}\n", word("repository"));
        let directory = Path::new(word("manifest_path"))
            .parent()
            .ok_or("no directory")?;
        if name == "v8" {
            let library = built.join("build/gn_out/obj/librusty_v8.a");
            let strangers = strangers(
                directory,
                (!target.contains("windows")).then_some(&*library),
            )?;
            if !strangers.is_empty() {
                wrong.push(format!(
                    "V8 has parts that crates/notices/src/built_in.rs does not know: {strangers:?}. Find out whose they are"
                ));
            }
        }
        let mut found = told(directory)?;
        if found.is_empty() {
            let authors = package["authors"].as_array().into_iter().flatten();
            let authors: Vec<&str> = authors.filter_map(Value::as_str).collect();
            let by = match authors.is_empty() {
                true => format!("the authors of {name}"),
                false => authors.join(", "),
            };
            for license in chosen {
                found.push(format!("Copyright (c) {by}\n\n{}", general(&license)?));
            }
        }
        for text in found {
            // The same text with other ends of lines is the same.
            let text = text
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n");
            texts
                .entry(text.trim().into())
                .or_default()
                .insert(name.into());
        }
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n").into());
    }
    for part in BUILT_IN {
        if target.contains(part.by) || used.iter().any(|(name, _)| *name == part.by) {
            let text = format!("{}\n\n{}", part.whose, general(part.license)?);
            texts.entry(text).or_default().insert(part.name.into());
        }
    }
    let mut out = format!("This program has in it:\n\n{crates}");
    for (text, names) in texts {
        let names: Vec<String> = names.into_iter().collect();
        out += &format!("\n{}\n{}:\n\n{text}\n", "=".repeat(80), names.join(", "));
    }
    Ok(out)
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let [target, built, what @ ..] = &arguments[..] else {
        return Err("which target, built where, and what of it?".into());
    };
    print!("{}", write(target, Path::new(built), what)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_we_take_is_chosen_and_all_of_it_has_a_text() {
        assert_eq!(chosen("MIT/Apache-2.0").unwrap(), ["MIT"]);
        assert_eq!(chosen("BSD-3-Clause OR GPL-2.0").unwrap(), ["BSD-3-Clause"]);
        assert_eq!(
            chosen("(MIT OR Apache-2.0) AND Unicode-3.0").unwrap().len(),
            2
        );
        for other in ["MPL-2.0", "MIT AND LGPL-2.1", "GPL-3.0-only", ""] {
            assert!(chosen(other).is_err(), "{other}");
        }
        for license in (TAKEN.iter()).chain(BUILT_IN.iter().map(|part| &part.license)) {
            assert!(!general(license).unwrap().is_empty());
        }
    }
}
