//! The inspector panel: the first selected entity's components, each field drawn by its kind (schema.rs). A drag shows in
//! the engine while it goes on, and is one undo step.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::Duration,
};

use locus_protocol::{Command, Components, Entity as Thing, Id, Mode};
use parallax::{
    gpui::{
        CursorStyle, DispatchPhase, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, canvas,
    },
    icons::icon,
    prelude::*,
    widgets::{
        ButtonPart, Checkbox, ControlSize, DropdownMenu, MenuItem, Popover, ScrollView, Tooltip,
        actions::Cancel,
        color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState, from_rgba8, to_rgba8},
        text_field::{TextField, TextFieldEvent},
    },
};
use parallax_command_palette::{Command as Palette, CommandItem, CommandState};
use serde_json::{Value, json};

use crate::{
    ball::Ball,
    files::{self, File},
    known::{MATERIAL, Material, Wrong, component_icon, entity_icon, label},
    look::{BAR, BOX, FIELD, ICON, INNER, LABEL, ROW, SCROLLBAR, SMALL_ICON, Tone, WORDS, glyph},
    model::{Model, ShowText},
    names::{self, Names},
    panel::{dock_panel, empty, small_field},
    playback::Playback,
    project::ASSETS,
    schema::{self, Kind, Limits, Place},
    source,
};

/// These stand first; the others follow by name.
const FIRST: [&str; 4] = ["Name", "Transform", "Behaviour", "Thoughts"];
/// How long after one look at a running game comes the next.
const FOLLOW: Duration = Duration::from_millis(200);
/// How far the pointer goes before a press on a number is a drag.
const DRAG_STARTS: Pixels = px(3.);

/// What the person is in the middle of. One thing at a time.
enum Gesture {
    None,
    /// The button went down on a number. `now` is where the drag has taken it, once it is one; `before` is what stood
    /// at `place`.
    Number {
        gesture: u64,
        before: Value,
        place: Place,
        whole: Rest,
        limits: Limits,
        pressed_at: Pixels,
        from: f64,
        now: Option<f64>,
    },
    Typing {
        place: Place,
        /// The box it stands in for.
        name: String,
        field: Entity<TextField>,
        _done: Subscription,
    },
    /// The colour picker is open. `drag`: the gesture of a change not done yet, and the colour before it.
    Color {
        drag: Option<(u64, Value)>,
        place: Place,
        picker: Entity<ColorPickerState>,
        _done: Subscription,
    },
    /// The list of component types is open.
    Adding,
}

/// What the panel shows: an icon, a name, and a button beside it.
type Heading = (&'static str, Tone, String, AnyElement);

/// What a number belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Rest {
    Alone,
    /// This axis of a rotation in degrees, whose quaternion is at the gesture's place.
    Axis(usize),
}

pub struct Inspector {
    model: Entity<Model>,
    gesture: Gesture,
    /// Component types whose fields are hidden.
    folded: HashSet<String>,
    /// Each type's fields, made from its schema once an engine run.
    kinds: HashMap<String, Kind>,
    kinds_of: u32,
    palette: Entity<CommandState>,
    /// Below the `Model` of the shown entity.
    playback: Entity<Playback>,
    /// Above the fields of a material.
    ball: Entity<Ball>,
    /// The entity and the material `gesture` is about.
    shown: (Option<Id>, Option<String>),
    /// Whether the next look at a running game is on its way.
    following: bool,
    focus: FocusHandle,
}

dock_panel!(Inspector, "inspector", "Inspector");

impl Inspector {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |inspector, model, cx| {
            let model = model.read(cx);
            let material = model.known.material.as_ref();
            let shown = (
                model.known.shown.as_ref().map(|shown| shown.id),
                material.map(|material| material.file.clone()),
            );
            if inspector.shown != shown {
                // A gesture must not go on in another entity.
                (inspector.shown, inspector.gesture) = (shown, Gesture::None);
            }
            let (types, materials) = (&model.known.types, &model.known.materials);
            let count = types.len() + materials.iter().len();
            if inspector.kinds_of != model.run || inspector.kinds.len() < count {
                inspector.kinds_of = model.run;
                let own = types
                    .iter()
                    .map(|found| (found.name.as_str(), &found.schema));
                let more = materials.iter().map(|all| (MATERIAL, &all.schema));
                inspector.kinds = (own.chain(more))
                    .map(|(name, form)| (name.to_string(), schema::kind(form)))
                    .collect();
            }
            cx.notify();
        })
        .detach();
        let playback = cx.new(|cx| Playback::new(model.clone(), cx));
        let ball = cx.new(|cx| Ball::new(model.clone(), cx));
        Self {
            ball,
            model,
            playback,
            gesture: Gesture::None,
            folded: HashSet::new(),
            kinds: HashMap::new(),
            kinds_of: 0,
            palette: cx.new(|cx| CommandState::new(window, cx)),
            shown: (None, None),
            following: false,
            focus: cx.focus_handle(),
        }
    }

    /// An edit that is a gesture of its own.
    fn edit(&self, place: &Place, new: Value, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            let gesture = model.new_gesture();
            model.edit(place, new, gesture, cx);
        });
    }

    fn edit_in(&self, gesture: u64, place: &Place, new: Value, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.edit(place, new, gesture, cx));
    }

    fn dragged(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Gesture::Number {
            gesture,
            before,
            place,
            whole,
            limits,
            pressed_at,
            from,
            now,
        } = &mut self.gesture
        else {
            return;
        };
        let pixels = x - *pressed_at;
        if now.is_none() && pixels.abs() <= DRAG_STARTS {
            return;
        }
        let moved = Some(schema::scrub(*from, f32::from(pixels).into(), *limits));
        if moved == std::mem::replace(now, moved) {
            return;
        }
        let new = moved.and_then(|moved| number_value(before, *whole, *limits, moved));
        let (gesture, place) = (*gesture, place.clone());
        if let Some(new) = new {
            self.edit_in(gesture, &place, new, cx);
        }
        cx.notify();
    }

    /// Escape: what a drag has changed so far goes back, within its gesture.
    fn take_back(&mut self, cx: &mut Context<Self>) {
        let undone = match &mut self.gesture {
            Gesture::Number {
                gesture,
                before,
                place,
                now: Some(_),
                ..
            } => Some((*gesture, before.clone(), place.clone())),
            Gesture::Color { drag, place, .. } => {
                (drag.take()).map(|(gesture, before)| (gesture, before, place.clone()))
            }
            _ => None,
        };
        if let Some((gesture, before, place)) = undone {
            self.gesture = Gesture::None;
            self.edit_in(gesture, &place, before, cx);
        }
    }

    /// The button is up: a drag is over, a click opens the number for typing.
    fn dropped(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Gesture::Number {
            before,
            place,
            whole,
            limits,
            from,
            now: None,
            ..
        } = std::mem::replace(&mut self.gesture, Gesture::None)
        {
            self.type_in(
                place.clone(),
                number_name(&place, whole),
                schema::readable(from),
                window,
                cx,
                move |text| {
                    let number = schema::limited(text.trim().parse().ok()?, limits);
                    number_value(&before, whole, limits, number)
                },
            );
        }
        cx.notify();
    }

    /// Opens a text field in the place of a box. Enter and leaving it take what `read` makes of the text.
    fn type_in(
        &mut self,
        place: Place,
        name: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        read: impl Fn(&str) -> Option<Value> + 'static,
    ) {
        let field = small_field("Value", &text, window, cx);
        let done = cx.subscribe(&field, move |inspector, field, event, cx| {
            if matches!(event, TextFieldEvent::Submit | TextFieldEvent::Blur)
                && let Gesture::Typing { place, .. } = &inspector.gesture
            {
                let place = place.clone();
                inspector.gesture = Gesture::None;
                let typed = field.read(cx).text().to_string();
                if typed != text
                    && let Some(value) = read(&typed)
                {
                    inspector.edit(&place, value, cx);
                }
                cx.notify();
            }
        });
        self.gesture = Gesture::Typing {
            place,
            name,
            field,
            _done: done,
        };
        cx.notify();
    }

    fn pick_color(&mut self, place: Place, color: Hsla, cx: &mut Context<Self>) {
        let picker = cx.new(|cx| ColorPickerState::new("color", cx).default_value(color));
        let done = cx.subscribe(&picker, |inspector, _, event, cx| {
            inspector.picked(event, cx);
        });
        self.gesture = Gesture::Color {
            drag: None,
            place,
            picker,
            _done: done,
        };
        cx.notify();
    }

    /// The picker changed its colour, or is done with a change.
    fn picked(&mut self, event: &ColorPickerEvent, cx: &mut Context<Self>) {
        let Gesture::Color { drag, place, .. } = &mut self.gesture else {
            return;
        };
        match event {
            ColorPickerEvent::Change(color) => {
                let place = place.clone();
                let (gesture, before) = match drag {
                    Some(drag) => drag.clone(),
                    None => {
                        let known = &self.model.read(cx).known;
                        let now =
                            (known.value(&place.component)).and_then(|value| place.read(value));
                        let Some(now) = now.cloned() else {
                            return;
                        };
                        let gesture = self.model.update(cx, |model, _| model.new_gesture());
                        drag.insert((gesture, now)).clone()
                    }
                };
                let channels = to_rgba8(*color).map(|channel| f64::from(channel) / 255.);
                if let Some(new) = schema::write_color(channels, &before) {
                    self.edit_in(gesture, &place, new, cx);
                }
            }
            // The last change was sent already.
            ColorPickerEvent::Release(_) => *drag = None,
            _ => {}
        }
        cx.notify();
    }

    /// The field being typed in, if it is this one.
    fn typing(&self, name: &str, cx: &Context<Self>) -> Option<AnyElement> {
        match &self.gesture {
            Gesture::Typing {
                field, name: at, ..
            } if at == name => Some(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_action(cx.listener(|inspector, _: &Cancel, window, cx| {
                        inspector.gesture = Gesture::None;
                        inspector.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .child(field.clone())
                    .into_any_element(),
            ),
            _ => None,
        }
    }

    /// A number in a box: drag it, or click to type.
    fn number(
        &self,
        place: &Place,
        rest: Rest,
        axis: Option<&str>,
        before: &Value,
        limits: Limits,
        cx: &Context<Self>,
    ) -> AnyElement {
        let name = number_name(place, rest);
        if let Some(field) = self.typing(&name, cx) {
            return field;
        }
        let value = match rest {
            Rest::Alone => before.as_f64(),
            Rest::Axis(axis) => {
                schema::read_rotation(before).map(|rotation| schema::degrees(rotation)[axis])
            }
        }
        .unwrap_or_default();
        let dragged = match &self.gesture {
            Gesture::Number {
                place: at,
                whole,
                now,
                ..
            } if at == place && *whole == rest => *now,
            _ => None,
        };
        let tint = match axis {
            Some("x") => Tone::X,
            Some("y") => Tone::Y,
            Some("z") => Tone::Z,
            _ => Tone::Quiet,
        };
        let (place, before) = (place.clone(), before.clone());
        div()
            .id(SharedString::from(name))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .h(BOX)
            .px_1p5()
            .rounded(FIELD)
            .bg(match dragged {
                Some(_) => Tone::Accent.faint(cx),
                None => Tone::Raised.of(cx),
            })
            .hover(|style| style.bg(Tone::Lit.of(cx)))
            .cursor(CursorStyle::ResizeLeftRight)
            .children(axis.map(|axis| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(tint.of(cx))
                    .child(axis.to_uppercase())
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(schema::readable(dragged.unwrap_or(value))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |inspector, event: &MouseDownEvent, _, cx| {
                    inspector.gesture = Gesture::Number {
                        gesture: inspector.model.update(cx, |model, _| model.new_gesture()),
                        before: before.clone(),
                        place: place.clone(),
                        whole: rest,
                        limits,
                        pressed_at: event.position.x,
                        from: value,
                        now: None,
                    };
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    fn text(&self, place: &Place, value: &str, cx: &Context<Self>) -> AnyElement {
        let name = place.name();
        if let Some(field) = self.typing(&name, cx) {
            return field;
        }
        let (place, text) = (place.clone(), value.to_string());
        div()
            .id(SharedString::from(name.clone()))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(BOX)
            .px_1p5()
            .rounded(FIELD)
            .bg(Tone::Raised.of(cx))
            .hover(|style| style.bg(Tone::Lit.of(cx)))
            .cursor(CursorStyle::IBeam)
            .child(div().flex_1().min_w_0().truncate().child(text.clone()))
            .on_click(cx.listener(move |inspector, _, window, cx| {
                inspector.type_in(
                    place.clone(),
                    name.clone(),
                    text.clone(),
                    window,
                    cx,
                    |text| Some(json!(text)),
                );
            }))
            .into_any_element()
    }

    /// One of several words, each with the value that it stands for.
    fn choice(
        &self,
        place: &Place,
        words: impl IntoIterator<Item = (String, Value)>,
        chosen: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let items: Vec<_> = (words.into_iter())
            .map(|(word, value)| {
                let (inspector, place) = (cx.entity(), place.clone());
                let is_chosen = word == chosen;
                MenuItem::radio(word, is_chosen).on_select(move |_, cx| {
                    inspector.update(cx, |inspector, cx| {
                        inspector.edit(&place, value.clone(), cx);
                    });
                })
            })
            .collect();
        let menu = DropdownMenu::new(SharedString::from(place.name()))
            .trigger(
                boxed(place, cx)
                    .w_full()
                    .accessibility_label(format!("{chosen}, change"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(chosen.to_string()),
                    )
                    .child(
                        icon("chevrons-up-down")
                            .size(SMALL_ICON)
                            .color(Tone::Quiet.of(cx)),
                    ),
            )
            .items(items);
        // In a flex row the menu is only as wide as its button.
        (div().flex_1().min_w_0().mx_neg_0p5())
            .child(menu)
            .into_any_element()
    }

    /// What a field names, chosen from what there is, and a button that opens it if it is a file.
    fn naming(&self, names: Names, place: &Place, value: &Value, cx: &Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let choices = names.choices(&model.known, &model.files);
        let chosen = choices.iter().find(|(_, choice)| choice == value);
        let chosen = match (chosen, value) {
            (Some((name, _)), _) => name.clone(),
            // It is gone, or is a part of something, as in "tree.glb#Scene1".
            (None, Value::String(name)) => name.clone(),
            (None, value) => value.to_string(),
        };
        let choice = self.choice(place, choices, &chosen, cx);
        let file = match (names, value.as_str()) {
            (Names::File { from, .. }, Some(name)) if !name.is_empty() => {
                let name = name.split('#').next().unwrap_or_default();
                Path::new(from).join(name)
            }
            _ => return choice,
        };
        let open = Button::new(SharedString::from(format!("{}-open", place.name())))
            .icon(
                icon("external-link")
                    .size(SMALL_ICON)
                    .color(Tone::Quiet.of(cx)),
            )
            .accessibility_label(format!("Open {chosen}"))
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Small)
            .my_neg_1()
            .on_click(cx.listener(move |inspector, _, _, cx| {
                (inspector.model).update(cx, |model, cx| model.open(&file, cx));
            }));
        across([choice, open.into_any_element()].into_iter())
    }

    fn color(&self, place: &Place, value: &Value, cx: &Context<Self>) -> AnyElement {
        let Some(channels) = schema::read_color(value) else {
            return raw(value, cx);
        };
        let picking = match &self.gesture {
            Gesture::Color {
                place: at, picker, ..
            } if at == place => Some(picker.clone()),
            _ => None,
        };
        let color = match &picking {
            Some(picker) => picker.read(cx).value(),
            None => {
                from_rgba8(channels.map(|channel| (channel.clamp(0., 1.) * 255.).round() as u8))
            }
        };
        let (inspector, at) = (cx.entity(), place.clone());
        Popover::new(SharedString::from(place.name()))
            .open(picking.is_some())
            .on_open_change(move |open, _, cx| {
                inspector.update(cx, |inspector, cx| match open {
                    true => inspector.pick_color(at.clone(), color, cx),
                    false => {
                        inspector.take_back(cx);
                        inspector.gesture = Gesture::None;
                        cx.notify();
                    }
                });
            })
            .trigger(
                boxed(place, cx)
                    .mx_neg_0p5()
                    .accessibility_label("Choose a colour")
                    .child(
                        div()
                            .w(ICON * 2.)
                            .h(ICON)
                            .rounded(INNER)
                            .border_1()
                            .border_color(Tone::Line.of(cx))
                            .bg(color),
                    )
                    .child(parallax::widgets::color_picker::to_hex(color)),
            )
            .content(move |_, _, _| {
                div().w(WORDS).children(
                    picking
                        .as_ref()
                        .map(|picker| ColorPicker::new(picker).alpha(true)),
                )
            })
            .into_any_element()
    }

    /// What a new component has at a place.
    fn usual<'a>(&self, place: &Place, cx: &'a App) -> Option<&'a Value> {
        place.read(self.model.read(cx).known.usual(&place.component)?)
    }

    /// The rows of a value: its own, and those of what is inside it.
    fn rows(
        &self,
        name: &str,
        kind: &Kind,
        place: &Place,
        value: &Value,
        depth: usize,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let one = |editor: AnyElement| vec![row(name, depth, editor, cx)];
        if let Some(names) = names::named(place) {
            return one(self.naming(names, place, value, cx));
        }
        match kind {
            Kind::Bool => {
                let (inspector, at) = (cx.entity(), place.clone());
                let on = value.as_bool().unwrap_or_default();
                one(Checkbox::new(SharedString::from(place.name()))
                    .size(ControlSize::Small)
                    .accessibility_label(name.to_string())
                    .checked(on)
                    .on_change(move |_, _, _, cx| {
                        inspector.update(cx, |inspector, cx| inspector.edit(&at, json!(!on), cx));
                    })
                    .into_any_element())
            }
            Kind::Text => one(self.text(place, value.as_str().unwrap_or_default(), cx)),
            Kind::Number(limits) => match value.is_number() {
                true => one(self.number(place, Rest::Alone, None, value, *limits, cx)),
                false => one(raw(value, cx)),
            },
            Kind::Choice(words) => one(self.choice(
                place,
                words.iter().map(|word| (word.clone(), json!(word))),
                value.as_str().unwrap_or("–"),
                cx,
            )),
            Kind::Vector(axes) => {
                let boxes = axes.iter().enumerate().map(|(index, axis)| {
                    let key = schema::part_key(value, index, axis);
                    let part = match value {
                        Value::Array(_) => place.inside(&key),
                        _ => place.field(&key),
                    };
                    let number = match value {
                        Value::Array(numbers) => numbers.get(index),
                        _ => value.get(&key),
                    };
                    self.number(
                        &part,
                        Rest::Alone,
                        Some(axis),
                        number.unwrap_or(&Value::Null),
                        Limits::default(),
                        cx,
                    )
                });
                one(across(boxes))
            }
            Kind::Rotation if schema::read_rotation(value).is_some() => {
                // Read back from the quaternion, the other two angles could jump during a drag.
                let steady = match &self.gesture {
                    Gesture::Number {
                        place: at, before, ..
                    } if at == place => before,
                    _ => value,
                };
                let boxes = ["x", "y", "z"].iter().enumerate().map(|(axis, name)| {
                    let rest = Rest::Axis(axis);
                    self.number(place, rest, Some(name), steady, Limits::default(), cx)
                });
                one(across(boxes))
            }
            Kind::Color { .. } => one(self.color(place, value, cx)),
            Kind::Struct(fields) => {
                let mut rows = match depth {
                    // The component's own name is its heading.
                    0 => Vec::new(),
                    _ => one(div().into_any_element()),
                };
                for (field, inner) in fields {
                    let inside = value.get(field).unwrap_or(&Value::Null);
                    rows.extend(self.rows(
                        field,
                        inner,
                        &place.field(field),
                        inside,
                        depth + 1,
                        cx,
                    ));
                }
                rows
            }
            Kind::Variants(shapes) => {
                let (chosen, inside) = match value {
                    Value::Object(object) => object
                        .iter()
                        .next()
                        .map_or(("–", None), |(name, inner)| (name.as_str(), Some(inner))),
                    _ => (value.as_str().unwrap_or("–"), None),
                };
                let usual = self.usual(place, cx);
                let words = shapes.iter().map(|(name, inner)| {
                    let usual = usual.filter(|usual| usual.get(name).is_some());
                    let value = match (usual, inner) {
                        (Some(usual), _) => usual.clone(),
                        (None, Some(inner)) => json!({ name: schema::blank(inner) }),
                        (None, None) => json!(name),
                    };
                    (name.clone(), value)
                });
                let mut rows = one(self.choice(place, words, chosen, cx));
                if let Some((_, Some(inner))) = shapes.iter().find(|(name, _)| name == chosen)
                    && let Some(inside) = inside
                {
                    let inner_rows =
                        self.rows(chosen, inner, &place.inside(chosen), inside, depth + 1, cx);
                    // The choice names the variant already, so its struct needs no heading.
                    let heading = usize::from(matches!(inner, Kind::Struct(_)));
                    rows.extend(inner_rows.into_iter().skip(heading));
                }
                rows
            }
            Kind::List(item) => {
                let items = value.as_array().cloned().unwrap_or_default();
                // A list of another length is another value, so the button brings the whole of it.
                let button = |id: String, image, label, new: Vec<Value>| {
                    let at = place.clone();
                    Button::new(SharedString::from(id))
                        .icon(icon(image).size(SMALL_ICON).color(Tone::Quiet.of(cx)))
                        .accessibility_label(label)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Small)
                        // No higher than the row.
                        .my_neg_1()
                        .on_click(cx.listener(move |inspector, _, _, cx| {
                            inspector.edit(&at, new.clone().into(), cx);
                        }))
                        .into_any_element()
                };
                let mut longer = items.clone();
                let usual = self.usual(place, cx).and_then(|usual| usual.get(0));
                longer.push(usual.map_or_else(|| schema::blank(item), Value::clone));
                let count = match items.len() {
                    0 => "None".into(),
                    1 => "1 item".into(),
                    count => format!("{count} items"),
                };
                let mut rows = one(across(
                    [
                        div().flex_1().child(count).into_any_element(),
                        button(
                            format!("{}-add", place.name()),
                            "plus",
                            format!("Add to {name}"),
                            longer,
                        ),
                    ]
                    .into_iter(),
                ));
                for (index, value) in items.iter().enumerate() {
                    let at = place.inside(&index.to_string());
                    let title = (index + 1).to_string();
                    let mut shorter = items.clone();
                    shorter.remove(index);
                    let remove = button(
                        format!("{}-remove", at.name()),
                        "x",
                        format!("Remove {title} of {name}"),
                        shorter,
                    );
                    let mut inside = self
                        .rows(&title, item, &at, value, depth + 1, cx)
                        .into_iter();
                    // Beside its number, or the one box it has.
                    let first = div()
                        .flex_1()
                        .min_w_0()
                        .children(inside.next())
                        .into_any_element();
                    rows.push(across([first, remove].into_iter()));
                    rows.extend(inside);
                }
                rows
            }
            Kind::Map(item) => {
                let known = &self.model.read(cx).known;
                let there = value.as_object().into_iter().flatten();
                let mut names: Vec<&String> = there.map(|(name, _)| name).collect();
                let named = known.materials.iter().flat_map(|all| &all.named);
                let named = named.filter(|_| place.component == "Material");
                let usual = known.names(place);
                let own = named.chain(usual.into_iter().flat_map(|names| names.keys()));
                names.extend(own.filter(|own| !names.contains(own)).collect::<Vec<_>>());
                let blank = schema::blank(item);
                let rows = names.into_iter().flat_map(|name| {
                    let usual = || usual.and_then(|usual| usual.get(name));
                    let inside = value.get(name).or_else(usual).unwrap_or(&blank);
                    self.rows(name, item, &place.inside(name), inside, depth + 1, cx)
                });
                let mut rows: Vec<_> = rows.collect();
                if !rows.is_empty() {
                    rows.splice(0..0, one(div().into_any_element()));
                }
                rows
            }
            Kind::Optional(inner) => {
                let (inspector, at, on) = (cx.entity(), place.clone(), !value.is_null());
                let new = if on {
                    Value::Null
                } else {
                    schema::blank(inner)
                };
                let mut rows = one(Checkbox::new(SharedString::from(format!(
                    "{}-set",
                    place.name()
                )))
                .size(ControlSize::Small)
                .accessibility_label(format!("{name} is set"))
                .checked(on)
                .on_change(move |_, _, _, cx| {
                    inspector.update(cx, |inspector, cx| inspector.edit(&at, new.clone(), cx));
                })
                .into_any_element());
                if on {
                    rows.extend(self.rows("value", inner, place, value, depth + 1, cx));
                }
                rows
            }
            Kind::Rotation | Kind::Raw => one(raw(value, cx)),
        }
    }

    /// What is wrong in the file that a component of the shown entity names. A click opens it there.
    fn wrong(&self, component: &str, cx: &App) -> Option<AnyElement> {
        let known = &self.model.read(cx).known;
        let id = known.shown.as_ref()?.id;
        let wrong = (known.wrong())
            .find(|wrong| wrong.component == component && wrong.entities.contains(&id))?;
        Some(self.told(&wrong, cx))
    }

    fn told(&self, wrong: &Wrong, cx: &App) -> AnyElement {
        let error = wrong.error;
        let place = source::Spot::of_error(&wrong.file, error);
        let danger = Tone::Danger.of(cx);
        let line = error.line.map(|line| format!("Line {line}: "));
        let model = self.model.clone();
        let words = div()
            .id(SharedString::from(format!("{}-error", wrong.component)))
            .flex()
            .gap_1p5()
            .p_1p5()
            .rounded(FIELD)
            .bg(Tone::Danger.faint(cx))
            .hover(|style| style.bg(Tone::Lit.of(cx)))
            .cursor_pointer()
            .text_xs()
            .text_color(danger)
            .child(
                div()
                    .flex_none()
                    .pt_0p5()
                    .child(icon("circle-x").size(SMALL_ICON).color(danger)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(format!("{}{}", line.unwrap_or_default(), error.text))
                    .when(wrong.runs, |this| {
                        this.child("The version before it still runs.")
                    }),
            )
            .on_click(move |_, _, cx| {
                model.update(cx, |_, cx| cx.emit(ShowText(place.clone())));
            });
        words.into_any_element()
    }

    /// The shown material on a sphere, with its fields.
    fn material(&self, material: &Material, cx: &Context<Self>) -> AnyElement {
        let known = &self.model.read(cx).known;
        let files = known.materials.iter().flat_map(|all| &all.files);
        let users = files.filter(|file| file.file == material.file);
        let users = match users.map(|file| file.entities.len()).sum() {
            0 => "Nothing in the scene has it".into(),
            1 => "One thing in the scene has it".into(),
            count => format!("{count} things in the scene have it, and all change with it"),
        };
        let fields = (material.value.as_ref().zip(self.kinds.get(MATERIAL)))
            .map(|(value, kind)| self.rows("", kind, &Place::component(MATERIAL), value, 0, cx));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.ball.clone())
            .child(
                (div().text_xs().text_center())
                    .text_color(Tone::Quiet.of(cx))
                    .child(users),
            )
            .children(fields.into_iter().flatten())
            .into_any_element()
    }

    /// What stands above an entity's components, and those.
    fn entity(&self, shown: &Thing, cx: &Context<Self>) -> (Heading, Vec<AnyElement>) {
        let known = &self.model.read(cx).known;
        let (image, tone) = entity_icon(shown);
        let more = known.selected().len().saturating_sub(1);
        let title = match more {
            0 => label(shown),
            more => format!("{} and {more} more", label(shown)),
        };
        let add = self.add(&shown.components, cx).into_any_element();
        let mut names: Vec<&String> = shown.components.keys().collect();
        names.sort_by_key(|name| {
            FIRST
                .iter()
                .position(|first| first == name)
                .unwrap_or(FIRST.len())
        });
        let gone = (shown.changed.iter())
            .filter(|name| !shown.components.contains_key(*name) && self.is_changed(name, cx));
        let gone = gone.map(|name| {
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .h(ROW)
                .pl_1p5()
                .rounded(FIELD)
                .bg(Tone::Ground.of(cx))
                .text_sm()
                .text_color(Tone::Quiet.of(cx))
                .child(
                    (div().flex_1().min_w_0().truncate())
                        .child(format!("{name} is taken off here")),
                )
                .child(self.revert(name, cx))
                .into_any_element()
        });
        let components = (names.into_iter())
            .map(|name| self.component(name, &shown.components[name], cx))
            .chain(gone);
        ((image, tone, title, add), components.collect())
    }

    fn component(&self, name: &str, value: &Value, cx: &Context<Self>) -> AnyElement {
        let quiet = Tone::Quiet.of(cx);
        let (image, tone) = component_icon(name);
        let folded = self.folded.contains(name);
        let (fold, remove) = (name.to_string(), name.to_string());
        let heading = div()
            .id(SharedString::from(format!("{name}-heading")))
            .flex()
            .items_center()
            .gap_1p5()
            .h(ROW)
            .pl_1p5()
            .text_sm()
            .child(
                icon(if folded {
                    "chevron-right"
                } else {
                    "chevron-down"
                })
                .size(SMALL_ICON)
                .color(quiet),
            )
            .child(glyph(image, tone, cx))
            // A type two crates share comes by its full path: the end tells most.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(name.rsplit("::").next().unwrap_or(name).to_string()),
            )
            .when(self.is_changed(name, cx), |this| {
                this.child(self.revert(name, cx))
            })
            .child(
                Button::new(SharedString::from(format!("{name}-remove")))
                    .icon(icon("x").size(SMALL_ICON).color(quiet))
                    .accessibility_label(format!("Remove {name}"))
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Small)
                    .on_click(cx.listener(move |inspector, _, _, cx| {
                        cx.stop_propagation();
                        inspector.model.update(cx, |model, cx| {
                            if let Some(shown) = &model.known.shown {
                                let components = vec![remove.clone()];
                                model.tell(
                                    Command::Remove {
                                        id: shown.id,
                                        components,
                                    },
                                    cx,
                                );
                            }
                        });
                    })),
            )
            .on_click(cx.listener(move |inspector, _, _, cx| {
                if !inspector.folded.remove(&fold) {
                    inspector.folded.insert(fold.clone());
                }
                cx.notify();
            }));
        let mut rows = match (folded, self.kinds.get(name)) {
            (true, _) => Vec::new(),
            _ if name == "Thoughts" => self.thoughts(value, cx),
            _ if name == "Dialogue" => dialogue(value, cx),
            (false, Some(kind)) => self.rows("Value", kind, &Place::component(name), value, 0, cx),
            // A type the engine shows and doesn't let anyone edit.
            (false, None) => vec![row("Value", 0, raw(value, cx), cx)],
        };
        if !folded {
            rows.extend(self.wrong(name, cx));
        }
        if name == "Material"
            && !folded
            && let Some(material) = &self.model.read(cx).known.material
        {
            rows.push(self.material(material, cx));
        }
        if name == "Model" && !folded && !self.model.read(cx).known.animations.is_empty() {
            rows.push(self.playback.clone().into_any_element());
        }
        div()
            .flex()
            .flex_col()
            .rounded(FIELD)
            .bg(Tone::Ground.of(cx))
            .child(heading)
            .when(!rows.is_empty(), |this| {
                this.child(div().flex().flex_col().gap_1().pb_2().px_2().children(rows))
            })
            .into_any_element()
    }

    /// What somebody with a Behaviour was asked and answered, as the tree that it is.
    fn thoughts(&self, value: &Value, cx: &App) -> Vec<AnyElement> {
        let known = &self.model.read(cx).known;
        let quiet = Tone::Quiet.of(cx);
        let about = value["noticed"].as_u64().map(|id| {
            let entity = known.entities.iter().find(|entity| entity.id == Id(id));
            let name = entity.map_or_else(|| format!("Entity {id}"), label);
            row("About", 0, name.into_any_element(), cx)
        });
        let steps = value["steps"].as_array().into_iter().flatten();
        let steps = steps.map(|step| {
            let text = |field: &str| step[field].as_str().unwrap_or_default().to_string();
            let (image, tone, words) = match step["answer"].as_str() {
                Some("Running") => ("play", Tone::Accent, Tone::Text),
                Some("Done") => ("check", Tone::Quiet, Tone::Text),
                Some("Passed") => ("minus", Tone::Quiet, Tone::Quiet),
                _ => ("x", Tone::Quiet, Tone::Quiet),
            };
            let depth = step["depth"].as_u64().unwrap_or_default() as f32;
            let score = step["score"].as_f64();
            div()
                .flex()
                .gap_1p5()
                .pl(ICON * depth)
                .text_xs()
                .child(
                    div()
                        .flex_none()
                        .pt_0p5()
                        .child(icon(image).size(SMALL_ICON).color(tone.of(cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(words.of(cx))
                        .child(text("what"))
                        .when(!text("why").is_empty(), |this| {
                            this.child(div().text_color(quiet).child(text("why")))
                        }),
                )
                .children(score.map(|score| {
                    div()
                        .flex_none()
                        .text_color(quiet)
                        .child(format!("{score:.2}"))
                }))
                .into_any_element()
        });
        let mut rows: Vec<AnyElement> = about.into_iter().chain(steps).collect();
        if rows.is_empty() {
            rows.push(row("Nothing yet", 0, div().into_any_element(), cx));
        }
        rows
    }

    /// Whether the scene has it otherwise than the file that the entity comes from. In a game nearly all is.
    fn is_changed(&self, component: &str, cx: &App) -> bool {
        let known = &self.model.read(cx).known;
        let changed = known.shown.iter().flat_map(|shown| &shown.changed);
        known.mode() == Some(Mode::Edit) && changed.into_iter().any(|name| name == component)
    }

    /// The button that takes a component back to what the file says.
    fn revert(&self, name: &str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let component = name.to_string();
        let button = Button::new(SharedString::from(format!("{name}-revert")))
            .icon(icon("undo-2").size(SMALL_ICON).color(Tone::Accent.of(cx)))
            .accessibility_label(format!("Take back the changes of {name}"))
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Small)
            .on_click(cx.listener(move |inspector, _, _, cx| {
                cx.stop_propagation();
                let components = vec![component.clone()];
                inspector.model.update(cx, |model, cx| {
                    if let Some(id) = model.known.shown.as_ref().map(|shown| shown.id) {
                        model.tell(Command::Revert { id, components }, cx);
                    }
                });
            }));
        Tooltip::new(
            SharedString::from(format!("{name}-revert-tip")),
            "Changed in this scene. Take it back to what the file says",
        )
        .trigger(button)
    }

    /// The button that opens the searchable list of types the entity lacks.
    fn add(&self, components: &Components, cx: &Context<Self>) -> impl IntoElement + use<> {
        let known = &self.model.read(cx).known;
        let missing: Vec<_> = (known.types.iter())
            .filter(|known| !components.contains_key(&known.name))
            .map(|known| (known.name.clone(), known.default.clone()))
            .collect();
        let (toggled, chosen) = (cx.entity(), cx.entity());
        let palette = self.palette.clone();
        Popover::new("add-component")
            .open(matches!(self.gesture, Gesture::Adding))
            .on_open_change(move |open, window, cx| {
                toggled.update(cx, |inspector, cx| {
                    inspector.gesture = if *open {
                        Gesture::Adding
                    } else {
                        Gesture::None
                    };
                    if *open {
                        inspector.palette.update(cx, |palette, cx| {
                            palette.set_query("", window, cx);
                            palette.focus(window, cx);
                        });
                    }
                    cx.notify();
                });
            })
            .trigger(
                Button::new("add-component-button")
                    .icon(icon("plus").size(ICON))
                    .label("Add Component")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Small),
            )
            .content(move |_, _, _| {
                let items = missing
                    .iter()
                    .map(|(name, _)| CommandItem::new().label(name.clone()));
                div().w(WORDS).child(
                    Palette::new(&palette)
                        .bordered(false)
                        .placeholder("Find a component")
                        .items(items.collect::<Vec<_>>())
                        .on_confirm(move |at, _, cx| {
                            let Some((name, value)) = missing.get(at.row).cloned() else {
                                return;
                            };
                            chosen.update(cx, |inspector, cx| {
                                inspector.gesture = Gesture::None;
                                inspector.model.update(cx, |model, cx| {
                                    if let Some(shown) = &model.known.shown {
                                        let components = Components::from([(name, value)]);
                                        model.tell(
                                            Command::Insert {
                                                id: shown.id,
                                                components,
                                            },
                                            cx,
                                        );
                                    }
                                });
                                cx.notify();
                            });
                        }),
                )
            })
    }
}

/// What stands at a number's place once it is `number`, given what stood there before.
fn number_value(before: &Value, rest: Rest, limits: Limits, number: f64) -> Option<Value> {
    match rest {
        Rest::Alone => Some(schema::number(number, limits)),
        Rest::Axis(axis) => {
            let mut degrees = schema::degrees(schema::read_rotation(before)?);
            degrees[axis] = number;
            Some(json!(schema::quaternion(degrees)))
        }
    }
}

/// Names a number's box and the field that takes its place.
fn number_name(place: &Place, rest: Rest) -> String {
    match rest {
        Rest::Alone => place.name(),
        Rest::Axis(axis) => format!("{}#{axis}", place.name()),
    }
}

/// A button that looks like the other values' boxes.
fn boxed(place: &Place, cx: &App) -> Button {
    let fill = Tone::Raised.of(cx);
    Button::new(SharedString::from(format!("{}-button", place.name())))
        .variant(ButtonVariant::Secondary)
        .size(ControlSize::Small)
        // Its focus ring's width, so the box itself lines up.
        .my_neg_0p5()
        .part(ButtonPart::Surface, move |style| {
            style
                .h(BOX)
                .min_h(BOX)
                .px_1p5()
                .rounded(FIELD)
                .bg(fill)
                .text_sm()
                .font_weight(FontWeight::NORMAL)
        })
}

/// What was said to and by somebody with a Persona, who by and in full.
fn dialogue(value: &Value, cx: &App) -> Vec<AnyElement> {
    let text = |of: &Value| of.as_str().unwrap_or_default().to_string();
    let said = value["lines"].as_array().into_iter().flatten();
    let said = said.map(|line| (text(&line["by"]), text(&line["text"])));
    let facts = [("Choice", "choice"), ("Why", "why")];
    let facts = facts.map(|(name, field)| (name.to_string(), text(&value[field])));
    [("State".into(), text(&value["state"]))]
        .into_iter()
        .chain(said)
        .chain(facts.into_iter().filter(|(_, text)| !text.is_empty()))
        .map(|(name, text)| {
            let text = div().flex_1().min_w_0().text_xs().child(text);
            row(&name, 0, text.into_any_element(), cx)
        })
        .collect()
}

/// "shadow_maps_enabled" as a person writes it.
fn spoken(name: &str) -> String {
    let mut words = name.replace('_', " ");
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    words
}

fn row(name: &str, depth: usize, editor: AnyElement, cx: &App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_h(BOX)
        .text_sm()
        .child(
            div()
                .flex_none()
                .w(LABEL)
                // A long name takes a second line: cut, "Shadow maps enabled" and "Shadow map bias" look alike.
                .text_xs()
                .pl(ICON * depth.saturating_sub(1) as f32)
                .text_color(Tone::Quiet.of(cx))
                .child(spoken(name)),
        )
        .child(div().flex().flex_1().min_w_0().items_center().child(editor))
        .into_any_element()
}

fn across(boxes: impl Iterator<Item = AnyElement>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .gap_1()
        .children(boxes)
        .into_any_element()
}

fn raw(value: &Value, cx: &App) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_xs()
        .text_color(Tone::Quiet.of(cx))
        .child(value.to_string())
        .into_any_element()
}

impl Inspector {
    /// Looks at a running game again in a moment. Drawing asks for it, so a hidden inspector costs the game nothing.
    fn keep_following(&mut self, cx: &mut Context<Self>) {
        let known = &self.model.read(cx).known;
        if self.following || known.shown.is_none() || known.mode() != Some(Mode::Playing) {
            return;
        }
        self.following = true;
        cx.spawn(async move |inspector, cx| {
            cx.background_executor().timer(FOLLOW).await;
            let looked = inspector.update(cx, |inspector, cx| {
                inspector.model.update(cx, |model, cx| model.follow(cx))
            })?;
            looked.await;
            inspector.update(cx, |inspector, cx| {
                inspector.following = false;
                cx.notify();
            })
        })
        .detach();
    }
}

impl Render for Inspector {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_following(cx);
        let known = &self.model.read(cx).known;
        let base = (div().size_full().flex().flex_col().track_focus(&self.focus)).on_key_down(
            cx.listener(|inspector, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    inspector.take_back(cx);
                }
            }),
        );
        let (heading, list) = if let Some(file) = &self.model.read(cx).opened {
            let path = Path::new(ASSETS).join(file);
            let material = (known.material.iter()).find(|material| material.file == *file);
            let wrong = (known.wrong()).find(|wrong| Path::new(&wrong.file) == path);
            let card = div()
                .p_2()
                .rounded(FIELD)
                .bg(Tone::Ground.of(cx))
                .children(material.map(|material| self.material(material, cx)))
                .children(wrong.map(|wrong| self.told(&wrong, cx)));
            let close = Button::new("close-material")
                .icon(icon("x").size(SMALL_ICON).color(Tone::Quiet.of(cx)))
                .accessibility_label("Close the material")
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .on_click(cx.listener(|inspector, _, _, cx| {
                    (inspector.model).update(cx, |model, cx| model.open_material(None, cx));
                }));
            let (image, tone) = files::Kind::Material.icon();
            let title = File::new(path).title().0;
            let heading = (image, tone, title, close.into_any_element());
            (heading, vec![card.into_any_element()])
        } else if let Some(shown) = &known.shown {
            self.entity(shown, cx)
        } else {
            let (image, why) = match known.status {
                Some(_) => (
                    "mouse-pointer-click",
                    "Select an entity in the view or the scene to see and change what it is made of.",
                ),
                None => ("unplug", "The engine does not run"),
            };
            return base.child(empty(image, why, cx));
        };
        let (image, tone, title, button) = heading;
        let heading = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_2()
            .h(BAR)
            .text_sm()
            .child(glyph(image, tone, cx))
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(button);
        let list = div()
            .flex()
            .flex_col()
            .gap_1()
            .pb_1()
            .pl_1()
            .pr(SCROLLBAR)
            .children(list);
        let (moving, releasing) = (cx.entity(), cx.entity());
        // A number's drag goes on wherever the pointer is, so the window's own listeners follow it.
        let follow = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        moving.update(cx, |inspector, cx| inspector.dragged(event.position.x, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        releasing.update(cx, |inspector, cx| {
                            if matches!(inspector.gesture, Gesture::Number { .. }) {
                                inspector.dropped(window, cx);
                            }
                        });
                    }
                });
            },
        );
        base.child(heading)
            .child(ScrollView::new("components").flex_1().min_h_0().child(list))
            .when(matches!(self.gesture, Gesture::Number { .. }), |this| {
                this.child(follow.absolute().size_0())
            })
    }
}
