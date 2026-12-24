//! The game's own interface: boxes, words, bars, buttons and menus as components of entities, so that a scene holds them, undo
//! and instances know them and scripts change them. `drawn` makes Bevy's nodes of them. What a player does with them goes
//! by the ticks here: the pointer, a finger, the keys and a gamepad press the same buttons.

mod drawn;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bevy::input::gamepad::{GamepadAxis, GamepadButton};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::input_focus::directional_navigation::{AutoNavigationConfig, FocusableArea};
use bevy::input_focus::navigator::find_best_candidate;
use bevy::math::CompassOctant;
use bevy::prelude::*;
use bevy::reflect::TypeRegistry;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use locus_protocol::{CommandError, Components, Id, Interface, Mode, ShownBox};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::action::Taps;
use crate::edit::History;
use crate::ids::Ids;
use crate::mode::Game;
use crate::model::ASSETS;
use crate::script::inside;
use crate::touch::Fingers;
use crate::{TICK_HZ, replay, signal, words};
use drawn::Tree;
pub use drawn::{Drawn, Interfaced, settle};

/// A box of the game's interface. One that is below no other lies on the screen, whose shorter side is 1080 of its pixels,
/// whatever the screen has. It is seen while the game runs, and in the editor while it or a part of it is chosen.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Visibility)]
pub struct Panel {
    /// Where it lies on the screen, or in a box that has its parts `Over` each other.
    pub at: Spot,
    /// So many pixels right and down from there.
    pub offset: Vec2,
    pub width: Extent,
    pub height: Extent,
    /// How the boxes in it lie.
    pub arrange: Arrange,
    /// Where they lie across that direction.
    pub align: Align,
    /// And along it.
    pub spread: Spread,
    /// Pixels between them.
    pub gap: f32,
    /// Pixels between them and its border, at the sides and at the top and the bottom.
    pub padding: Vec2,
    /// Its place among the boxes beside it, the lowest first; of the same, the one made first. On the screen, a higher one
    /// lies over a lower one.
    pub order: i32,
    /// Shows what is too high for it by the wheel, or as the focus goes there.
    pub scrolls: bool,
    pub color: Color,
    /// A picture in `assets/`: PNG or JPEG. Its size is that of the box, unless that has one.
    pub picture: String,
    /// So many pixels at the edges of the picture keep their size, as those of a frame do.
    pub frame: f32,
    pub border: f32,
    pub border_color: Color,
    /// How round the corners are, in pixels.
    pub corners: f32,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            at: Spot::default(),
            offset: Vec2::ZERO,
            width: Extent::default(),
            height: Extent::default(),
            arrange: Arrange::default(),
            align: Align::default(),
            spread: Spread::default(),
            gap: 0.0,
            padding: Vec2::ZERO,
            order: 0,
            scrolls: false,
            color: Color::NONE,
            picture: String::new(),
            frame: 0.0,
            border: 0.0,
            border_color: Color::WHITE,
            corners: 0.0,
        }
    }
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Spot {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Middle,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Spot {
    /// From the left and from the top, each 0, 0.5 or 1.
    fn parts(self) -> Vec2 {
        let at = self as u8;
        vec2(f32::from(at % 3), f32::from(at / 3)) / 2.0
    }
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Extent {
    /// As large as what is in it.
    #[default]
    Fit,
    /// All that is left.
    Fill,
    Pixels(f32),
    /// Of the box around it, or of the screen: 0.5 is half.
    Part(f32),
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Arrange {
    #[default]
    Column,
    Row,
    /// In so many columns of the same width.
    Grid(u16),
    /// Each where its `at` says.
    Over,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Align {
    Start,
    Middle,
    End,
    /// Each as wide as the box, or in a row as high.
    #[default]
    Stretch,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Spread {
    #[default]
    Start,
    Middle,
    End,
    /// The first and the last at the edges, the others between them.
    Apart,
}

/// Words in a `Panel`.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Panel)]
pub struct Label {
    /// `{coins}` stands for what `with` has by that name.
    pub text: String,
    /// The name of a message in the files of `locales/`, such as "start-game". Shown in place of `text`, which is for
    /// languages that lack it.
    pub key: String,
    pub with: BTreeMap<String, Worth>,
    pub size: f32,
    pub color: Color,
    /// A font in `assets/`: TTF or OTF. Without one it is Fira Sans, which has Latin, Greek and Cyrillic letters.
    pub font: String,
    pub bold: bool,
    /// Where lines lie that are shorter than the box is wide.
    pub lines: Lines,
    /// Whether what is too long goes on in the next line.
    pub wraps: bool,
}

impl Default for Label {
    fn default() -> Self {
        Self {
            text: "Text".into(),
            key: String::new(),
            with: BTreeMap::new(),
            size: 32.0,
            color: Color::WHITE,
            font: String::new(),
            bold: false,
            lines: Lines::default(),
            wraps: true,
        }
    }
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Lines {
    #[default]
    Left,
    Middle,
    Right,
}

/// Something to show: fixed, or what a component says now.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Worth {
    Number(f32),
    Text(String),
    /// Such as `{"Of": {"entity": 7, "component": "Thoughts", "path": "values.health"}}`.
    Of {
        /// 0 is the nearest entity above this one that has the component.
        entity: u64,
        component: String,
        path: String,
    },
}

impl Default for Worth {
    fn default() -> Self {
        Self::Number(0.0)
    }
}

/// Fills a `Panel` by how much there is of something, as of health.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Panel)]
pub struct Bar {
    pub value: Worth,
    /// At this value it is full.
    pub full: f32,
    pub color: Color,
    pub towards: Towards,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            value: Worth::Number(100.0),
            full: 100.0,
            color: Color::srgb(0.85, 0.25, 0.25),
            towards: Towards::default(),
        }
    }
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
#[type_path = "locus"]
pub enum Towards {
    #[default]
    Right,
    Left,
    Up,
    Down,
}

/// Makes a `Panel` something to press, by the pointer or a finger, and in a `Menu` also by keys and a gamepad. It emits
/// "pressed", with whether it is `on` if it is a switch.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Panel)]
pub struct Button {
    pub enabled: bool,
    /// None: it is no switch. Else each press turns it on or off.
    pub on: Option<bool>,
    /// Of the ring around the one that has the focus.
    pub focus_color: Color,
    /// Of a switch that is on.
    pub on_color: Color,
}

impl Default for Button {
    fn default() -> Self {
        Self {
            enabled: true,
            on: None,
            focus_color: Color::srgb(0.45, 0.8, 1.0),
            on_color: Color::srgb(0.2, 0.5, 0.75),
        }
    }
}

/// Makes a `Panel` a slider from its left to its right, as for a volume. It emits "changed" with its new value.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Panel)]
pub struct Slider {
    pub value: f32,
    pub from: f32,
    pub to: f32,
    /// The steps in which it goes. 0: as finely as the pointer; keys then go by a twentieth.
    pub step: f32,
    pub color: Color,
    pub focus_color: Color,
}

impl Default for Slider {
    fn default() -> Self {
        Self {
            value: 0.5,
            from: 0.0,
            to: 1.0,
            step: 0.0,
            color: Color::srgb(0.2, 0.5, 0.75),
            focus_color: Color::srgb(0.45, 0.8, 1.0),
        }
    }
}

/// While its `Panel` is seen, the player is in this menu and not in the game: no input reaches actions and scripts, the
/// pointer is free, and arrow keys, Tab, the stick or the pad of a gamepad go from button to button. Enter, Space or the
/// lower button presses. Escape or the right button emits "cancelled". It is shown and hidden by the `Visibility`.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Panel)]
pub struct Menu {
    /// Whether the game stands still behind it. Signals still call their functions, `tick` does not run.
    pub stops: bool,
}

/// Has a `Panel` lie not on the screen but over the entity that it is below, as a name over a head: what its `at` says of
/// it, such as its `Bottom`, is at that place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[type_path = "locus"]
#[require(Panel)]
pub struct Pin {
    /// Seen from the entity.
    pub place: Vec3,
    /// From how far it is seen, in metres.
    pub reach: f32,
}

impl Default for Pin {
    fn default() -> Self {
        Self {
            place: vec3(0.0, 2.2, 0.0),
            reach: 30.0,
        }
    }
}

pub fn check_panel(panel: &mut Panel) -> Result<(), String> {
    let sizes = [panel.width, panel.height].map(|extent| match extent {
        Extent::Fit | Extent::Fill => 0.0,
        Extent::Pixels(size) | Extent::Part(size) => size,
    });
    let lengths = [
        panel.gap,
        panel.padding.x,
        panel.padding.y,
        panel.frame,
        panel.border,
        panel.corners,
    ];
    let is_right = |length: &f32| (0.0..=100_000.0).contains(length);
    if !sizes.iter().chain(&lengths).all(is_right) {
        return Err("sizes, gap, padding, frame, border and corners are 0 or more".into());
    }
    if panel.arrange == Arrange::Grid(0) {
        return Err("a Grid has 1 column or more".into());
    }
    is_file(&panel.picture, &PICTURES, "picture")
}

pub fn check_label(label: &mut Label) -> Result<(), String> {
    if !(1.0..=1000.0).contains(&label.size) {
        return Err("size is from 1 to 1000 pixels".into());
    }
    is_file(&label.font, &FONTS, "font")
}

pub fn check_bar(bar: &mut Bar) -> Result<(), String> {
    (bar.full > 0.0)
        .then_some(())
        .ok_or("full is above 0".into())
}

pub fn check_slider(slider: &mut Slider) -> Result<(), String> {
    if slider.to <= slider.from || slider.step < 0.0 {
        return Err("from is below to, and step is not below 0".into());
    }
    slider.value = slider.value.clamp(slider.from, slider.to);
    Ok(())
}

const PICTURES: [&str; 3] = ["png", "jpg", "jpeg"];
const FONTS: [&str; 2] = ["ttf", "otf"];

fn is_file(file: &str, endings: &[&str], what: &str) -> Result<(), String> {
    let path = Path::new(file);
    let ending = path.extension().and_then(|ending| ending.to_str());
    let fits = inside(path) && ending.is_some_and(|ending| endings.contains(&ending));
    (file.is_empty() || fits)
        .then_some(())
        .ok_or_else(|| format!("{what} is a file in assets/ that ends in {endings:?}"))
}

/// Refuses pictures and fonts that are not there.
pub fn check(_: &TypeRegistry, project: &Path, components: &Components) -> Result<(), String> {
    for (component, field) in [("Panel", "picture"), ("Label", "font")] {
        let file = components.get(component).and_then(|of| of[field].as_str());
        if let Some(file) = file.filter(|file| !file.is_empty())
            && !project.join(ASSETS).join(file).is_file()
        {
            return Err(format!("{component}: there is no file {file} in assets/"));
        }
    }
    Ok(())
}

/// What the player's hands do with the interface.
#[derive(Resource, Default)]
pub struct Hands {
    /// The menu that they are in.
    menu: Option<Id>,
    focus: Option<Id>,
    /// What the pointer went down on, until it is let go.
    down: Option<Id>,
    /// Where the stick or an arrow points, and for how many ticks.
    towards: Option<(Step, u32)>,
    /// How far each box has scrolled, in its pixels.
    scrolled: BTreeMap<Id, f32>,
    /// The keys and buttons as they are, while the game is told of others.
    kept: Option<(ButtonInput<KeyCode>, ButtonInput<MouseButton>)>,
    /// The button of the mouse went down on the interface and is not up yet.
    clicked: bool,
    /// Buttons of gamepads that went down in a menu. The game hears of them when they were up again: what closed the menu is
    /// no jump.
    muted: BTreeSet<GamepadButton>,
    /// All that were down in the last tick.
    held: BTreeSet<GamepadButton>,
    /// Ticks in which the game stood still.
    stood: u64,
}

/// What a player did with the interface in a tick. A replay has this, so it does not depend on where a button lay.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    Press(Id),
    Slide(Id, f32),
    Cancel(Id),
    /// The button of the mouse went down on the interface, and that is no blow in the game.
    Click,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Up,
    Down,
    Left,
    Right,
    Next,
    Back,
}

/// What goes where, with the keys and the buttons of a gamepad for it.
const STEPS: [(Step, KeyCode, Option<GamepadButton>); 5] = [
    (Step::Up, KeyCode::ArrowUp, Some(GamepadButton::DPadUp)),
    (
        Step::Down,
        KeyCode::ArrowDown,
        Some(GamepadButton::DPadDown),
    ),
    (
        Step::Left,
        KeyCode::ArrowLeft,
        Some(GamepadButton::DPadLeft),
    ),
    (
        Step::Right,
        KeyCode::ArrowRight,
        Some(GamepadButton::DPadRight),
    ),
    (Step::Next, KeyCode::Tab, None),
];

pub fn plugin(app: &mut App) {
    app.init_resource::<Hands>().add_plugins(drawn::plugin);
}

/// Whether what is pressed goes into a menu and not into the game.
pub fn takes_input(world: &World) -> bool {
    world.resource::<Hands>().menu.is_some()
}

/// Whether the game stands still behind a menu.
pub fn stops(world: &World) -> bool {
    let menu = world.resource::<Hands>().menu;
    let menu = menu.and_then(|menu| has::<Menu>(world, menu));
    menu.is_some_and(|menu| menu.stops)
}

pub fn is_muted(world: &World, button: GamepadButton) -> bool {
    world.resource::<Hands>().muted.contains(&button)
}

/// How often the game stood still: what a menu does then has no tick of its own.
pub fn stood(world: &World) -> u64 {
    world.resource::<Hands>().stood
}

/// For a game that begins, goes on from elsewhere or has ended.
pub fn reset(world: &mut World) {
    let mut hands = world.resource_mut::<Hands>();
    *hands = Hands {
        muted: std::mem::take(&mut hands.muted),
        held: std::mem::take(&mut hands.held),
        stood: hands.stood,
        ..default()
    };
}

fn has<C: Component>(world: &World, id: Id) -> Option<&C> {
    world.get::<C>(world.resource::<Ids>().whole(id)?)
}

/// Whether it can be pressed or moved.
fn can(world: &World, id: Id) -> bool {
    has::<Button>(world, id).is_some_and(|button| button.enabled)
        || has::<Slider>(world, id).is_some()
}

/// What is shown, the menu on top, and what can be pressed now: in it, or without one anywhere. By the components alone, so
/// that it is the same in a replay.
struct Offer {
    tree: Tree,
    menu: Option<Id>,
    choices: Vec<Id>,
}

fn offer(world: &World) -> Offer {
    let tree = Tree::of(world);
    let menu = (tree.shown()).rfind(|id| has::<Menu>(world, *id).is_some());
    let choices = (tree.shown())
        .filter(|id| can(world, *id) && menu.is_none_or(|menu| tree.is_in(*id, menu)))
        .collect();
    Offer {
        tree,
        menu,
        choices,
    }
}

/// Whether anything can be pressed. Then where it lies has to be known in each tick.
pub fn is_live(world: &World) -> bool {
    let offer = offer(world);
    offer.menu.is_some() || !offer.choices.is_empty()
}

/// First in a tick: which menu the player is in, and so whether the game stands still in it.
pub fn begin(world: &mut World) {
    let menu = offer(world).menu;
    let mut hands = world.resource_mut::<Hands>();
    if hands.menu != menu {
        // What is still down when the last one closes is let go: for the game it was never pressed.
        if menu.is_none() {
            hands.kept = None;
        }
        hands.menu = menu;
        hands.focus = None;
        hands.towards = None;
    }
    let stood = u64::from(stops(world));
    world.resource_mut::<Hands>().stood += stood;
}

/// Gives the keys and buttons back as they are, before new ones are read.
pub fn unmask(world: &mut World) {
    if let Some((keys, buttons)) = world.resource_mut::<Hands>().kept.take() {
        world.insert_resource(keys);
        world.insert_resource(buttons);
    }
}

/// At the start of a tick, when its input has come and before the game reads it.
pub fn act(world: &mut World) {
    let pokes = world.resource_mut::<Fingers>().take_pokes();
    let offer = offer(world);
    let mut hands = world.resource_mut::<Hands>();
    if !hands
        .focus
        .is_some_and(|focus| offer.choices.contains(&focus))
    {
        hands.focus = offer.menu.and_then(|_| offer.choices.first().copied());
    }
    if !hands.down.is_some_and(|down| offer.choices.contains(&down)) {
        hands.down = None;
    }
    let mut deeds = Vec::new();
    if !offer.choices.is_empty() || offer.menu.is_some() {
        point(world, &offer, &mut deeds);
        for poke in pokes {
            let on = hit(world, poke.from, &offer);
            match on.map(|on| (on, has::<Slider>(world, on).is_some())) {
                Some((on, true)) => deeds.extend(touched(world, on, poke.at)),
                Some((on, false)) if poke.is_up && !poke.moved => deeds.push(Deed::Press(on)),
                _ if poke.moved => scroll_at(world, &offer, poke.from, -poke.by.y),
                _ => {}
            }
        }
    }
    if let Some(menu) = offer.menu {
        steer(world, menu, &offer.choices, &mut deeds);
    }
    replay::handle(world, &mut deeds);
    for deed in deeds {
        match deed {
            Deed::Press(id) => press(world, id),
            Deed::Slide(id, to) => slide(world, id, to),
            // It is there: it was shown.
            Deed::Cancel(id) => drop(signal::emit(world, id, "cancelled", |_| Value::Null)),
            Deed::Click => world.resource_mut::<Hands>().clicked = true,
        }
    }
    mask(world);
}

/// What can be pressed at a point of the view, if nothing lies over it.
fn hit(world: &World, at: Vec2, offer: &Offer) -> Option<Id> {
    let Offer { tree, choices, .. } = offer;
    let covers = |id: &Id| {
        choices.contains(id)
            || has::<Panel>(world, *id)
                .is_some_and(|panel| panel.color.alpha() > 0.5 || !panel.picture.is_empty())
    };
    let top = drawn::at(world, tree, at).find(covers)?;
    // What lies in a button is a part of it. The inner one comes last.
    choices.iter().copied().rfind(|id| tree.is_in(top, *id))
}

/// What the editor's pointer means: the box on top there.
pub fn pick(world: &World, at: Vec2) -> Option<Id> {
    drawn::at(world, &Tree::of(world), at).next()
}

/// Whether a finger there is on the interface, so that it is no stick.
pub fn is_at(world: &World, at: Vec2) -> bool {
    let offer = offer(world);
    offer.menu.is_some() || hit(world, at, &offer).is_some()
}

/// Where the pointer is, unless it is caught.
fn pointer(world: &mut World) -> Option<Vec2> {
    let mut windows = world.query_filtered::<(&Window, &CursorOptions), With<PrimaryWindow>>();
    let (window, cursor) = windows.single(world).ok()?;
    (cursor.grab_mode != CursorGrabMode::Locked).then(|| window.physical_cursor_position())?
}

fn point(world: &mut World, offer: &Offer, deeds: &mut Vec<Deed>) {
    let Some(at) = pointer(world) else {
        return;
    };
    let on = hit(world, at, offer);
    let moved = world.resource::<AccumulatedMouseMotion>().delta != Vec2::ZERO;
    let buttons = world.resource::<ButtonInput<MouseButton>>();
    let pressed = buttons.just_pressed(MouseButton::Left);
    let released = buttons.just_released(MouseButton::Left);
    if on.is_some() && pressed {
        deeds.push(Deed::Click);
    }
    let mut hands = world.resource_mut::<Hands>();
    // In a menu the focus stays where it was, for the keys.
    if hands.menu.is_none() || (moved || pressed) && on.is_some() {
        hands.focus = on;
    }
    if pressed {
        hands.down = on;
    }
    let down = hands.down;
    if released {
        hands.down = None;
    }
    if let Some(down) = down {
        match has::<Slider>(world, down) {
            Some(_) => deeds.extend(touched(world, down, at)),
            None if released && on == Some(down) => deeds.push(Deed::Press(down)),
            None => {}
        }
    }
    let notches = world.resource::<AccumulatedMouseScroll>().delta.y;
    if notches != 0.0 {
        /// Pixels that a notch of the wheel scrolls.
        const NOTCH: f32 = 90.0;
        scroll_at(world, offer, at, -notches * NOTCH);
    }
}

fn scroll_at(world: &mut World, offer: &Offer, at: Vec2, by: f32) {
    let scrolls = |id: &Id| has::<Panel>(world, *id).is_some_and(|panel| panel.scrolls);
    let found = drawn::at(world, &offer.tree, at).find(scrolls);
    if let Some(id) = found {
        scroll(world, id, by);
    }
}

fn scroll(world: &mut World, id: Id, by: f32) {
    let most = world.resource::<Drawn>().hidden_height(world, id);
    let mut hands = world.resource_mut::<Hands>();
    let now = hands.scrolled.entry(id).or_default();
    *now = (*now + by).clamp(0.0, most);
}

/// Presses a button, or puts a slider where the point is.
fn touched(world: &World, id: Id, at: Vec2) -> Option<Deed> {
    let Some(slider) = has::<Slider>(world, id) else {
        return Some(Deed::Press(id));
    };
    let rect = world.resource::<Drawn>().rect(world, id)?;
    let part = ((at.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
    slid(id, slider, slider.from.lerp(slider.to, part))
}

/// A slider put there, or where its steps are, if that is another place.
fn slid(id: Id, slider: &Slider, to: f32) -> Option<Deed> {
    let to = match slider.step {
        0.0 => to,
        step => slider.from + ((to - slider.from) / step).round() * step,
    };
    let to = to.clamp(slider.from, slider.to);
    (to != slider.value).then_some(Deed::Slide(id, to))
}

fn slide(world: &mut World, id: Id, value: f32) {
    let entity = world.resource::<Ids>().whole(id);
    if let Some(mut slider) = entity.and_then(|entity| world.get_mut::<Slider>(entity)) {
        slider.value = value;
        world.resource_mut::<History>().revision += 1;
        let _ = signal::emit(world, id, "changed", |_| json!(value));
    }
}

fn press(world: &mut World, id: Id) {
    let entity = world.resource::<Ids>().whole(id);
    let Some(mut button) = entity.and_then(|entity| world.get_mut::<Button>(entity)) else {
        return;
    };
    let mut data = Value::Null;
    if let Some(on) = button.on {
        button.on = Some(!on);
        data = json!(!on);
        world.resource_mut::<History>().revision += 1;
    }
    let _ = signal::emit(world, id, "pressed", |_| data);
}

/// Goes from button to button by keys and gamepads.
fn steer(world: &mut World, menu: Id, choices: &[Id], deeds: &mut Vec<Deed>) {
    /// Ticks until a held key goes on, and between the steps after that.
    const HOLDS: u32 = (0.4 * TICK_HZ) as u32;
    const REPEATS: u32 = (0.1 * TICK_HZ) as u32;
    /// How far the stick has to be pushed.
    const PUSHED: f32 = 0.6;
    let mut gamepads = world.query::<&Gamepad>();
    let gamepads: Vec<&Gamepad> = gamepads.iter(world).collect();
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let taps = &world.resource::<Taps>().0;
    let before = &world.resource::<Hands>().held;
    let is_down =
        |button| taps.contains(&button) || gamepads.iter().any(|gamepad| gamepad.pressed(button));
    let is_new = |all: &[KeyCode], button| {
        let is_tap = taps.contains(&button) || is_down(button) && !before.contains(&button);
        keys.any_just_pressed(all.iter().copied()) || is_tap
    };
    let presses = is_new(
        &[KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space],
        GamepadButton::South,
    );
    let cancels = is_new(&[KeyCode::Escape], GamepadButton::East);
    let is_held = |(_, key, button): &&(Step, KeyCode, Option<GamepadButton>)| {
        keys.pressed(*key) || keys.just_pressed(*key) || button.is_some_and(&is_down)
    };
    let held = STEPS.iter().find(is_held).map(|(step, ..)| *step);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let held = held.map(|step| match (step, shift) {
        (Step::Next, true) => Step::Back,
        (step, _) => step,
    });
    let pushed = gamepads.iter().find_map(|gamepad| {
        let axis = |axis| gamepad.get(axis).unwrap_or_default();
        let stick = vec2(axis(GamepadAxis::LeftStickX), axis(GamepadAxis::LeftStickY));
        let is_sideways = stick.x.abs() > stick.y.abs();
        (stick.length() > PUSHED).then_some(match is_sideways {
            true if stick.x > 0.0 => Step::Right,
            true => Step::Left,
            false if stick.y > 0.0 => Step::Up,
            false => Step::Down,
        })
    });
    let towards = held.or(pushed);
    let mut hands = world.resource_mut::<Hands>();
    let ticks = match (hands.towards, towards) {
        (Some((old, ticks)), Some(now)) if old == now => ticks + 1,
        _ => 0,
    };
    hands.towards = towards.map(|towards| (towards, ticks));
    let focus = hands.focus;
    if let Some(step) = towards
        && (ticks == 0 || ticks >= HOLDS && (ticks - HOLDS).is_multiple_of(REPEATS))
    {
        deeds.extend(go(world, step, choices));
    }
    if cancels {
        deeds.push(Deed::Cancel(menu));
    } else if presses {
        deeds.extend(
            focus
                .filter(|focus| has::<Button>(world, *focus).is_some())
                .map(Deed::Press),
        );
    }
}

/// Moves the focus, or the slider that has it.
fn go(world: &mut World, step: Step, choices: &[Id]) -> Option<Deed> {
    let focus = world.resource::<Hands>().focus?;
    let sideways = match step {
        Step::Left => -1.0,
        Step::Right => 1.0,
        _ => 0.0,
    };
    if sideways != 0.0
        && let Some(slider) = has::<Slider>(world, focus)
    {
        let by = match slider.step {
            0.0 => (slider.to - slider.from) / 20.0,
            step => step,
        };
        return slid(focus, slider, slider.value + sideways * by);
    }
    let (ids, drawn) = (world.resource::<Ids>(), world.resource::<Drawn>());
    let area = |id: Id| {
        let rect = drawn.rect(world, id)?;
        Some(FocusableArea {
            entity: ids.whole(id)?,
            position: rect.center(),
            size: rect.size(),
        })
    };
    let near = |octant| {
        let areas: Vec<FocusableArea> = choices.iter().filter_map(|id| area(*id)).collect();
        let config = AutoNavigationConfig::default();
        let found = find_best_candidate(&area(focus)?, octant, &areas, &config)?;
        (choices.iter().copied()).find(|id| ids.whole(*id) == Some(found))
    };
    let at = choices.iter().position(|id| *id == focus).unwrap_or(0);
    let turned = |by: usize| choices.get((at + by) % choices.len()).copied();
    let next = match step {
        Step::Next => turned(1),
        Step::Back => turned(choices.len() - 1),
        // Over the end it goes on at the other one.
        Step::Up => near(CompassOctant::North).or(choices.last().copied()),
        Step::Down => near(CompassOctant::South).or(choices.first().copied()),
        Step::Left => near(CompassOctant::West),
        Step::Right => near(CompassOctant::East),
    };
    let hidden = drawn.out_of_view(world, next?);
    world.resource_mut::<Hands>().focus = next;
    if let Some((scrolled, by)) = hidden {
        scroll(world, scrolled, by);
    }
    None
}

/// What was for the interface does not reach the game.
fn mask(world: &mut World) {
    let mut gamepads = world.query::<&Gamepad>();
    let down = gamepads.iter(world).flat_map(Gamepad::get_pressed);
    let down: BTreeSet<GamepadButton> = down.copied().collect();
    let keys = world.resource::<ButtonInput<KeyCode>>().clone();
    let buttons = world.resource::<ButtonInput<MouseButton>>().clone();
    let is_down = buttons.pressed(MouseButton::Left);
    let mut hands = world.resource_mut::<Hands>();
    let in_menu = hands.menu.is_some();
    match in_menu {
        true => hands.muted.clone_from(&down),
        false => hands.muted.retain(|button| down.contains(button)),
    }
    hands.held = down;
    if !in_menu && !hands.clicked {
        return;
    }
    hands.clicked &= is_down;
    hands.kept = Some((keys, buttons));
    if in_menu {
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        *world.resource_mut::<AccumulatedMouseMotion>() = default();
        *world.resource_mut::<AccumulatedMouseScroll>() = default();
    } else {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset(MouseButton::Left);
    }
}

/// The `Press` command: as a player would, so only what one could.
pub fn press_it(world: &mut World, id: Id) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    if mode == Mode::Edit {
        return Err(CommandError::WrongMode(mode));
    }
    let entity = world.resource::<Ids>().get(id);
    let entity = entity.ok_or(CommandError::NoEntity(id))?.whole();
    let Some(button) = entity.and_then(|entity| world.get::<Button>(entity)) else {
        return Err(CommandError::NoComponent("Button".into()));
    };
    let Offer {
        tree,
        menu,
        choices,
    } = offer(world);
    if !choices.contains(&id) {
        let is_shown = tree.shown().any(|shown| shown == id);
        let why = match (button.enabled, menu) {
            (false, _) => "it is not enabled".into(),
            (true, Some(menu)) if is_shown => format!("the menu {} lies before it", menu.0),
            _ => "it is not seen; `interface` tells what is".into(),
        };
        return Err(CommandError::BadValue(format!(
            "nobody can press entity {} now: {why}",
            id.0
        )));
    }
    if menu.is_some() {
        world.resource_mut::<Hands>().focus = Some(id);
    }
    press(world, id);
    Ok(())
}

/// The answer to the `Interface` command.
pub fn list(world: &mut World) -> Interface {
    let (language, languages) = words::languages(world);
    let missing = words::missing(world);
    let Offer {
        tree,
        menu,
        choices,
    } = offer(world);
    let drawn = world.resource::<Drawn>();
    let boxes = tree.shown().filter_map(|id| {
        let rect = drawn.rect(world, id)?;
        let button = has::<Button>(world, id);
        Some(ShownBox {
            id,
            name: has::<Name>(world, id).map(Name::to_string),
            rect: [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(f32::round),
            text: drawn.text(id).map(str::to_owned),
            can_press: choices.contains(&id),
            on: button.and_then(|button| button.on),
            value: has::<Slider>(world, id).map(|slider| slider.value),
        })
    });
    Interface {
        boxes: boxes.collect(),
        menu,
        focus: world.resource::<Hands>().focus,
        language,
        languages,
        missing,
    }
}
