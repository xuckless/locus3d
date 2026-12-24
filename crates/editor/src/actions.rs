//! Everything the menus, the keys, the toolbar and the command palette can do, as one table. To add an action: a variant
//! of `Act` and a row of `ACTIONS`.

use locus_protocol::{Command, Mode, Tool};
use parallax::{gpui::Action, prelude::*};

use parallax_code_editor::editor_view::{Redo, ShowCompletions};

use crate::{brushes::resized, known::Known};

/// The one GPUI action: which row to run.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = editor, no_json)]
pub struct Do(pub Act);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    New,
    Open,
    Save,
    SaveAs,
    External,
    OpenProject,
    CloseProject,
    Quit,
    Undo,
    Redo,
    Duplicate,
    Rename,
    PutDown,
    Join,
    Pack,
    SavePose,
    Swing,
    Delete,
    Palette,
    Left,
    Below,
    Right,
    Focus,
    Through,
    Select,
    Move,
    Rotate,
    Scale,
    Pose,
    Sculpt,
    Narrower,
    Wider,
    Play,
    Pause,
    Step,
    Stop,
    Controls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
    Game,
    Help,
}

/// In the order they stand in the window.
pub const MENUS: [Menu; 5] = [Menu::File, Menu::Edit, Menu::View, Menu::Game, Menu::Help];

pub enum Run {
    /// Ask the engine this. No commands: not possible now.
    Command(fn(&Known) -> Option<Command>),
    /// The editor has something to do first (a dialog, a question), when this allows it.
    Editor(fn(&Known) -> bool),
}

pub struct Row {
    pub act: Act,
    pub title: &'static str,
    pub icon: &'static str,
    pub menu: Menu,
    /// A line above it in its menu.
    pub starts_group: bool,
    pub key: Option<&'static str>,
    pub run: Run,
}

/// Keys follow Godot where it has one.
pub const ACTIONS: [Row; 37] = [
    row(
        Act::New,
        "New Scene",
        "file-plus",
        Menu::File,
        false,
        Some("ctrl-n"),
        Run::Editor(editing),
    ),
    row(
        Act::Open,
        "Open Scene…",
        "folder-open",
        Menu::File,
        false,
        Some("ctrl-o"),
        Run::Editor(editing),
    ),
    row(
        Act::Save,
        // Of a text while that has the keyboard (text.rs).
        "Save Scene",
        "save",
        Menu::File,
        true,
        Some("ctrl-s"),
        Run::Editor(has_engine),
    ),
    row(
        Act::SaveAs,
        "Save Scene As…",
        "save-all",
        Menu::File,
        false,
        Some("ctrl-shift-s"),
        Run::Editor(has_engine),
    ),
    row(
        Act::External,
        "Open in External Editor",
        "external-link",
        Menu::File,
        true,
        None,
        Run::Editor(|_| true),
    ),
    row(
        Act::OpenProject,
        "Open Project…",
        "folder",
        Menu::File,
        true,
        Some("ctrl-shift-o"),
        Run::Editor(|_| true),
    ),
    row(
        Act::CloseProject,
        "Close Project",
        "house",
        Menu::File,
        false,
        None,
        Run::Editor(|_| true),
    ),
    row(
        Act::Quit,
        "Quit",
        "log-out",
        Menu::File,
        true,
        Some("ctrl-q"),
        Run::Editor(|_| true),
    ),
    row(
        Act::Undo,
        "Undo",
        "undo-2",
        Menu::Edit,
        false,
        Some("ctrl-z"),
        Run::Command(|known| known.status.as_ref()?.can_undo.then_some(Command::Undo {})),
    ),
    row(
        Act::Redo,
        "Redo",
        "redo-2",
        Menu::Edit,
        false,
        Some("ctrl-shift-z"),
        Run::Command(|known| known.status.as_ref()?.can_redo.then_some(Command::Redo {})),
    ),
    row(
        Act::Duplicate,
        "Duplicate",
        "copy",
        Menu::Edit,
        true,
        Some("ctrl-d"),
        Run::Editor(has_selection),
    ),
    row(
        Act::Rename,
        "Rename",
        "pencil",
        Menu::Edit,
        false,
        Some("f2"),
        Run::Editor(has_selection),
    ),
    row(
        Act::PutDown,
        "Put Down",
        "arrow-down-to-line",
        Menu::Edit,
        true,
        Some("end"),
        Run::Command(|known| {
            let ids = known.selected_roots();
            let put = Command::PutDown { ids };
            in_mode(known, &[Mode::Edit], put).filter(|_| has_selection(known))
        }),
    ),
    row(
        Act::Join,
        "Join to the Second",
        "puzzle",
        Menu::Edit,
        false,
        Some("j"),
        Run::Command(|known| match *known.selected() {
            [id, to] => in_mode(known, &[Mode::Edit], Command::Join { id, to }),
            _ => None,
        }),
    ),
    row(
        Act::Pack,
        "Make a Scene of It…",
        "package-plus",
        Menu::Edit,
        false,
        None,
        Run::Editor(|known| editing(known) && has_selection(known)),
    ),
    row(
        Act::SavePose,
        "Save the Pose…",
        "bookmark-plus",
        Menu::Edit,
        false,
        None,
        Run::Editor(|known| editing(known) && known.posed().is_some()),
    ),
    row(
        Act::Swing,
        "Bone Swings by Itself",
        "wind",
        Menu::Edit,
        false,
        None,
        Run::Command(|known| in_mode(known, &[Mode::Edit], known.swings()?.1)),
    ),
    row(
        Act::Delete,
        "Delete",
        "trash-2",
        Menu::Edit,
        true,
        Some("delete"),
        Run::Command(|known| {
            let edits: Vec<_> = (known.selected_roots().into_iter())
                .map(|id| Command::Despawn { id })
                .collect();
            (!edits.is_empty()).then_some(Command::Batch { edits })
        }),
    ),
    row(
        Act::Palette,
        "Find Action…",
        "search",
        Menu::View,
        false,
        Some("ctrl-shift-p"),
        Run::Editor(|_| true),
    ),
    row(
        Act::Left,
        "Scene Panel",
        "panel-left",
        Menu::View,
        true,
        Some("ctrl-b"),
        Run::Editor(|_| true),
    ),
    row(
        Act::Below,
        "Assets and Console",
        "panel-bottom",
        Menu::View,
        false,
        Some("ctrl-j"),
        Run::Editor(|_| true),
    ),
    row(
        Act::Right,
        "Inspector Panel",
        "panel-right",
        Menu::View,
        false,
        Some("ctrl-alt-b"),
        Run::Editor(|_| true),
    ),
    row(
        Act::Focus,
        "Focus Selection",
        "focus",
        Menu::View,
        true,
        Some("f"),
        Run::Command(|known| {
            let ids = known.selected().to_vec();
            (!ids.is_empty()).then_some(Command::Focus { ids })
        }),
    ),
    row(
        Act::Through,
        "Look through Camera",
        "scan-eye",
        Menu::View,
        false,
        Some("c"),
        Run::Command(|known| {
            let through = known.status.as_ref()?.through;
            // The same key leads out again.
            let id = match through {
                Some(_) => None,
                None => Some(known.camera()?),
            };
            in_mode(known, &[Mode::Edit], Command::UseCamera { id, ratio: None })
        }),
    ),
    row(
        Act::Select,
        "Select",
        "mouse-pointer-2",
        Menu::View,
        true,
        Some("q"),
        Run::Command(|known| tool(known, Tool::Select)),
    ),
    row(
        Act::Move,
        "Move",
        "move-3d",
        Menu::View,
        false,
        Some("w"),
        Run::Command(|known| tool(known, Tool::Move)),
    ),
    row(
        Act::Rotate,
        "Rotate",
        "rotate-3d",
        Menu::View,
        false,
        Some("e"),
        Run::Command(|known| tool(known, Tool::Rotate)),
    ),
    row(
        Act::Scale,
        "Scale",
        "scale-3d",
        Menu::View,
        false,
        Some("r"),
        Run::Command(|known| tool(known, Tool::Scale)),
    ),
    row(
        Act::Pose,
        "Pose",
        "bone",
        Menu::View,
        false,
        Some("y"),
        Run::Command(|known| tool(known, Tool::Pose)),
    ),
    row(
        Act::Sculpt,
        "Sculpt",
        "mountain",
        Menu::View,
        false,
        Some("t"),
        Run::Command(|known| tool(known.terrain().and(Some(known))?, Tool::Sculpt)),
    ),
    row(
        Act::Narrower,
        "Narrower Brush",
        "minus",
        Menu::View,
        false,
        Some("["),
        Run::Command(|known| resized(sculpting(known)?, false)),
    ),
    row(
        Act::Wider,
        "Wider Brush",
        "plus",
        Menu::View,
        false,
        Some("]"),
        Run::Command(|known| resized(sculpting(known)?, true)),
    ),
    row(
        Act::Play,
        "Play",
        "play",
        Menu::Game,
        false,
        Some("f5"),
        Run::Command(|known| in_mode(known, &[Mode::Edit, Mode::Paused], Command::Play {})),
    ),
    row(
        Act::Pause,
        "Pause",
        "pause",
        Menu::Game,
        false,
        Some("f7"),
        Run::Command(|known| in_mode(known, &[Mode::Playing], Command::Pause {})),
    ),
    row(
        Act::Step,
        "Step One Tick",
        "step-forward",
        Menu::Game,
        false,
        Some("f10"),
        Run::Command(|known| in_mode(known, &[Mode::Paused], Command::Step { ticks: 1 })),
    ),
    row(
        Act::Stop,
        "Stop",
        "square",
        Menu::Game,
        false,
        Some("f8"),
        Run::Command(|known| in_mode(known, &[Mode::Playing, Mode::Paused], Command::Stop {})),
    ),
    row(
        Act::Controls,
        "Controls of the View",
        "mouse",
        Menu::Help,
        false,
        Some("f1"),
        Run::Editor(|_| true),
    ),
];

const fn row(
    act: Act,
    title: &'static str,
    icon: &'static str,
    menu: Menu,
    starts_group: bool,
    key: Option<&'static str>,
    run: Run,
) -> Row {
    Row {
        act,
        title,
        icon,
        menu,
        starts_group,
        key,
        run,
    }
}

fn has_engine(known: &Known) -> bool {
    known.status.is_some()
}

/// Another scene can't be opened under a running game.
fn editing(known: &Known) -> bool {
    in_mode(known, &[Mode::Edit], Command::Status {}).is_some()
}

fn has_selection(known: &Known) -> bool {
    !known.selected().is_empty()
}

fn sculpting(known: &Known) -> Option<&Known> {
    (known.status.as_ref()?.tool == Tool::Sculpt).then_some(known)
}

fn tool(known: &Known, tool: Tool) -> Option<Command> {
    has_engine(known).then_some(Command::UseTool { tool })
}

fn in_mode(known: &Known, modes: &[Mode], command: Command) -> Option<Command> {
    modes
        .contains(&known.status.as_ref()?.mode)
        .then_some(command)
}

impl Act {
    pub fn row(self) -> &'static Row {
        static TABLE: &[Row] = &ACTIONS;
        (TABLE.iter().find(|row| row.act == self))
            .expect("every act has a row, which a test checks")
    }

    /// Whether it is what is so now: a tool in use, a mode the game is in.
    pub fn is_on(self, known: &Known) -> bool {
        let Some(status) = &known.status else {
            return false;
        };
        match self {
            Self::Select => status.tool == Tool::Select,
            Self::Move => status.tool == Tool::Move,
            Self::Rotate => status.tool == Tool::Rotate,
            Self::Scale => status.tool == Tool::Scale,
            Self::Pose => status.tool == Tool::Pose,
            Self::Sculpt => status.tool == Tool::Sculpt,
            Self::Through => status.through.is_some(),
            Self::Swing => known.swings().is_some_and(|(is_on, _)| is_on),
            Self::Play => status.mode == Mode::Playing,
            Self::Pause => status.mode == Mode::Paused,
            _ => false,
        }
    }
}

impl Row {
    pub fn possible(&self, known: &Known) -> bool {
        match self.run {
            Run::Command(command) => command(known).is_some(),
            Run::Editor(allows) => allows(known),
        }
    }
}

/// Whether this key steers the game, and so is never the game's own.
pub fn steers_game(key: &str) -> bool {
    (ACTIONS.iter()).any(|row| row.menu == Menu::Game && row.key == Some(key))
}

/// Whether a key means the same while the person writes a text. Plain letters type, and the edits are the text's own.
fn holds_in_text(row: &Row) -> bool {
    row.menu != Menu::Edit && row.key.is_some_and(|key| key.len() > 1)
}

/// Binds the table's keys. "Input" is what the code editor calls itself.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(ACTIONS.iter().filter_map(|row| {
        let place = match holds_in_text(row) {
            true => "Editor && !TextField",
            false => "Editor && !TextField && !Input",
        };
        Some(KeyBinding::new(row.key?, Do(row.act), Some(place)))
    }));
    // Of the code editor's own actions, those it leaves without a key here.
    cx.bind_keys([
        KeyBinding::new(
            "ctrl-space",
            ShowCompletions,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new("ctrl-shift-z", Redo, Some("Input")),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::known::tests::known;
    use std::collections::HashSet;

    #[test]
    fn no_key_act_or_title_is_there_twice() {
        let mut keys = HashSet::new();
        let mut acts = HashSet::new();
        let mut titles = HashSet::new();
        for row in &ACTIONS {
            assert!(acts.insert(row.act), "{:?} twice", row.act);
            assert!(titles.insert(row.title), "{} twice", row.title);
            assert!(
                row.key.is_none_or(|key| keys.insert(key)),
                "{:?} twice",
                row.key
            );
            assert!(
                parallax::icons::lookup(row.icon).is_some(),
                "no icon {}",
                row.icon
            );
        }
        // The last variant: with no act twice, every one has its row.
        assert_eq!(ACTIONS.len(), Act::Controls as usize + 1);
    }

    #[test]
    fn keys_of_the_scene_are_not_heard_in_a_text() {
        let heard = |act: Act| holds_in_text(act.row());
        for act in [Act::Save, Act::Play, Act::Stop, Act::Palette, Act::Quit] {
            assert!(heard(act), "{act:?}");
        }
        for act in [
            Act::Undo,
            Act::Redo,
            Act::Delete,
            Act::Duplicate,
            Act::Move,
            Act::Focus,
        ] {
            assert!(!heard(act), "{act:?}");
        }
    }

    #[test]
    fn what_is_possible_when() {
        use Act::*;
        let nothing = Known::default();
        let idle = known(&[(1, None)], &[]);
        let picked = known(&[(1, None), (2, Some(1))], &[1, 2]);
        let mut playing = picked.clone();
        playing.status.as_mut().unwrap().mode = Mode::Playing;
        let mut paused = picked.clone();
        paused.status.as_mut().unwrap().mode = Mode::Paused;
        let mut edited = idle.clone();
        edited.status.as_mut().unwrap().can_undo = true;
        let rows: [(&str, &Known, &[Act], &[Act]); 6] = [
            (
                "no engine",
                &nothing,
                &[Quit, Palette, OpenProject, CloseProject, Controls],
                &[New, Open, Save, SaveAs, Undo, Move, Play, Stop, Delete],
            ),
            (
                "nothing selected",
                &idle,
                &[New, Open, Save, Move, Play],
                &[Delete, Duplicate, Rename, Focus, Undo, Redo, Stop, Step],
            ),
            (
                "something selected",
                &picked,
                &[Delete, Duplicate, Rename, Focus],
                &[Pause],
            ),
            (
                "playing",
                &playing,
                &[Pause, Stop, Save],
                &[Play, Step, New, Open],
            ),
            ("paused", &paused, &[Play, Step, Stop], &[Pause]),
            ("after an edit", &edited, &[Undo], &[Redo]),
        ];
        for (name, known, can, cannot) in rows {
            for (acts, expected) in [(can, true), (cannot, false)] {
                for act in acts {
                    assert_eq!(act.row().possible(known), expected, "{name}: {act:?}");
                }
            }
        }
        let Run::Command(delete) = Delete.row().run else {
            panic!("deleting is a command");
        };
        let edits = vec![Command::Despawn {
            id: locus_protocol::Id(1),
        }];
        assert_eq!(
            delete(&picked),
            Some(Command::Batch { edits }),
            "a child goes with its parent"
        );
    }
}
