//! What the player can do, by name ("jump", "move"), whatever inputs stand for it. The project's input.json says which
//! actions there are, in which contexts, and on which inputs; input.user.json holds the player's own choice of inputs.
//!
//! bevy_enhanced_input works the values out. There an action and a context are Rust types; here they are data, so there is
//! one type of each and an entity for every one. Every input goes in by name as a custom one, read for the tick by `feed`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use bevy::input::InputSystems;
use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadInput, GamepadRumbleIntensity, GamepadRumbleRequest,
};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy_enhanced_input::prelude::{
    Action as Acting, ActionEvents, ActionMock, ActionOf, ActionSettings, ActionValue,
    ActionsQuery, Binding as Bound, BindingOf, ContextActivity, ContextPriority, ContextTime,
    CustomInput, CustomInputs, DeadZone as Dead, DeadZoneKind, Down, EnhancedInputPlugin,
    ExponentialCurve, InputAction, InputContextAppExt, InputModifier, InputModifierAppExt,
    MockSpan, TriggerState,
};
use locus_protocol::{ActionKind, Actions, Amount, Binding, CommandError, Context, DeadZone, Mode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::author::close;
use crate::instance::{Stamp, stamp};
use crate::mode::{self, Game};
use crate::scene::{file_error, write_whole};
use crate::script::{Project, own_files};
use crate::touch::Fingers;
use crate::{input, interface, replay};

const FILE: &str = "input.json";
const OWN_FILE: &str = "input.user.json";

/// The one type of context.
#[derive(Component)]
struct Layer;

/// The one type of action. One with a single axis leaves the second at 0.
#[derive(InputAction)]
#[action_output(Vec2)]
struct Any;

/// `Binding::to`.
#[derive(Component, Clone, Copy, Debug)]
struct Toward(Vec2);

impl InputModifier for Toward {
    fn transform(&mut self, _: &ActionsQuery, _: &ContextTime, value: ActionValue) -> ActionValue {
        (value.as_axis2d().x * self.0).into()
    }
}

#[derive(Clone, Copy)]
enum Source {
    Key(KeyCode),
    MouseButton(MouseButton),
    /// How much of the pointer's motion, right and down.
    Motion(Vec2),
    Wheel(Vec2),
    /// How far the finger on the left pushes, right and up.
    TouchStick(Vec2),
    /// How much of the motion of the fingers on the right, right and down.
    TouchTurn(Vec2),
    TouchTap,
    Gamepad(GamepadInput),
}

/// Inputs by name, beside the keys and what a gamepad has.
const SOURCES: [(&str, Source); 9] = [
    ("MouseX", Source::Motion(Vec2::X)),
    ("MouseY", Source::Motion(Vec2::Y)),
    ("WheelX", Source::Wheel(Vec2::X)),
    ("WheelY", Source::Wheel(Vec2::Y)),
    ("TouchStickX", Source::TouchStick(Vec2::X)),
    ("TouchStickY", Source::TouchStick(Vec2::Y)),
    ("TouchTurnX", Source::TouchTurn(Vec2::X)),
    ("TouchTurnY", Source::TouchTurn(Vec2::Y)),
    ("TouchTap", Source::TouchTap),
];

/// What the two files say, and what became of it.
#[derive(Resource, Default)]
struct Map {
    contexts: Vec<Context>,
    rebound: Rebound,
    /// The contexts turned on or off since the game began.
    turned: BTreeMap<String, bool>,
    /// The versions of the files that were read last.
    stamps: Option<[Stamp; 2]>,
    /// Why a file's newest version isn't used.
    trouble: Option<String>,
    /// By action.
    acting: BTreeMap<String, (ActionKind, Entity)>,
    /// By input, all that ever had a binding.
    sources: BTreeMap<String, (Source, CustomInput)>,
}

pub type Rebound = BTreeMap<String, Vec<Binding>>;

/// The gamepad buttons that went down since the last tick, also if they are up again.
#[derive(Resource, Default)]
pub struct Taps(pub BTreeSet<GamepadButton>);

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    contexts: Vec<Context>,
}

/// An action in one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// Right and up. Only the first number for an axis; that is 1 or 0 for a button.
    pub value: Vec2,
    pub down: bool,
    /// In this tick and not in the one before.
    pub pressed: bool,
    /// In the tick before and not in this one.
    pub released: bool,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Map>()
        .init_resource::<Taps>()
        .add_plugins(EnhancedInputPlugin)
        .add_input_modifier::<Toward>()
        .add_input_context_to::<FixedPreUpdate, Layer>()
        .add_systems(
            PreUpdate,
            (
                catch_taps.after(InputSystems),
                refresh.before(crate::execute::work),
            ),
        );
}

/// An action as it is in this tick, or was in the last.
pub fn read(world: &World, name: &str) -> Result<Reading, CommandError> {
    let map = world.resource::<Map>();
    let (kind, entity) = map
        .acting
        .get(name)
        .ok_or_else(|| unknown_action(map, name))?;
    let action = world.entity(*entity);
    let events = action.get::<ActionEvents>().copied().unwrap_or_default();
    let down = action.get::<TriggerState>() == Some(&TriggerState::Fired);
    let value = match kind {
        ActionKind::Button => vec2(f32::from(down), 0.0),
        ActionKind::Axis | ActionKind::Axis2 => action
            .get::<ActionValue>()
            .map_or(Vec2::ZERO, |value| value.as_axis2d()),
    };
    Ok(Reading {
        value,
        down,
        pressed: events.contains(ActionEvents::START),
        released: events.contains(ActionEvents::COMPLETE),
    })
}

/// An action's value as commands and scripts give it.
pub fn amount(world: &World, name: &str) -> Result<Amount, CommandError> {
    let value = read(world, name)?.value;
    Ok(match world.resource::<Map>().acting[name].0 {
        ActionKind::Button | ActionKind::Axis => Amount::One(value.x),
        ActionKind::Axis2 => Amount::Two(value.into()),
    })
}

/// Of the project's actions.
pub fn names(world: &World) -> impl Iterator<Item = &str> {
    let map = world.resource::<Map>();
    map.acting.keys().map(String::as_str)
}

/// The answer to the `Actions` command.
pub fn list(world: &World) -> Result<Actions, CommandError> {
    let map = world.resource::<Map>();
    if let Some(trouble) = &map.trouble {
        return Err(CommandError::File(trouble.clone()));
    }
    let value = |name: &str| Ok((name.to_owned(), amount(world, name)?));
    let contexts = map.contexts.iter().cloned();
    Ok(Actions {
        contexts: contexts
            .map(|context| Context {
                active: map.is_active(&context),
                ..context
            })
            .collect(),
        rebound: map.rebound.clone(),
        values: names(world)
            .map(value)
            .collect::<Result<_, CommandError>>()?,
    })
}

/// Whether the motion of the pointer goes into this action now.
pub fn is_by_pointer(world: &World, name: &str) -> bool {
    let map = world.resource::<Map>();
    let active = (map.contexts.iter()).filter(|context| map.is_active(context));
    let action = (active.flat_map(|context| &context.actions)).find(|action| action.name == name);
    action.is_some_and(|action| {
        let bindings = map.rebound.get(name).unwrap_or(&action.bindings);
        (bindings.iter()).any(|binding| matches!(source(&binding.input), Ok(Source::Motion(_))))
    })
}

/// Turns a context on or off until the game ends.
pub fn use_context(world: &mut World, name: &str, active: bool) -> Result<(), CommandError> {
    let mode = world.resource::<Game>().mode();
    if mode == Mode::Edit {
        return Err(CommandError::WrongMode(mode));
    }
    let mut map = world.resource_mut::<Map>();
    if !map.contexts.iter().any(|context| context.name == name) {
        let names = map.contexts.iter().map(|context| context.name.as_str());
        return Err(unknown("context", name, names));
    }
    map.turned.insert(name.into(), active);
    let mut layers = world.query_filtered::<(Entity, &Name), With<Layer>>();
    let layer = layers.iter(world).find(|(_, of)| of.as_str() == name);
    let layer = layer.expect("every context has one").0;
    world
        .entity_mut(layer)
        .insert(ContextActivity::<Layer>::new(active));
    Ok(())
}

/// Puts an action on the player's own inputs, or with `None` back on the project's.
pub fn rebind(
    world: &mut World,
    action: &str,
    bindings: Option<Vec<Binding>>,
) -> Result<(), CommandError> {
    if replay::is_on(world) {
        return Err(CommandError::BadValue(
            "a game that is recorded or replayed keeps its inputs: stop it first".into(),
        ));
    }
    let path = own_files(world).join(OWN_FILE);
    let map = world.resource::<Map>();
    if let Some(trouble) = &map.trouble {
        // Written anew, a broken file would lose what is in it.
        return Err(CommandError::File(trouble.clone()));
    }
    if !map.acting.contains_key(action) {
        return Err(unknown_action(map, action));
    }
    let mut rebound = map.rebound.clone();
    match bindings {
        Some(bindings) => {
            check_bindings(&bindings).map_err(CommandError::BadValue)?;
            rebound.insert(action.into(), bindings);
        }
        None => drop(rebound.remove(action)),
    }
    let text = serde_json::to_string_pretty(&rebound).expect("plain data");
    write_whole(&path, &text).map_err(|error| file_error(&path, error))?;
    world.resource_mut::<Map>().rebound = rebound;
    build(world);
    Ok(())
}

/// The contexts that this game turned on or off.
pub fn turned(world: &World) -> &BTreeMap<String, bool> {
    &world.resource::<Map>().turned
}

/// The player's own inputs, by action.
pub fn rebound(world: &World) -> &Rebound {
    &world.resource::<Map>().rebound
}

/// Goes by somebody else's own inputs until `give_back`.
pub fn borrow(world: &mut World, rebound: Rebound) {
    world.resource_mut::<Map>().rebound = rebound;
    build(world);
}

pub fn give_back(world: &mut World) {
    world.resource_mut::<Map>().stamps = None;
    refresh(world);
}

/// What the `Hold` command holds of actions, checked.
pub fn held(
    world: &World,
    actions: &BTreeMap<String, Amount>,
) -> Result<BTreeMap<String, Vec2>, CommandError> {
    let map = world.resource::<Map>();
    let held = |(name, amount): (&String, &Amount)| {
        let (kind, _) = map
            .acting
            .get(name)
            .ok_or_else(|| unknown_action(map, name))?;
        let value = match (kind, amount) {
            (ActionKind::Button | ActionKind::Axis, Amount::One(one)) => vec2(*one, 0.0),
            (ActionKind::Axis2, Amount::Two(two)) => (*two).into(),
            (_, Amount::Two(_)) => {
                return Err(CommandError::BadValue(format!("{name} takes one number")));
            }
            (_, Amount::One(_)) => {
                let text = format!("{name} takes two numbers, right and up, such as [0, 1]");
                return Err(CommandError::BadValue(text));
            }
        };
        Ok((name.clone(), value))
    };
    actions.iter().map(held).collect()
}

/// Shakes every gamepad for a while. Both motors take 0 to 1.
pub fn rumble(world: &mut World, strong: f32, weak: f32, seconds: f32) {
    let mut gamepads = world.query_filtered::<Entity, With<Gamepad>>();
    let requests: Vec<_> = (gamepads.iter(world))
        .map(|gamepad| GamepadRumbleRequest::Add {
            duration: Duration::try_from_secs_f32(seconds).unwrap_or_default(),
            intensity: GamepadRumbleIntensity {
                strong_motor: strong.clamp(0.0, 1.0),
                weak_motor: weak.clamp(0.0, 1.0),
            },
            gamepad,
        })
        .collect();
    world.write_message_batch(requests);
}

fn unknown(what: &str, name: &str, known: impl Iterator<Item = impl AsRef<str>>) -> CommandError {
    let known: Vec<_> = known.collect();
    let close = close(name, known.iter().map(AsRef::as_ref));
    CommandError::BadValue(format!(
        "there is no {what} {name:?}; close to it: {close:?}; the project's are in {FILE}"
    ))
}

fn unknown_action(map: &Map, name: &str) -> CommandError {
    unknown("action", name, map.acting.keys())
}

impl Map {
    fn is_active(&self, context: &Context) -> bool {
        *self.turned.get(&context.name).unwrap_or(&context.active)
    }
}

/// Reads the files anew if they changed.
pub fn refresh(world: &mut World) {
    if replay::is_on(world) {
        return;
    }
    let Project(project) = world.resource();
    let own = own_files(world);
    let stamps = [stamp(project, FILE), stamp(own, OWN_FILE)];
    if world.resource::<Map>().stamps == Some(stamps) {
        return;
    }
    let contexts = load(project, FILE, |file: &File| check(&file.contexts));
    let rebound = load(own, OWN_FILE, |rebound: &Rebound| {
        rebound
            .values()
            .try_for_each(|bindings| check_bindings(bindings))
    });
    let mut map = world.resource_mut::<Map>();
    let before = (map.contexts.clone(), map.rebound.clone());
    map.stamps = Some(stamps);
    map.trouble = None;
    match contexts {
        Ok(file) => map.contexts = file.contexts,
        Err(trouble) => map.trouble = Some(trouble),
    }
    match rebound {
        Ok(rebound) => map.rebound = rebound,
        Err(trouble) => map.trouble = Some(trouble),
    }
    if let Some(trouble) = &map.trouble {
        error!("the actions stay as they were: {trouble}");
    }
    // Building lets go of what is down, which a file that was only saved again must not do to a game.
    if before != (map.contexts.clone(), map.rebound.clone()) {
        build(world);
    }
}

/// A file that isn't there is an empty one.
fn load<T: DeserializeOwned + Default>(
    project: &Path,
    file: &str,
    check: impl Fn(&T) -> Result<(), String>,
) -> Result<T, String> {
    let text = match fs::read_to_string(project.join(file)) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(error) => return Err(format!("{file}: {error}")),
    };
    let data = serde_json::from_str(&text).map_err(|error| format!("{file}: {error}"))?;
    check(&data).map_err(|error| format!("{file}: {error}"))?;
    Ok(data)
}

fn check(contexts: &[Context]) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for context in contexts {
        if !names.insert(("context", &context.name)) {
            return Err(format!("there are two contexts {:?}", context.name));
        }
        for action in &context.actions {
            if !names.insert(("action", &action.name)) {
                return Err(format!("there are two actions {:?}", action.name));
            }
            let checked = check_bindings(&action.bindings)
                .and_then(|()| check_dead_zone(action.dead_zone))
                .and_then(|()| match action.curve {
                    Some(curve) if !(curve.is_finite() && curve > 0.0) => {
                        Err("a curve is a power above 0".into())
                    }
                    _ => Ok(()),
                });
            checked.map_err(|error| format!("{}: {error}", action.name))?;
        }
    }
    Ok(())
}

fn check_bindings(bindings: &[Binding]) -> Result<(), String> {
    bindings.iter().try_for_each(|binding| {
        source(&binding.input)?;
        check_dead_zone(binding.dead_zone)
    })
}

fn check_dead_zone(zone: Option<DeadZone>) -> Result<(), String> {
    match zone {
        Some(zone) if !(0.0 <= zone.lower && zone.lower < zone.upper && zone.upper.is_finite()) => {
            Err("a dead zone goes from a lower value, not below 0, to a higher upper one".into())
        }
        _ => Ok(()),
    }
}

fn source(name: &str) -> Result<Source, String> {
    let gamepad = |name: &str| {
        let button = input::named::<GamepadButton>(name).map(GamepadInput::from);
        button.or_else(|| input::named::<GamepadAxis>(name).map(GamepadInput::from))
    };
    let key = || input::named(name).map(Source::Key);
    let button = || {
        let mut buttons = input::BUTTONS.iter();
        buttons.find_map(|(button, of)| (*button == name).then_some(Source::MouseButton(*of)))
    };
    let other = || {
        SOURCES
            .iter()
            .find_map(|(other, of)| (*other == name).then_some(*of))
    };
    let pad = || gamepad(name.strip_prefix("Gamepad")?).map(Source::Gamepad);
    (key().or_else(button).or_else(other).or_else(pad)).ok_or_else(|| {
        let pads = input::variants::<GamepadButton>().chain(input::variants::<GamepadAxis>());
        let others = input::names().chain(SOURCES.map(|(name, _)| name));
        let known: Vec<String> = (others.map(str::to_owned))
            .chain(pads.map(|name| format!("Gamepad{name}")))
            .collect();
        let close = close(name, known.iter().map(String::as_str));
        format!("there is no input {name:?}; close to it: {:?}", close)
    })
}

/// Makes the entities anew that bevy_enhanced_input goes by. What is down then counts as pressed again.
fn build(world: &mut World) {
    let mut layers = world.query_filtered::<Entity, With<Layer>>();
    for layer in layers.iter(world).collect::<Vec<_>>() {
        // Its actions and their bindings go with it.
        world.despawn(layer);
    }
    let mut map = std::mem::take(&mut *world.resource_mut::<Map>());
    map.acting.clear();
    for context in &map.contexts {
        let layer = world.spawn((
            Name::new(context.name.clone()),
            Layer,
            ContextPriority::<Layer>::new(context.priority as usize),
            ContextActivity::<Layer>::new(map.is_active(context)),
        ));
        let layer = layer.id();
        for action in &context.actions {
            let settings = ActionSettings {
                consume_input: !action.shares,
                ..default()
            };
            let mut acting = world.spawn((
                Acting::<Any>::new(),
                ActionOf::<Layer>::new(layer),
                settings,
            ));
            shape(&mut acting, action.dead_zone, action.curve);
            if action.kind == ActionKind::Button {
                acting.insert(Down::default());
            }
            let acting = acting.id();
            map.acting
                .insert(action.name.clone(), (action.kind, acting));
            for binding in map.rebound.get(&action.name).unwrap_or(&action.bindings) {
                let (_, custom) = *map.sources.entry(binding.input.clone()).or_insert_with(|| {
                    let source = source(&binding.input).expect("checked");
                    (
                        source,
                        world.resource_mut::<CustomInputs>().register_input(),
                    )
                });
                let mut bound = world.spawn((Bound::Custom(custom), BindingOf(acting)));
                shape(&mut bound, binding.dead_zone, None);
                bound.insert(Toward(binding.to.into()));
            }
        }
    }
    world.insert_resource(map);
}

/// The modifiers work in the order they are put in.
fn shape(entity: &mut EntityWorldMut, zone: Option<DeadZone>, curve: Option<f32>) {
    if let Some(zone) = zone {
        entity.insert(Dead {
            kind: match zone.each_axis {
                true => DeadZoneKind::Axial,
                false => DeadZoneKind::Radial,
            },
            lower_threshold: zone.lower,
            upper_threshold: zone.upper,
        });
    }
    if let Some(curve) = curve {
        entity.insert(ExponentialCurve::splat(curve));
    }
}

/// For the start of a game and its end: contexts as input.json has them, and nothing down.
pub fn reset(world: &mut World) {
    world.resource_mut::<Map>().turned.clear();
    world.insert_resource(Taps::default());
    build(world);
}

fn catch_taps(world: &mut World) {
    if !mode::ticking(world) {
        world.insert_resource(Taps::default());
        return;
    }
    let mut gamepads = world.query::<&Gamepad>();
    let new: Vec<_> = (gamepads.iter(world))
        .flat_map(|gamepad| gamepad.get_just_pressed().copied())
        .collect();
    world.resource_mut::<Taps>().0.extend(new);
}

/// At the start of a tick, after `input::deliver`: gives the actions their inputs, and those of the `Hold` command their
/// values.
pub fn feed(world: &mut World) {
    let taps = std::mem::take(&mut *world.resource_mut::<Taps>());
    let touched = world.resource_mut::<Fingers>().take();
    let mut gamepads = world.query::<&Gamepad>();
    let gamepads: Vec<&Gamepad> = gamepads.iter(world).collect();
    let silent = interface::takes_input(world);
    let amount = |source: Source| match source {
        _ if silent => 0.0,
        Source::Gamepad(GamepadInput::Button(button)) if interface::is_muted(world, button) => 0.0,
        // Down and up again since the last tick is down for this one.
        Source::Key(key) => {
            let keys = world.resource::<ButtonInput<KeyCode>>();
            f32::from(keys.pressed(key) || keys.just_pressed(key))
        }
        Source::MouseButton(button) => {
            let buttons = world.resource::<ButtonInput<MouseButton>>();
            f32::from(buttons.pressed(button) || buttons.just_pressed(button))
        }
        Source::Motion(part) => world.resource::<AccumulatedMouseMotion>().delta.dot(part),
        Source::Wheel(part) => world.resource::<AccumulatedMouseScroll>().delta.dot(part),
        Source::TouchStick(part) => touched.stick.dot(part),
        Source::TouchTurn(part) => touched.motion.dot(part),
        Source::TouchTap => f32::from(touched.tapped),
        Source::Gamepad(GamepadInput::Button(button)) if taps.0.contains(&button) => 1.0,
        // Whichever gamepad it is on. The one that is moved most counts.
        Source::Gamepad(input) => (gamepads.iter())
            .filter_map(|gamepad| gamepad.get(input))
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or_default(),
    };
    let map = world.resource::<Map>();
    let amounts: Vec<_> = (map.sources.iter())
        .map(|(name, (source, custom))| (name.clone(), *source, *custom, amount(*source)))
        .collect();
    // Those that the tick has not from `input`.
    let is_other = |source: &Source| {
        matches!(
            source,
            Source::Gamepad(_) | Source::TouchStick(_) | Source::TouchTurn(_) | Source::TouchTap
        )
    };
    let mut others: BTreeMap<String, f32> = (amounts.iter())
        .filter(|(_, source, _, amount)| is_other(source) && *amount != 0.0)
        .map(|(name, .., amount)| (name.clone(), *amount))
        .collect();
    replay::feel(world, &mut others);
    let inputs: Vec<_> = (amounts.into_iter())
        .map(|(name, source, custom, amount)| match is_other(&source) {
            true => (
                custom,
                others.get(&name).copied().unwrap_or_default().into(),
            ),
            false => (custom, amount.into()),
        })
        .collect();
    let map = world.resource::<Map>();
    let held = input::held(world);
    let mocks: Vec<_> = (map.acting.iter())
        .map(|(name, (kind, entity))| {
            let value = held.get(name).copied().filter(|_| !silent);
            let down = value.is_some_and(|value| match kind {
                ActionKind::Button => value.x >= Down::default().actuation,
                ActionKind::Axis | ActionKind::Axis2 => value != Vec2::ZERO,
            });
            let state = match down {
                true => TriggerState::Fired,
                false => TriggerState::None,
            };
            let mut mock = ActionMock::new(state, value.unwrap_or_default(), MockSpan::Manual);
            mock.enabled = value.is_some();
            (*entity, mock)
        })
        .collect();
    world.resource_mut::<CustomInputs>().extend(inputs);
    for (entity, mock) in mocks {
        world.entity_mut(entity).insert(mock);
    }
}
