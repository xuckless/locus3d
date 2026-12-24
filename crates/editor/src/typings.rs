//! What a project's `locus.d.ts` says a script can use, for completion and hover in the text editor. It reads what our own
//! generator writes (`locus-engine --types`), and is no parser of TypeScript.

use std::{
    fs,
    path::{Path, PathBuf},
};

use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    Documentation, Hover, HoverContents, MarkupContent, MarkupKind, Range, TextEdit,
};
use parallax::prelude::*;
use parallax_code_editor::editor_view::{CompletionProvider, HoverProvider, Rope, RopeExt};

/// The file in a project, which the engine makes.
const FILE: &str = "locus.d.ts";
/// The most of a declaration that is shown. Only the list of all keys is longer.
const SHOWN: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Function,
    Type,
    Component,
    Action,
    Context,
    Key,
}

/// The lists in the file whose rows are names of their own.
const LISTS: [(&str, Of); 4] = [
    ("Components", Of::Component),
    ("Actions", Of::Action),
    ("Context", Of::Context),
    ("Key", Of::Key),
];
/// What a function takes as a text, by a word of its declaration.
const TAKES: [(&str, &[Of]); 4] = [
    ("Components", &[Of::Component]),
    ("Input", &[Of::Action, Of::Key]),
    ("Actions", &[Of::Action]),
    ("Context", &[Of::Context]),
];

#[derive(Clone, Debug, PartialEq)]
struct Named {
    name: String,
    of: Of,
    declared: String,
    about: String,
}

/// Reads the declarations with the comments before them.
fn read(typings: &str) -> Vec<Named> {
    let mut names = Vec::new();
    let mut about = Vec::new();
    let mut lines = typings.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if let Some(first) = line.strip_prefix("/**") {
            about.clear();
            let mut line = first;
            loop {
                let words = line.trim_end_matches("*/").trim_start_matches('*').trim();
                about.extend((!words.is_empty()).then_some(words));
                if line.ends_with("*/") {
                    break;
                }
                let Some(next) = lines.next() else { break };
                line = next;
            }
            continue;
        }
        let of = [
            ("export function ", Of::Function),
            ("export type ", Of::Type),
            ("export interface ", Of::Type),
        ];
        let found = (of.into_iter()).find_map(|(start, of)| Some((line.strip_prefix(start)?, of)));
        let about = std::mem::take(&mut about).join("\n");
        let Some((rest, of)) = found else {
            continue;
        };
        // A function or a type ends with a semicolon, an interface with a bracket on a line of its own.
        let end = if line.ends_with('{') { "}" } else { ";" };
        let mut whole = vec![line];
        while !(whole.last()).is_some_and(|last| last.ends_with(end) && !last.ends_with("*/")) {
            let Some(next) = lines.next() else { break };
            whole.push(next);
        }
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let name = rest.split(|c| !is_name(c)).next().unwrap_or_default();
        if let Some((_, row)) = LISTS.iter().find(|(list, _)| *list == name) {
            for line in &whole {
                // The second of what quotes divide, the fourth, and so on.
                names.extend(line.split('"').skip(1).step_by(2).map(|name| Named {
                    name: name.into(),
                    of: *row,
                    declared: line.trim_start_matches("| ").into(),
                    about: String::new(),
                }));
            }
        }
        let mut declared = whole.join(if end == "}" { "\n" } else { " " });
        if let Some((cut, _)) = declared.char_indices().nth(SHOWN) {
            declared.truncate(cut);
            declared.push('…');
        }
        names.push(Named {
            name: name.into(),
            of,
            declared,
            about,
        });
    }
    // A component is told by its type, where that has its name.
    let types: Vec<Named> = (names.iter().filter(|named| named.of == Of::Type))
        .cloned()
        .collect();
    for named in names.iter_mut().filter(|named| named.of == Of::Component) {
        if let Some(found) = types.iter().find(|found| found.name == named.name) {
            named.declared.clone_from(&found.declared);
        }
    }
    names
}

/// The names that can stand after `before`, the part of a line that comes before them: in quotes what the function around
/// them takes, else what can be written in code.
fn candidates<'a>(names: &'a [Named], before: &str) -> Vec<&'a Named> {
    let mut quote = None;
    // The functions called and not closed yet, the innermost last.
    let mut calls = Vec::new();
    let mut last = ' ';
    for (at, letter) in before.char_indices() {
        match (quote, letter) {
            (Some(open), _) if letter == open && last != '\\' => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(letter),
            (None, '(') => {
                let name = before[..at].rsplit(|c: char| !c.is_alphanumeric());
                calls.push(name.clone().next().unwrap_or_default());
            }
            (None, ')') => {
                calls.pop();
            }
            // A comment.
            (None, '/') if last == '/' => return Vec::new(),
            _ => {}
        }
        last = letter;
    }
    let fits: &[Of] = match (quote, calls.last()) {
        (None, _) => &[Of::Function, Of::Type, Of::Component],
        (Some(_), None) => &[],
        (Some(_), Some(call)) => {
            let called = (names.iter())
                .find(|named| named.of == Of::Function && named.name == *call)
                .map_or("", |named| &named.declared);
            (TAKES.iter().find(|(word, _)| called.contains(word))).map_or(&[], |(_, takes)| takes)
        }
    };
    let mut found: Vec<&Named> = Vec::new();
    // In the order of the kinds: the project's own actions before all the keys.
    for named in fits
        .iter()
        .flat_map(|of| names.iter().filter(move |named| named.of == *of))
    {
        if found.iter().all(|other| other.name != named.name) {
            found.push(named);
        }
    }
    found
}

/// The names of one project. The file is read anew at each question: it is small, and changes when the engine makes it
/// again.
pub struct Typings(PathBuf);

impl Typings {
    pub fn new(project: &Path) -> Self {
        Self(project.join(FILE))
    }

    fn read(&self) -> Vec<Named> {
        // A project without one gets no names.
        fs::read_to_string(&self.0).map_or(Vec::new(), |typings| read(&typings))
    }
}

/// What comes before an offset in its line.
fn before(text: &Rope, offset: usize) -> String {
    let start = text.line_start_offset(text.offset_to_point(offset).row);
    text.slice(start..offset).to_string()
}

fn markdown(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }
}

impl CompletionProvider for Typings {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        _: &mut Window,
        _: &mut App,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let line = before(text, offset);
        let typed = line.rsplit(|c: char| !c.is_alphanumeric()).next();
        let (line, typed) = line.split_at(line.len() - typed.unwrap_or_default().len());
        let (start, typed) = (offset - typed.len(), typed.to_lowercase());
        let range = Range::new(
            text.offset_to_position(start),
            text.offset_to_position(offset),
        );
        let names = self.read();
        let fits = (candidates(&names, line).into_iter())
            .filter(|named| named.name.to_lowercase().starts_with(&typed));
        let items = fits.map(|named| CompletionItem {
            label: named.name.clone(),
            kind: Some(match named.of {
                Of::Function => CompletionItemKind::FUNCTION,
                Of::Type | Of::Component => CompletionItemKind::STRUCT,
                Of::Action | Of::Context | Of::Key => CompletionItemKind::ENUM_MEMBER,
            }),
            // What of the label is painted as typed.
            filter_text: Some(typed.clone()),
            documentation: Some(Documentation::MarkupContent(markdown(told(named)))),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
                range,
                named.name.clone(),
            ))),
            ..CompletionItem::default()
        });
        Task::ready(Ok(CompletionResponse::Array(items.collect())))
    }

    fn is_completion_trigger(&self, _: usize, typed: &str, _: &mut App) -> bool {
        // A quote begins a component's or an action's name.
        typed.ends_with(|c: char| c.is_alphanumeric() || c == '"' || c == '\'')
    }
}

impl HoverProvider for Typings {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        _: &mut App,
    ) -> Task<anyhow::Result<Option<Hover>>> {
        let Some(word) = text.word_range(offset) else {
            return Task::ready(Ok(None));
        };
        let (names, name) = (self.read(), text.slice(word.clone()).to_string());
        let fits = candidates(&names, &before(text, word.start));
        let hover = (fits.iter().find(|named| named.name == name)).map(|named| Hover {
            contents: HoverContents::Markup(markdown(told(named))),
            range: None,
        });
        Task::ready(Ok(hover))
    }
}

fn told(named: &Named) -> String {
    format!("```typescript\n{}\n```\n{}", named.declared, named.about)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the engine wrote for the example, so a change of the generator shows here.
    const EXAMPLE: &str = include_str!("../../../examples/runner/locus.d.ts");

    #[test]
    fn the_engines_typings_are_read() {
        let names = read(EXAMPLE);
        let rows = [
            (
                "get",
                Of::Function,
                "export function get<",
                "A copy of a component",
            ),
            (
                "readTransforms",
                Of::Function,
                "Float32Array;",
                "in the order of the list\n(",
            ),
            (
                "pointer",
                Of::Function,
                "(): [number, number];",
                "How far the pointer",
            ),
            ("remove", Of::Function, "...components", ""),
            (
                "Id",
                Of::Type,
                "export type Id = number;",
                "An entity's lasting id",
            ),
            ("Hit", Of::Type, "distance: number;\n}", ""),
            ("Transform", Of::Component, "{ translation: Vec3;", ""),
            ("Name", Of::Component, "\"Name\": string;", ""),
            ("jump", Of::Action, "\"jump\": number;", ""),
            ("walking", Of::Context, "\"walking\"", ""),
            ("Backquote", Of::Key, "\"Backquote\"", ""),
            ("MouseRight", Of::Key, "\"MouseRight\"", ""),
        ];
        for (name, of, declared, about) in rows {
            let found: Vec<_> = (names.iter())
                .filter(|named| named.name == name && named.of == of)
                .collect();
            let [found] = found[..] else {
                panic!("{name} is there {} times", found.len());
            };
            assert!(found.declared.contains(declared), "{found:?}");
            assert!(found.about.contains(about), "{found:?}");
            assert_eq!(found.about.is_empty(), about.is_empty(), "{found:?}");
        }
    }

    #[test]
    fn names_fit_their_place() {
        let names = read(EXAMPLE);
        let rows: [(_, &[_], &[_]); 11] = [
            ("  ", &["get", "Id", "Transform"], &["jump", "KeyA"]),
            (
                "get(id, \"",
                &["Transform", "Name"],
                &["get", "jump", "Vec3"],
            ),
            ("get(id, \"Name\") + ", &["get"], &["jump"]),
            ("add(id, { ", &["Transform", "query"], &["jump"]),
            ("if (pressed('", &["jump", "KeyA"], &["Transform"]),
            ("value(\"", &["jump", "move"], &["KeyA"]),
            ("useContext(\"", &["walking"], &["jump"]),
            ("console.log(\"", &[], &["get", "jump"]),
            ("console.log(get(id, \"", &["Name"], &["get"]),
            ("const a = \"", &[], &["get", "Name"]),
            ("a(); // ", &[], &["get", "Name"]),
        ];
        for (before, some, none) in rows {
            let found = candidates(&names, before);
            let has = |name: &&&str| found.iter().any(|named| named.name == **name);
            assert_eq!(some.iter().find(|name| !has(name)), None, "after {before}");
            assert_eq!(none.iter().find(has), None, "after {before}");
        }
    }
}
