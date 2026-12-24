//! The timeline panel: the tracks of a `Timeline` with their keys, over time. Its moments are looked at in the view as the
//! person goes through them; what is moved there then gets keys, which the engine makes.

use std::time::{Duration, Instant};

use locus_protocol::{Command, Components, Id, Mode, Reply};
use parallax::{
    gpui::{
        Bounds, DefiniteLength, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent,
        MouseUpEvent, canvas, relative,
    },
    icons::icon,
    prelude::*,
    widgets::{ControlSize, DropdownMenu, MenuItem, ScrollView, Tooltip},
};
use serde_json::{Value, json};

use crate::{
    known::{component_icon, entity_icon, label},
    look::{ROW, SMALL_ICON, Tone, glyph},
    model::Model,
    panel::{bar, dock_panel, empty},
};

const TIMELINE: &str = "Timeline";
/// The names of the tracks.
const NAMES: Pixels = px(230.);
/// A key, and how far around it a press still means it.
const KEY: Pixels = px(9.);
const GRASP: Pixels = px(16.);
/// Keys go by steps of so many seconds, freely while Ctrl is held.
const STEP: f32 = 0.05;
/// How long after one moment comes the next.
const FRAME: Duration = Duration::from_millis(16);
/// How keys go on to the next one, as the engine calls it.
const EASES: [(&str, &str); 3] = [
    ("Smooth", "spline"),
    ("Linear", "trending-up"),
    ("Hold", "minus"),
];
/// At most so many lines with a number on the ruler.
const LINES: f32 = 12.;

pub struct Film {
    model: Entity<Model>,
    focus: FocusHandle,
    /// The entity whose Timeline is here.
    of: Option<Id>,
    /// The moment that the view shows, in seconds. None: the scene as it is.
    shown: Option<f32>,
    runs: bool,
    /// A track and a key in it.
    chosen: Option<(usize, usize)>,
    hand: Hand,
    /// How much of time the panel shows, kept while something is dragged.
    span: f32,
    lanes: Bounds<Pixels>,
    showing: Option<Task<()>>,
}

/// What the pointer has taken.
enum Hand {
    Free,
    Time,
    Key {
        gesture: u64,
        track: usize,
        key: usize,
        /// All of the track, as they were.
        keys: Vec<Value>,
    },
}

dock_panel!(Film, "timeline", "Timeline");

fn seconds(of: &Value) -> f32 {
    of["seconds"].as_f64().unwrap_or_default() as f32
}

fn list<'a>(of: &'a Value, name: &str) -> &'a [Value] {
    of[name].as_array().map_or(&[], Vec::as_slice)
}

/// When the last key or mark is.
fn end(timeline: &Value) -> f32 {
    let keys = (list(timeline, "tracks").iter()).flat_map(|track| list(track, "keys"));
    (keys.chain(list(timeline, "marks")).map(seconds)).fold(0., f32::max)
}

/// How much time to show, with room for more.
fn span(end: f32) -> f32 {
    (end * 1.2).max(2.)
}

/// The least of 1, 2 and 5 times a power of ten that makes no more lines than fit.
fn step(span: f32) -> f32 {
    let least = span / LINES;
    let ten = 10_f32.powf(least.log10().floor());
    let steps = [1., 2., 5., 10.].map(|times| times * ten);
    (steps.into_iter().find(|step| *step >= least * 0.999)).unwrap_or(ten * 10.)
}

/// The keys with one at another time, in their order, and where that one is then.
fn moved(keys: &[Value], key: usize, to: f32) -> (Vec<Value>, usize) {
    let mut all: Vec<(usize, Value)> = keys.iter().cloned().enumerate().collect();
    all[key].1["seconds"] = json!(to);
    all.sort_by(|(_, a), (_, b)| seconds(a).total_cmp(&seconds(b)));
    let at = all.iter().position(|(index, _)| *index == key);
    (
        all.into_iter().map(|(_, key)| key).collect(),
        at.unwrap_or(key),
    )
}

impl Film {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |film, _, cx| film.sync(cx)).detach();
        Self {
            model,
            focus: cx.focus_handle(),
            of: None,
            shown: None,
            runs: false,
            chosen: None,
            hand: Hand::Free,
            span: span(0.),
            lanes: Bounds::default(),
            showing: None,
        }
    }

    /// The timelines of the scene.
    fn all(&self, cx: &App) -> Vec<Id> {
        let entities = self.model.read(cx).known.entities.iter();
        (entities.filter(|entity| entity.components.contains_key(TIMELINE)))
            .map(|entity| entity.id)
            .collect()
    }

    fn timeline<'a>(&self, cx: &'a App) -> Option<&'a Value> {
        let mut entities = self.model.read(cx).known.entities.iter();
        let entity = entities.find(|entity| Some(entity.id) == self.of)?;
        entity.components.get(TIMELINE)
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let all = self.all(cx);
        let known = &self.model.read(cx).known;
        let selected = known.selected().first().copied();
        let of = [selected, self.of].into_iter().flatten();
        let of = of.chain(all.first().copied()).find(|id| all.contains(id));
        // A game ends it by itself.
        let is_edited = known.mode() == Some(Mode::Edit);
        if of != self.of || !is_edited {
            if is_edited {
                self.leave(cx);
            }
            (self.shown, self.runs) = (None, false);
            (self.of, self.chosen, self.hand) = (of, None, Hand::Free);
        }
        if matches!(self.hand, Hand::Free) {
            self.span = span(self.timeline(cx).map_or(0., end));
        }
        let there = self.chosen.and_then(|chosen| self.key(chosen, cx));
        if there.is_none() {
            self.chosen = None;
        }
        cx.notify();
    }

    fn key<'a>(&self, (track, key): (usize, usize), cx: &'a App) -> Option<&'a Value> {
        list(list(self.timeline(cx)?, "tracks").get(track)?, "keys").get(key)
    }

    /// Has the view show the scene again.
    fn leave(&mut self, cx: &mut Context<Self>) {
        (self.runs, self.showing) = (false, None);
        if let Some(id) = self.of.filter(|_| self.shown.take().is_some()) {
            let seek = Command::Seek { id, seconds: None };
            // The entity may be gone, and the moment with it.
            drop(self.model.read(cx).quietly(seek, None));
        }
        cx.notify();
    }

    /// Goes to a moment.
    fn show(&mut self, at: f32, cx: &mut Context<Self>) {
        self.shown = Some(at.max(0.));
        if self.showing.is_none() {
            self.showing = Some(Self::go_on(cx));
        }
        cx.notify();
    }

    /// Asks for one moment after the other, each when the one before is there, so that a slow engine is not flooded.
    fn go_on(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |film, cx| {
            let (mut last, mut asked) = (Instant::now(), None);
            loop {
                let passed = last.elapsed().as_secs_f32();
                last = Instant::now();
                let next = film.update(cx, |film, cx| {
                    if film.runs {
                        let whole = film.timeline(cx).map_or(0., end).max(f32::EPSILON);
                        film.shown = film.shown.map(|at| (at + passed) % whole);
                        cx.notify();
                    }
                    let seek = Command::Seek {
                        id: film.of?,
                        seconds: film.shown,
                    };
                    let is_new = asked != film.shown;
                    asked = film.shown;
                    is_new.then(|| film.model.read(cx).quietly(seek, None))
                });
                match next {
                    Ok(Some(seen)) => drop(seen.await),
                    Ok(None) => {}
                    Err(_) => return,
                }
                cx.background_executor().timer(FRAME).await;
            }
        })
    }

    fn time_at(&self, x: Pixels, free: bool) -> f32 {
        let part = (x - self.lanes.left()) / self.lanes.size.width.max(px(1.));
        let time = (part * self.span).max(0.);
        match free {
            true => time,
            false => (time / STEP).round() * STEP,
        }
    }

    fn set(&self, path: String, value: Value) -> Option<Command> {
        Some(Command::Set {
            id: self.of?,
            component: TIMELINE.into(),
            path,
            value,
        })
    }

    fn change(&self, path: String, value: Value, cx: &mut Context<Self>) {
        if let Some(command) = self.set(path, value) {
            self.model.update(cx, |model, cx| model.tell(command, cx));
        }
    }

    fn press_key(&mut self, track: usize, key: usize, cx: &mut Context<Self>) {
        let keys = self.timeline(cx).and_then(|timeline| {
            let track = list(timeline, "tracks").get(track)?;
            Some(list(track, "keys").to_vec())
        });
        let Some(keys) = keys.filter(|keys| key < keys.len()) else {
            return;
        };
        self.runs = false;
        self.chosen = Some((track, key));
        self.show(seconds(&keys[key]), cx);
        self.hand = Hand::Key {
            gesture: self.model.update(cx, |model, _| model.new_gesture()),
            track,
            key,
            keys,
        };
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let to = self.time_at(event.position.x, event.modifiers.control);
        if self.shown == Some(to) {
            return;
        }
        match &self.hand {
            Hand::Free => {}
            Hand::Time => self.show(to, cx),
            Hand::Key {
                gesture,
                track,
                key,
                keys,
            } => {
                let (gesture, track) = (*gesture, *track);
                let (keys, at) = moved(keys, *key, to);
                self.chosen = Some((track, at));
                if let Some(set) = self.set(format!("tracks[{track}].keys"), keys.into()) {
                    self.model
                        .update(cx, |model, cx| model.stream(gesture, set, cx));
                }
                self.show(to, cx);
            }
        }
    }

    /// Makes keys for where the selected entity is.
    fn make_key(&self, cx: &mut Context<Self>) {
        let selected = self.model.read(cx).known.selected().first().copied();
        let Some((id, entity)) = self.of.zip(selected) else {
            return;
        };
        let key = Command::Key {
            id,
            entity,
            seconds: self.shown.unwrap_or(0.),
            component: None,
            path: None,
            value: None,
        };
        self.model.update(cx, |model, cx| model.tell(key, cx));
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        let (Some((track, key)), Some(timeline)) = (self.chosen.take(), self.timeline(cx)) else {
            return;
        };
        let mut tracks = list(timeline, "tracks").to_vec();
        let mut keys = list(&tracks[track], "keys").to_vec();
        keys.remove(key);
        match keys.is_empty() {
            true => drop(tracks.remove(track)),
            false => tracks[track]["keys"] = keys.into(),
        }
        self.change("tracks".into(), tracks.into(), cx);
    }

    fn make(&self, cx: &mut Context<Self>) {
        let spawn = Command::Spawn {
            components: Components::from([
                ("Name".into(), json!(TIMELINE)),
                (TIMELINE.into(), json!({})),
            ]),
            parent: None,
        };
        let made = self.model.update(cx, |model, cx| model.ask(spawn, cx));
        cx.spawn(async move |film, cx| {
            if let Some(Reply::Spawned(id)) = made.await {
                film.update(cx, |film, cx| {
                    film.leave(cx);
                    film.of = Some(id);
                })?;
            }
            anyhow::Ok(())
        })
        .detach();
    }

    fn head(&self, cx: &mut Context<Self>) -> Div {
        let quiet = Tone::Quiet.of(cx);
        let editing = self.model.read(cx).known.mode() == Some(Mode::Edit);
        let button = |name: &'static str, image, tone: Tone, able: bool, cx: &App| {
            Button::new(name)
                .icon(icon(image).size(SMALL_ICON).color(tone.of(cx)))
                .accessibility_label(name)
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .disabled(!able)
        };
        let known = &self.model.read(cx).known;
        let name = |id: Id| {
            let entity = known.entities.iter().find(|entity| entity.id == id);
            entity.map_or_else(String::new, label)
        };
        let film = cx.entity();
        let others = self.all(cx).into_iter().map(|id| {
            let film = film.clone();
            MenuItem::radio(name(id), Some(id) == self.of).on_select(move |_, cx| {
                film.update(cx, |film, cx| {
                    film.leave(cx);
                    (film.of, film.chosen) = (Some(id), None);
                    // Else the one that is selected comes back.
                    let ids = vec![id];
                    (film.model).update(cx, |model, cx| model.tell(Command::Select { ids }, cx));
                });
            })
        });
        let new = {
            let film = film.clone();
            MenuItem::new("New Timeline")
                .on_select(move |_, cx| film.update(cx, |film, cx| film.make(cx)))
        };
        let items: Vec<MenuItem> = others.chain([MenuItem::separator(), new]).collect();
        let which = DropdownMenu::new("which-timeline")
            .trigger(
                Button::new("which")
                    .label(self.of.map_or("Timelines".into(), name))
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Small)
                    .disabled(!editing),
            )
            .items(items);
        let there = editing && self.of.is_some();
        let play = match self.runs {
            true => button("Hold", "pause", Tone::Accent, there, cx),
            false => button("Look at All of It", "play", Tone::Quiet, there, cx),
        };
        let play = play.on_click(cx.listener(|film, _, _, cx| {
            film.runs = !film.runs;
            film.show(film.shown.unwrap_or(0.), cx);
        }));
        let whole = self.timeline(cx).map_or(0., end);
        let time = match self.shown {
            Some(at) => format!("{at:.2} of {whole:.2} s"),
            None => format!("{whole:.2} s"),
        };
        let selected = !known.selected().is_empty();
        let key = Tooltip::new(
            "make-key-tip",
            "A key for where the selected entity is, at this moment",
        )
        .trigger(
            button(
                "Make a Key",
                "diamond-plus",
                Tone::Text,
                there && selected,
                cx,
            )
            .label("Key")
            .on_click(cx.listener(|film, _, _, cx| film.make_key(cx))),
        );
        bar()
            .child(which)
            .child(play)
            .when(self.shown.is_some(), |this| {
                this.child(
                    button("Show the Scene Again", "x", Tone::Quiet, true, cx)
                        .on_click(cx.listener(|film, _, _, cx| film.leave(cx))),
                )
            })
            .child(div().px_1().text_xs().text_color(quiet).child(time))
            .child(div().flex_1())
            .children(
                self.chosen
                    .filter(|_| editing)
                    .map(|chosen| self.of_key(chosen, cx)),
            )
            .child(key)
    }

    /// What can be done with the chosen key.
    fn of_key(&self, (track, key): (usize, usize), cx: &mut Context<Self>) -> Div {
        let ease = self.key((track, key), cx).map(|key| key["ease"].clone());
        let ease = ease.unwrap_or_default();
        let film = cx.entity();
        let items = EASES.map(|(name, _)| {
            let film = film.clone();
            MenuItem::radio(name, ease == name).on_select(move |_, cx| {
                film.update(cx, |film, cx| {
                    film.change(format!("tracks[{track}].keys[{key}].ease"), json!(name), cx);
                });
            })
        });
        let (name, image) = (EASES.into_iter().find(|(name, _)| ease == *name)).unwrap_or(EASES[0]);
        let eases = DropdownMenu::new("ease")
            .trigger(
                Button::new("ease-button")
                    .icon(glyph(image, Tone::Quiet, cx))
                    .label(name)
                    .accessibility_label("How it goes on to the next key")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Small),
            )
            .items(items);
        let remove = Button::new("remove-key")
            .icon(glyph("diamond-minus", Tone::Quiet, cx))
            .accessibility_label("Remove the key")
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Small)
            .on_click(cx.listener(|film, _, _, cx| film.remove_key(cx)));
        div().flex().items_center().child(eases).child(remove)
    }

    /// The name of a track, beside its keys.
    fn name(&self, track: &Value, cx: &App) -> Div {
        let entities = &self.model.read(cx).known.entities;
        let entity = entities
            .iter()
            .find(|entity| json!(entity.id) == track["entity"]);
        let component = track["component"].as_str().unwrap_or_default();
        let path = track["path"].as_str().unwrap_or_default();
        let (image, tone) = match (entity, component) {
            (Some(entity), "Transform") => entity_icon(entity),
            _ => component_icon(component),
        };
        let field = match (component, path) {
            ("Transform", path) => path.to_string(),
            (component, "") => component.to_string(),
            (component, path) => format!("{component} {path}"),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5()
            .w(NAMES)
            .px_2()
            .child(glyph(image, tone, cx))
            .child(
                div()
                    .flex_none()
                    .max_w(NAMES / 2.)
                    .truncate()
                    .child(entity.map_or("Nobody".into(), label)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(Tone::Quiet.of(cx))
                    .child(field.replace('_', " ")),
            )
    }

    fn part(&self, at: f32) -> DefiniteLength {
        relative(at / self.span)
    }

    fn row(&self, index: usize, track: &Value, able: bool, cx: &mut Context<Self>) -> Div {
        let keys = match &self.hand {
            // Ahead of the engine.
            Hand::Key {
                track, key, keys, ..
            } if *track == index => moved(keys, *key, self.shown.unwrap_or(0.)).0,
            _ => list(track, "keys").to_vec(),
        };
        let ends = [keys.first(), keys.last()].map(|key| key.map_or(0., seconds));
        let keys = keys.iter().enumerate().map(|(key, of)| {
            let is_chosen = self.chosen == Some((index, key));
            let tone = if is_chosen { Tone::Accent } else { Tone::Text };
            div()
                .id(("key", index * 100_000 + key))
                .absolute()
                .left(self.part(seconds(of)))
                .top((ROW - GRASP) / 2.)
                .ml(-GRASP / 2.)
                .size(GRASP)
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(KEY).rounded_full().bg(tone.of(cx)))
                .when(able, |this| {
                    this.cursor_ew_resize().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |film, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            film.press_key(index, key, cx);
                        }),
                    )
                })
        });
        let keys: Vec<_> = keys.collect();
        let line = div()
            .absolute()
            .left(self.part(ends[0]))
            .w(self.part(ends[1] - ends[0]))
            .top(ROW / 2. - px(1.))
            .h(px(2.))
            .rounded_full()
            .bg(Tone::Line.of(cx));
        let lane = div()
            .relative()
            .flex_1()
            .h_full()
            .child(line)
            .children(keys);
        div()
            .flex()
            .items_center()
            .h(ROW)
            .child(self.name(track, cx))
            .child(lane)
    }

    /// What the timeline emits, and when.
    fn marks(&self, timeline: &Value, cx: &App) -> Option<Div> {
        let marks = list(timeline, "marks");
        let flags = marks.iter().map(|mark| {
            let name = mark["name"].as_str().unwrap_or_default();
            div()
                .absolute()
                .left(self.part(seconds(mark)))
                .h_full()
                .whitespace_nowrap()
                .flex()
                .items_center()
                .gap_0p5()
                .child(icon("flag").size(SMALL_ICON).color(Tone::Script.of(cx)))
                .child(
                    div()
                        .text_color(Tone::Script.of(cx))
                        .child(name.to_string()),
                )
        });
        let lane = div().relative().flex_1().h_full().text_xs();
        let row = div().flex().flex_none().h(ROW);
        let row = row.child(div().flex_none().w(NAMES));
        (!marks.is_empty()).then(|| row.child(lane.children(flags)))
    }

    /// The times.
    fn ruler(&self, able: bool, cx: &mut Context<Self>) -> Div {
        let step = step(self.span);
        let quiet = Tone::Quiet.of(cx);
        let count = (self.span / step).floor() as usize;
        let lines = (0..=count).map(|index| {
            let at = index as f32 * step;
            div()
                .absolute()
                .left(self.part(at))
                .top_0()
                .bottom_0()
                .border_l_1()
                .border_color(Tone::Line.of(cx))
                .pl_1()
                .whitespace_nowrap()
                .child(format!("{}", (at * 100.).round() / 100.))
        });
        let measured = cx.entity();
        let measure = canvas(
            move |bounds, _, cx| measured.update(cx, |film, _| film.lanes = bounds),
            |_, (), _, _| {},
        );
        let lane = div()
            .id("ruler")
            .relative()
            .flex_1()
            .h_full()
            .text_xs()
            .text_color(quiet)
            .child(measure.absolute().size_full())
            .children(lines)
            .when(able, |this| {
                this.cursor_ew_resize().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|film, event: &MouseDownEvent, _, cx| {
                        (film.runs, film.hand) = (false, Hand::Time);
                        let at = film.time_at(event.position.x, event.modifiers.control);
                        film.show(at, cx);
                    }),
                )
            });
        div()
            .flex()
            .flex_none()
            .h(ROW)
            .child(div().flex_none().w(NAMES))
            .child(lane)
    }

    /// A drag goes on wherever the pointer is.
    fn follow(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (moving, releasing) = (cx.entity(), cx.entity());
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        moving.update(cx, |film, cx| film.drag(event, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        releasing.update(cx, |film, cx| {
                            film.hand = Hand::Free;
                            film.sync(cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

impl Render for Film {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let able = self.model.read(cx).known.mode() == Some(Mode::Edit);
        let timeline = self.timeline(cx).cloned();
        let body = match timeline {
            None => empty(
                "chart-gantt",
                "A timeline moves doors, lifts, lights and cameras by keys. Make one by the menu above",
                cx,
            ),
            Some(timeline) => {
                let tracks = list(&timeline, "tracks");
                let rows: Vec<Div> = (tracks.iter().enumerate())
                    .map(|(index, track)| self.row(index, track, able, cx))
                    .collect();
                let ruler = self.ruler(able, cx);
                let marks = self.marks(&timeline, cx);
                let now = self.shown.map(|at| {
                    let line = div()
                        .absolute()
                        .left(self.part(at))
                        .top_0()
                        .bottom_0()
                        .w(px(1.))
                        .bg(Tone::Accent.of(cx));
                    // Over the lanes, and not a thing to press.
                    div()
                        .absolute()
                        .left(NAMES)
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .child(line)
                });
                let is_empty = rows.is_empty();
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .pr_3()
                    .child(ruler)
                    .children(marks)
                    .child(
                        ScrollView::new("tracks")
                            .flex_1()
                            .min_h_0()
                            .child(div().flex().flex_col().children(rows)),
                    )
                    .children(now.map(|now| now.right_3()))
                    .when(is_empty, |this| {
                        this.child(empty(
                            "diamond-plus",
                            "Go to a time above, select something in the scene, and press Key",
                            cx,
                        ))
                    })
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_sm()
            .track_focus(&self.focus)
            .child(self.head(cx))
            .child(div().flex_1().min_h_0().child(body))
            .when(!matches!(self.hand, Hand::Free), |this| {
                this.child(self.follow(cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ruler_has_round_times() {
        for (span, expected) in [(2., 0.2), (6., 0.5), (12., 1.), (90., 10.), (0.6, 0.05)] {
            let found = step(span);
            assert!((found - expected).abs() < 1e-4, "{span}: {found}");
        }
    }

    #[test]
    fn a_key_goes_past_others_and_is_still_the_one() {
        let keys = [0., 1., 2.].map(|at| json!({"seconds": at, "value": at}));
        for (to, order, at) in [
            (0.5, [0., 1., 2.], 1),
            (3., [0., 2., 1.], 2),
            (0., [0., 1., 2.], 1),
        ] {
            let (found, index) = moved(&keys, 1, to);
            let values: Vec<_> = found.iter().map(|key| key["value"].as_f64()).collect();
            assert_eq!((values, index), (order.map(Some).into(), at), "to {to}");
        }
    }
}
