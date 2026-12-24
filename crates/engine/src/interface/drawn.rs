//! What Bevy draws of the interface: nodes of its own for every box that is seen, made and changed as the components say.
//! They are not the scene's entities, as Bevy lays nothing out that is below an entity of the world, and a picture that
//! somebody takes has nodes of its own.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::text::{FontSize, FontSource, FontWeight, LineBreak};
use bevy::ui::{
    BackgroundGradient, CalculatedClip, ColorStop, ComputedNode, GlobalZIndex, LinearGradient,
    ScrollPosition, UiGlobalTransform, UiScale, UiSystems, UiTargetCamera,
};
use locus_protocol::{Id, Mode};
use serde_json::Value;

use super::{
    Align, Arrange, Bar, Button, Extent, Hands, Label, Lines, Panel, Pin, Slider, Spread, Towards,
    Worth, can,
};
use crate::author::Authored;
use crate::bones::Found;
use crate::cameras::{self, Eye, Shutter};
use crate::ids::{Ids, SceneId};
use crate::instance::{Inner, Stamp, stamp};
use crate::look::{Selection, Sight};
use crate::mode::Game;
use crate::model::ASSETS;
use crate::script::Project;
use crate::words;

/// How many of the interface's pixels the shorter side of the screen has.
const ACROSS: f32 = 1080.0;
/// How much is left of the colour of what can't be pressed.
const DIMMED: f32 = 0.4;

/// A `Shutter` whose picture is of the game as a player sees it.
#[derive(Component)]
pub struct Interfaced;

struct Item {
    id: Id,
    entity: Entity,
    /// The box that it is in, by its place in the list.
    above: Option<usize>,
}

/// The boxes that are seen, each before those in it and in the order in which they are drawn. By the components alone.
#[derive(Default)]
pub struct Tree(Vec<Item>);

/// Where an entity comes among those beside it: by its `order`, then as in its own file, then by whose file it is.
type Place = (i32, Id, Id);

impl Tree {
    pub fn of(world: &World) -> Self {
        let Some(mut panels) = world.try_query_filtered::<Entity, With<Panel>>() else {
            return Self::default();
        };
        let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
        let root = |entity: Entity| {
            std::iter::successors(Some(entity), above)
                .filter(|entity| world.get::<Panel>(*entity).is_some())
                .last()
        };
        // Who edits sees what is being worked on, also a menu that is hidden until somebody opens it.
        let editing = (world.resource::<Game>().mode() == Mode::Edit).then(|| {
            let ids = world.resource::<Ids>();
            let chosen = world.resource::<Selection>().0.iter();
            let chosen: Vec<Entity> = chosen.filter_map(|id| ids.whole(*id)).collect();
            let roots: BTreeSet<Entity> = chosen.iter().filter_map(|one| root(*one)).collect();
            let line = |entity: Entity| std::iter::successors(Some(entity), above);
            let open: BTreeSet<Entity> = chosen.into_iter().flat_map(line).collect();
            (roots, open)
        });
        let place = |entity: Entity| -> Option<Place> {
            let id = world.get::<SceneId>(entity)?.0;
            let own = world.get::<Inner>(entity).map_or(id, |inner| inner.own);
            let order = world.get::<Panel>(entity).map_or(0, |panel| panel.order);
            Some((order, own, id))
        };
        let mut found: Vec<(Vec<Place>, Entity)> = Vec::new();
        for entity in panels.iter(world) {
            let top = root(entity).expect("it is one itself");
            let is_seen = match &editing {
                None => cameras::is_visible(world, entity),
                Some((roots, open)) => {
                    let mut line = std::iter::successors(Some(entity), above);
                    let is_shut = |entity: &Entity| {
                        world.get::<Visibility>(*entity) == Some(&Visibility::Hidden)
                            && !open.contains(entity)
                            && *entity != top
                    };
                    roots.contains(&top)
                        && !line
                            .by_ref()
                            .take_while(|entity| *entity != top)
                            .any(|one| is_shut(&one))
                }
            };
            if !is_seen {
                continue;
            }
            let mut line = Vec::new();
            let mut at = Some(entity);
            while let Some(entity) = at {
                line.extend(place(entity));
                at = above(&entity).filter(|_| entity != top);
            }
            line.reverse();
            found.push((line, entity));
        }
        found.sort_unstable();
        let mut known: HashMap<Entity, usize> = HashMap::new();
        let mut items = Vec::new();
        for (line, entity) in found {
            let near = std::iter::successors(above(&entity), above)
                .find(|entity| world.get::<Panel>(*entity).is_some());
            known.insert(entity, items.len());
            items.push(Item {
                id: line.last().expect("it has an id").2,
                entity,
                above: near.and_then(|near| known.get(&near).copied()),
            });
        }
        Self(items)
    }

    pub fn shown(&self) -> impl DoubleEndedIterator<Item = Id> {
        self.0.iter().map(|item| item.id)
    }

    fn find(&self, id: Id) -> Option<usize> {
        self.0.iter().position(|item| item.id == id)
    }

    /// A box and those that it is in, from the inner to the outer.
    fn line(&self, at: usize) -> impl Iterator<Item = &Item> {
        std::iter::successors(self.0.get(at), |item| self.0.get(item.above?))
    }

    /// Whether it is that one or in it.
    pub fn is_in(&self, id: Id, other: Id) -> bool {
        let at = self.find(id);
        at.is_some_and(|at| self.line(at).any(|item| item.id == other))
    }
}

/// How a box looks: all that Bevy is told of it.
#[derive(Clone, PartialEq)]
struct Dress {
    node: Node,
    color: Color,
    border: Color,
    ring: Color,
    filled: Option<BackgroundGradient>,
    picture: Option<(Handle<Image>, NodeImageMode)>,
    scrolled: f32,
    dim: f32,
}

#[derive(Clone, PartialEq)]
struct Written {
    text: String,
    font: Handle<Font>,
    label: Label,
    dim: f32,
}

/// One that lies on the screen: over all of it, or shifted so that it is over a place in the world.
#[derive(Clone, Copy, PartialEq)]
struct Sheet {
    /// Its place among them, from the lowest.
    rank: i32,
    shift: Option<Vec2>,
}

struct Nodes {
    id: Id,
    node: Entity,
    dress: Dress,
    text: Option<(Entity, Written)>,
}

/// The nodes for one camera.
struct Drawing {
    camera: Entity,
    /// What it was made for. With another tree it is made anew.
    tree: Vec<(Id, Option<usize>, bool)>,
    sheets: Vec<(Entity, Sheet)>,
    nodes: Vec<Nodes>,
}

#[derive(Resource, Default)]
pub struct Drawn {
    /// The view first.
    drawings: Vec<Drawing>,
    /// Frames since a font or a picture came. Bevy needs some until it knows them.
    still: u32,
}

/// Pictures and fonts in use, by their paths in `assets/`. Read at once, so that no box has another size in the next run.
#[derive(Resource, Default)]
struct Files {
    fonts: BTreeMap<String, (Stamp, Handle<Font>)>,
    pictures: BTreeMap<String, (Stamp, Handle<Image>)>,
    own: [Handle<Font>; 2],
}

const STILL: u32 = 3;

pub fn plugin(app: &mut App) {
    app.init_resource::<Drawn>()
        .init_resource::<Files>()
        .add_systems(
            Startup,
            |mut fonts: ResMut<Assets<Font>>, mut files: ResMut<Files>| {
                let own: [&[u8]; 2] = [
                    include_bytes!("../../fonts/FiraSans-Regular.ttf"),
                    include_bytes!("../../fonts/FiraSans-Bold.ttf"),
                ];
                files.own = own.map(|font| fonts.add(Font::from_bytes(font.to_vec())));
            },
        )
        .add_systems(
            PostUpdate,
            draw.after(cameras::choose).before(UiSystems::Prepare),
        );
}

/// Whether all boxes are drawn with their own fonts and pictures. Where they lie is worked out in the same frame.
pub fn settle(world: &World) -> bool {
    let drawn = world.resource::<Drawn>();
    let is_empty = drawn
        .drawings
        .iter()
        .all(|drawing| drawing.nodes.is_empty());
    is_empty || drawn.still >= STILL
}

impl Drawn {
    fn of(&self, id: Id) -> Option<&Nodes> {
        let nodes = &self.drawings.first()?.nodes;
        nodes.iter().find(|nodes| nodes.id == id)
    }

    /// Where it is in the view, in the view's pixels.
    pub fn rect(&self, world: &World, id: Id) -> Option<Rect> {
        let node = self.of(id)?.node;
        let size = world.get::<ComputedNode>(node)?.size;
        let middle = world.get::<UiGlobalTransform>(node)?.translation;
        Some(Rect::from_center_size(middle, size))
    }

    /// What its label says now.
    pub fn text(&self, id: Id) -> Option<&str> {
        Some(&self.of(id)?.text.as_ref()?.1.text)
    }

    /// How much of what is in it is too high for it, in its own pixels.
    pub fn hidden_height(&self, world: &World, id: Id) -> f32 {
        let node = self
            .of(id)
            .and_then(|nodes| world.get::<ComputedNode>(nodes.node));
        node.map_or(0.0, |node| {
            ((node.content_size.y - node.size.y) * node.inverse_scale_factor).max(0.0)
        })
    }

    /// The box that has to scroll for this one to be seen, and by how much.
    pub fn out_of_view(&self, world: &World, id: Id) -> Option<(Id, f32)> {
        let tree = Tree::of(world);
        let is_scrolled = |item: &&Item| {
            world
                .get::<Panel>(item.entity)
                .is_some_and(|panel| panel.scrolls)
        };
        let outer = tree.line(tree.find(id)?).skip(1).find(is_scrolled)?.id;
        let (inner, view) = (self.rect(world, id)?, self.rect(world, outer)?);
        let scale = world
            .get::<ComputedNode>(self.of(outer)?.node)?
            .inverse_scale_factor;
        let below = (inner.max.y - view.max.y).max(0.0);
        let above = (view.min.y - inner.min.y).max(0.0);
        let by = if above > 0.0 { -above } else { below };
        (by != 0.0).then_some((outer, by * scale))
    }
}

/// The boxes at a point of the view, the one on top first.
pub fn at(world: &World, tree: &Tree, point: Vec2) -> impl Iterator<Item = Id> {
    let drawn = world.resource::<Drawn>();
    let is_there = move |id: &Id| {
        let Some(Nodes { node, .. }) = drawn.of(*id) else {
            return false;
        };
        let (Some(size), Some(place)) = (
            world.get::<ComputedNode>(*node),
            world.get::<UiGlobalTransform>(*node),
        ) else {
            return false;
        };
        let clip = world.get::<CalculatedClip>(*node);
        size.contains_point(*place, point) && clip.is_none_or(|clip| clip.contains_point(point))
    };
    tree.shown().rev().filter(is_there)
}

fn nearest(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    rounded.to_string()
}

fn as_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => nearest(number.as_f64().unwrap_or_default()),
        Value::Null => "?".into(),
        other => other.to_string(),
    }
}

/// What it is now. Null if what it names is not there.
fn worth(world: &World, entity: Entity, worth: &Worth) -> Value {
    let Worth::Of {
        entity: of,
        component,
        path,
    } = worth
    else {
        return match worth {
            Worth::Text(text) => text.clone().into(),
            Worth::Number(number) => (*number).into(),
            Worth::Of { .. } => unreachable!("is taken above"),
        };
    };
    let kinds = world.resource::<Authored>();
    let Ok(kind) = kinds.find(component) else {
        return Value::Null;
    };
    let registry = world.resource::<AppTypeRegistry>().read();
    let read = |entity: Found| entity.value(world, kind, &registry);
    let value = match of {
        0 => {
            let above = |entity: &Entity| world.get::<ChildOf>(*entity).map(ChildOf::parent);
            std::iter::successors(Some(entity), above).find_map(|above| read(above.into()))
        }
        id => world.resource::<Ids>().get(Id(*id)).and_then(read),
    };
    let mut value = value.unwrap_or_default();
    for part in path.split('.').filter(|part| !part.is_empty()) {
        value = match (&mut value, part.parse::<usize>()) {
            (Value::Array(all), Ok(at)) => all.get_mut(at).map(Value::take),
            (Value::Object(all), _) => all.remove(part),
            _ => None,
        }
        .unwrap_or_default();
    }
    value
}

fn words_of(world: &World, entity: Entity, label: &Label) -> String {
    let with = (label.with.iter()).map(|(name, of)| (name.clone(), worth(world, entity, of)));
    let with: BTreeMap<String, Value> = with.collect();
    let said = (!label.key.is_empty()).then(|| words::say(world, &label.key, &with));
    said.flatten().unwrap_or_else(|| {
        let put = |text: String, (name, value): (&String, &Value)| {
            text.replace(&format!("{{{name}}}"), &as_text(value))
        };
        with.iter().fold(label.text.clone(), put)
    })
}

/// Reads a file anew if it changed.
fn load<A: Asset>(
    known: &mut BTreeMap<String, (Stamp, Handle<A>)>,
    assets: &mut Assets<A>,
    project: &Path,
    file: &str,
    read: impl Fn(Vec<u8>) -> Option<A>,
) -> bool {
    let assets_directory = project.join(ASSETS);
    let now = stamp(&assets_directory, file);
    if known.get(file).is_some_and(|(stamp, _)| *stamp == now) {
        return false;
    }
    let asset = fs::read(assets_directory.join(file)).ok().and_then(read);
    match (asset, known.get_mut(file)) {
        (Some(asset), _) => drop(known.insert(file.into(), (now, assets.add(asset)))),
        // It stays as it was. One that is wrong from the beginning is seen as nothing.
        (None, Some((stamp, _))) => *stamp = now,
        (None, None) => {
            warn!("{file} can't be read as a font or a picture");
            known.insert(file.into(), (now, Handle::default()));
        }
    }
    true
}

/// Has the files of these boxes ready. Whether one came anew.
fn load_all(world: &mut World, tree: &Tree) -> bool {
    let project = world.resource::<Project>().0.clone();
    let mut files = std::mem::take(&mut *world.resource_mut::<Files>());
    let mut is_new = false;
    let mut wanted = BTreeSet::new();
    for item in &tree.0 {
        let picture = world
            .get::<Panel>(item.entity)
            .map(|panel| panel.picture.clone());
        let font = world
            .get::<Label>(item.entity)
            .map(|label| label.font.clone());
        wanted.extend(
            [picture, font]
                .into_iter()
                .flatten()
                .filter(|file| !file.is_empty()),
        );
    }
    for file in wanted {
        let ending = Path::new(&file)
            .extension()
            .and_then(|ending| ending.to_str());
        is_new |= if ending.is_some_and(|ending| super::FONTS.contains(&ending)) {
            let mut fonts = world.resource_mut::<Assets<Font>>();
            load(&mut files.fonts, &mut fonts, &project, &file, |bytes| {
                Some(Font::from_bytes(bytes))
            })
        } else {
            let read = |bytes: Vec<u8>| {
                let image = Image::from_buffer(
                    &bytes,
                    ImageType::Extension(ending.unwrap_or_default()),
                    CompressedImageFormats::NONE,
                    true,
                    ImageSampler::Default,
                    RenderAssetUsages::default(),
                );
                image.ok()
            };
            let mut images = world.resource_mut::<Assets<Image>>();
            load(&mut files.pictures, &mut images, &project, &file, read)
        };
    }
    world.insert_resource(files);
    is_new
}

fn extent(extent: Extent) -> Val {
    match extent {
        Extent::Fit | Extent::Fill => Val::Auto,
        Extent::Pixels(size) => Val::Px(size),
        Extent::Part(part) => Val::Percent(part * 100.0),
    }
}

/// How the box around it has it lie.
enum Around {
    Column,
    Row,
    Over,
}

fn node(panel: &Panel, around: &Around, is_scrolled: bool) -> Node {
    let spot = |part: f32| match part {
        0.0 => AlignSelf::Start,
        0.5 => AlignSelf::Center,
        _ => AlignSelf::End,
    };
    let stretches = |extent: Extent| extent == Extent::Fill;
    let mut node = Node {
        width: extent(panel.width),
        height: extent(panel.height),
        padding: UiRect::axes(Val::Px(panel.padding.x), Val::Px(panel.padding.y)),
        border: UiRect::all(Val::Px(panel.border)),
        border_radius: BorderRadius::all(Val::Px(panel.corners)),
        row_gap: Val::Px(panel.gap),
        column_gap: Val::Px(panel.gap),
        // In one that scrolls everything keeps its height.
        flex_shrink: if is_scrolled { 0.0 } else { 1.0 },
        ..default()
    };
    match around {
        Around::Over => {
            let part = panel.at.parts();
            node.grid_row = GridPlacement::start(1);
            node.grid_column = GridPlacement::start(1);
            node.align_self = match stretches(panel.height) {
                true => AlignSelf::Stretch,
                false => spot(part.y),
            };
            node.justify_self = match (stretches(panel.width), part.x) {
                (true, _) => JustifySelf::Stretch,
                (_, 0.0) => JustifySelf::Start,
                (_, 0.5) => JustifySelf::Center,
                _ => JustifySelf::End,
            };
            node.margin = UiRect {
                left: Val::Px(panel.offset.x),
                right: Val::Px(-panel.offset.x),
                top: Val::Px(panel.offset.y),
                bottom: Val::Px(-panel.offset.y),
            };
        }
        Around::Column | Around::Row => {
            let (along, across) = match around {
                Around::Row => (panel.width, panel.height),
                _ => (panel.height, panel.width),
            };
            if stretches(along) {
                (node.flex_grow, node.flex_basis) = (1.0, Val::Px(0.0));
            }
            if stretches(across) {
                node.align_self = AlignSelf::Stretch;
            }
        }
    }
    let (align, justify) = match panel.align {
        Align::Start => (AlignItems::Start, JustifyItems::Start),
        Align::Middle => (AlignItems::Center, JustifyItems::Center),
        Align::End => (AlignItems::End, JustifyItems::End),
        Align::Stretch => (AlignItems::Stretch, JustifyItems::Stretch),
    };
    node.justify_content = match panel.spread {
        Spread::Start => JustifyContent::Start,
        Spread::Middle => JustifyContent::Center,
        Spread::End => JustifyContent::End,
        Spread::Apart => JustifyContent::SpaceBetween,
    };
    match panel.arrange {
        Arrange::Column => {
            (node.flex_direction, node.align_items) = (FlexDirection::Column, align);
        }
        Arrange::Row => (node.flex_direction, node.align_items) = (FlexDirection::Row, align),
        Arrange::Grid(columns) => {
            node.display = Display::Grid;
            node.grid_template_columns = RepeatedGridTrack::flex(columns, 1.0);
            node.justify_items = justify;
            // The rows lie as high as what is in them.
            node.align_content = AlignContent::Start;
            node.justify_content = JustifyContent::Stretch;
        }
        Arrange::Over => {
            node.display = Display::Grid;
            node.grid_template_columns = vec![GridTrack::flex(1.0)];
            node.grid_template_rows = vec![GridTrack::flex(1.0)];
        }
    }
    if panel.scrolls {
        node.overflow = Overflow::scroll_y();
    }
    node
}

/// A colour up to a part of the box, and nothing after it.
fn fill(color: Color, part: f32, towards: Towards) -> BackgroundGradient {
    let part = Val::Percent(part.clamp(0.0, 1.0) * 100.0);
    let angle = match towards {
        Towards::Up => LinearGradient::TO_TOP,
        Towards::Right => LinearGradient::TO_RIGHT,
        Towards::Down => LinearGradient::TO_BOTTOM,
        Towards::Left => LinearGradient::TO_LEFT,
    };
    let none = color.with_alpha(0.0);
    let stops = vec![
        ColorStop::new(color, Val::Percent(0.0)),
        ColorStop::new(color, part),
        ColorStop::new(none, part),
        ColorStop::new(none, Val::Percent(100.0)),
    ];
    LinearGradient::new(angle, stops).into()
}

fn dress(world: &World, tree: &Tree, at: usize) -> (Dress, Option<Written>) {
    let Item { id, entity, above } = tree.0[at];
    let (hands, files) = (world.resource::<Hands>(), world.resource::<Files>());
    let get = |at: usize| {
        world
            .get::<Panel>(tree.0[at].entity)
            .expect("it is in the tree")
    };
    let panel = get(at);
    let outer = above.map(get);
    let around = match outer.map(|outer| outer.arrange) {
        None | Some(Arrange::Over) => Around::Over,
        Some(Arrange::Row) => Around::Row,
        Some(Arrange::Column | Arrange::Grid(_)) => Around::Column,
    };
    let (button, slider) = (world.get::<Button>(entity), world.get::<Slider>(entity));
    let mut line = tree.line(at);
    let is_off = |item: &Item| {
        world
            .get::<Button>(item.entity)
            .is_some_and(|button| !button.enabled)
    };
    let dim = if line.any(is_off) { DIMMED } else { 1.0 };
    let mut color = panel.color;
    if let Some(Button {
        on: Some(true),
        on_color,
        ..
    }) = button
    {
        color = *on_color;
    }
    // Light falls on what is about to be pressed.
    let is_focus = hands.focus == Some(id) && can(world, id);
    let light = match (is_focus, hands.down == Some(id)) {
        (_, true) => 0.25,
        (true, _) => 0.1,
        _ => 0.0,
    };
    if color.alpha() > 0.0 {
        let alpha = color.alpha();
        color = color.mix(&Color::WHITE, light).with_alpha(alpha);
    }
    let ring = (button.map(|button| button.focus_color))
        .or(slider.map(|slider| slider.focus_color))
        .filter(|_| is_focus);
    let bar = world.get::<Bar>(entity).map(|bar| {
        let value = worth(world, entity, &bar.value);
        let value = value.as_f64().unwrap_or_default() as f32;
        fill(bar.color, value / bar.full, bar.towards)
    });
    let slider = slider.map(|slider| {
        let part = (slider.value - slider.from) / (slider.to - slider.from);
        fill(slider.color, part, Towards::Right)
    });
    let picture = files.pictures.get(&panel.picture).map(|(_, image)| {
        let has_size = panel.width != Extent::Fit && panel.height != Extent::Fit;
        let mode = match (panel.frame > 0.0, has_size) {
            (true, _) => NodeImageMode::Sliced(TextureSlicer {
                border: BorderRect::all(panel.frame),
                ..default()
            }),
            (false, true) => NodeImageMode::Stretch,
            (false, false) => NodeImageMode::Auto,
        };
        (image.clone(), mode)
    });
    let written = world.get::<Label>(entity).map(|label| Written {
        text: words_of(world, entity, label),
        font: match files.fonts.get(&label.font) {
            Some((_, font)) => font.clone(),
            None => files.own[usize::from(label.bold)].clone(),
        },
        label: label.clone(),
        dim,
    });
    let dress = Dress {
        node: node(panel, &around, outer.is_some_and(|outer| outer.scrolls)),
        color,
        border: panel.border_color,
        ring: ring.unwrap_or(Color::NONE),
        filled: slider.or(bar),
        picture,
        scrolled: hands.scrolled.get(&id).copied().unwrap_or_default(),
        dim,
    };
    (dress, written)
}

fn faded(color: Color, dim: f32) -> Color {
    color.with_alpha(color.alpha() * dim)
}

impl Dress {
    fn put_on(&self, node: &mut EntityWorldMut) {
        node.insert((
            self.node.clone(),
            BackgroundColor(faded(self.color, self.dim)),
            BorderColor::all(faded(self.border, self.dim)),
            Outline::new(Val::Px(4.0), Val::Px(3.0), self.ring),
            ScrollPosition(vec2(0.0, self.scrolled)),
        ));
        match &self.filled {
            Some(filled) => node.insert(filled.clone()),
            None => node.remove::<BackgroundGradient>(),
        };
        match &self.picture {
            Some((image, mode)) => node.insert(ImageNode {
                image_mode: mode.clone(),
                color: faded(Color::WHITE, self.dim),
                ..ImageNode::new(image.clone())
            }),
            None => node.remove::<ImageNode>(),
        };
    }
}

impl Written {
    fn put_on(&self, node: &mut EntityWorldMut) {
        let label = &self.label;
        let layout = TextLayout {
            justify: match label.lines {
                Lines::Left => Justify::Left,
                Lines::Middle => Justify::Center,
                Lines::Right => Justify::Right,
            },
            linebreak: match label.wraps {
                true => LineBreak::WordBoundary,
                false => LineBreak::NoWrap,
            },
        };
        node.insert((
            Text::new(self.text.clone()),
            TextFont {
                font: FontSource::Handle(self.font.clone()),
                font_size: FontSize::Px(label.size),
                weight: match label.bold {
                    true => FontWeight::BOLD,
                    false => FontWeight::NORMAL,
                },
                ..default()
            },
            TextColor(faded(label.color, self.dim)),
            layout,
        ));
    }
}

impl Sheet {
    fn put_on(self, node: &mut EntityWorldMut) {
        let shift = self.shift.unwrap_or_default();
        node.insert((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(shift.x),
                top: Val::Px(shift.y),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::Grid,
                grid_template_columns: vec![GridTrack::flex(1.0)],
                grid_template_rows: vec![GridTrack::flex(1.0)],
                ..default()
            },
            GlobalZIndex(self.rank),
        ));
    }
}

impl Drawing {
    fn new(world: &mut World, camera: Entity, tree: &Tree, sheets: &[Sheet]) -> Self {
        let mut drawing = Self {
            camera,
            tree: shape(world, tree),
            sheets: Vec::new(),
            nodes: Vec::new(),
        };
        let mut sheets = sheets.iter();
        for (at, item) in tree.0.iter().enumerate() {
            let above = match item.above {
                Some(above) => drawing.nodes[above].node,
                None => {
                    let sheet = *sheets.next().expect("each on the screen has one");
                    let mut node = world.spawn(UiTargetCamera(camera));
                    sheet.put_on(&mut node);
                    let node = node.id();
                    drawing.sheets.push((node, sheet));
                    node
                }
            };
            let (dress, written) = dress(world, tree, at);
            let mut node = world.spawn(ChildOf(above));
            dress.put_on(&mut node);
            let node = node.id();
            let text = written.map(|written| {
                let mut text = world.spawn(ChildOf(node));
                written.put_on(&mut text);
                (text.id(), written)
            });
            drawing.nodes.push(Nodes {
                id: item.id,
                node,
                dress,
                text,
            });
        }
        drawing
    }

    /// Changes what is now otherwise.
    fn follow(&mut self, world: &mut World, tree: &Tree, sheets: &[Sheet]) {
        for ((node, old), sheet) in self.sheets.iter_mut().zip(sheets) {
            if old != sheet {
                *old = *sheet;
                sheet.put_on(&mut world.entity_mut(*node));
            }
        }
        for (at, nodes) in self.nodes.iter_mut().enumerate() {
            let (dress, written) = dress(world, tree, at);
            if nodes.dress != dress {
                dress.put_on(&mut world.entity_mut(nodes.node));
                nodes.dress = dress;
            }
            if let (Some((node, old)), Some(written)) = (&mut nodes.text, written)
                && *old != written
            {
                written.put_on(&mut world.entity_mut(*node));
                *old = written;
            }
        }
    }

    fn end(self, world: &mut World) {
        for (sheet, _) in self.sheets {
            world.despawn(sheet);
        }
    }
}

/// What makes one tree another: which boxes there are, in which, and which of them have words.
fn shape(world: &World, tree: &Tree) -> Vec<(Id, Option<usize>, bool)> {
    let row = |item: &Item| {
        (
            item.id,
            item.above,
            world.get::<Label>(item.entity).is_some(),
        )
    };
    tree.0.iter().map(row).collect()
}

/// Whose view shows the interface: the one of who plays or edits, and pictures of it.
fn cameras_for(world: &mut World) -> Vec<Entity> {
    let view = cameras::eye_in_use(world).or_else(|| cameras::scene_camera(world));
    let view = view.or_else(|| {
        let mut eyes = world.query_filtered::<Entity, With<Eye>>();
        eyes.single(world).ok()
    });
    let mut pictures = world.query_filtered::<Entity, (With<Shutter>, With<Interfaced>)>();
    view.into_iter().chain(pictures.iter(world)).collect()
}

/// Where those lie that are on the screen, for a camera. One that is over a place in the world which the camera does not see
/// lies outside of the picture.
fn sheets(world: &World, camera: Entity, tree: &Tree, size: Vec2) -> Vec<Sheet> {
    let scale = size.min_element() / ACROSS;
    let pose = cameras::place(world, camera).compute_transform();
    let projection = world.get::<Projection>(camera).cloned().unwrap_or_default();
    let sight = Sight::of(pose, projection, size);
    let roots = tree.0.iter().filter(|item| item.above.is_none());
    let sheet = |(rank, item): (usize, &Item)| {
        let panel = world.get::<Panel>(item.entity).expect("it is in the tree");
        let pin = world.get::<Pin>(item.entity);
        let shift = pin.map(|pin| {
            let carrier = world.get::<ChildOf>(item.entity).map(ChildOf::parent);
            let place = carrier.map_or(GlobalTransform::IDENTITY, |it| cameras::place(world, it));
            let place = place.transform_point(pin.place);
            let point = (place.distance(pose.translation) <= pin.reach).then(|| sight.point(place));
            let point = point.flatten().unwrap_or(size * -10.0);
            (point - panel.at.parts() * size) / scale
        });
        Sheet {
            rank: rank as i32,
            shift,
        }
    };
    roots.enumerate().map(sheet).collect()
}

/// Once a frame, before Bevy lays its nodes out.
fn draw(world: &mut World) {
    let tree = Tree::of(world);
    let mut drawn = std::mem::take(&mut *world.resource_mut::<Drawn>());
    if tree.0.is_empty() && drawn.drawings.is_empty() {
        return;
    }
    let is_new = load_all(world, &tree);
    drawn.still = if is_new { 0 } else { drawn.still + 1 };
    let cameras = cameras_for(world);
    let size = cameras::view_size(world);
    let shown = cameras.first().and_then(|view| world.get::<Camera>(*view));
    let factor = shown.and_then(Camera::target_scaling_factor).unwrap_or(1.0);
    let scale = UiScale(size.min_element() / ACROSS / factor);
    if world.resource::<UiScale>().0 != scale.0 {
        world.insert_resource(scale);
    }
    let shape = shape(world, &tree);
    let mut old = std::mem::take(&mut drawn.drawings);
    for camera in cameras {
        let sheets = sheets(world, camera, &tree, size);
        let known = old.iter().position(|drawing| drawing.camera == camera);
        let known = known.map(|at| old.swap_remove(at));
        drawn.drawings.push(match known {
            Some(mut drawing) if drawing.tree == shape => {
                drawing.follow(world, &tree, &sheets);
                drawing
            }
            known => {
                if let Some(old) = known {
                    old.end(world);
                }
                Drawing::new(world, camera, &tree, &sheets)
            }
        });
    }
    for drawing in old {
        drawing.end(world);
    }
    if tree.0.is_empty() {
        drawn.drawings.clear();
    }
    world.insert_resource(drawn);
}
