//! The inspector panel: the first selected entity's components, each field drawn by its kind (schema.rs). A gesture sends
//! one edit, when it ends, so it is one undo step.

use std::collections::{HashMap, HashSet};

use locus_protocol::{Command, Components};
use parallax::{
    gpui::{
        CursorStyle, DispatchPhase, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
        MouseUpEvent, canvas,
    },
    icons::icon,
    prelude::*,
    widgets::{
        ButtonPart, Checkbox, ControlSize, DropdownMenu, MenuItem, Popover, ScrollView,
        actions::Cancel,
        color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState, from_rgba8, to_rgba8},
        text_field::{TextField, TextFieldEvent},
    },
};
use parallax_command_palette::{Command as Palette, CommandItem, CommandState};
use serde_json::{Value, json};

use crate::{
    known::label,
    model::Model,
    panel::{BOX, dock_panel, empty, small_field},
    schema::{self, Kind, Limits, Place},
};

/// These stand first; the others follow by name.
const FIRST: [&str; 2] = ["Name", "Transform"];
/// How far the pointer goes before a press on a number is a drag.
const DRAG_STARTS: Pixels = px(3.);

/// What the person is in the middle of. One thing at a time.
enum Gesture {
    None,
    /// The button went down on a number. `now` is where the drag has taken it, once it is one.
    Number {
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
    Color {
        place: Place,
        picker: Entity<ColorPickerState>,
        _done: Subscription,
    },
    /// The list of component types is open.
    Adding,
}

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
    focus: FocusHandle,
}

dock_panel!(Inspector, "inspector", "Inspector");

impl Inspector {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |inspector, model, cx| {
            let model = model.read(cx);
            if inspector.kinds_of != model.run || inspector.kinds.len() != model.known.types.len() {
                inspector.kinds_of = model.run;
                inspector.kinds = (model.known.types.iter())
                    .map(|found| (found.name.clone(), schema::kind(&found.schema)))
                    .collect();
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            gesture: Gesture::None,
            folded: HashSet::new(),
            kinds: HashMap::new(),
            kinds_of: 0,
            palette: cx.new(|cx| CommandState::new(window, cx)),
            focus: cx.focus_handle(),
        }
    }

    fn edit(&self, place: &Place, new: Value, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.edit(place, new, cx));
    }

    /// What a number's gesture comes to, as the value at its place.
    fn number_value(
        &self,
        place: &Place,
        rest: Rest,
        limits: Limits,
        number: f64,
        cx: &App,
    ) -> Option<Value> {
        match rest {
            Rest::Alone => Some(schema::number(number, limits)),
            Rest::Axis(axis) => {
                let shown = self.model.read(cx).known.shown.as_ref()?;
                let mut degrees = schema::degrees(schema::read_rotation(
                    place.read(shown.components.get(&place.component)?)?,
                )?);
                degrees[axis] = number;
                Some(json!(schema::quaternion(degrees)))
            }
        }
    }

    fn dragged(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Gesture::Number {
            limits,
            pressed_at,
            from,
            now,
            ..
        } = &mut self.gesture
        {
            let pixels = x - *pressed_at;
            if now.is_some() || pixels.abs() > DRAG_STARTS {
                *now = Some(schema::scrub(*from, f32::from(pixels).into(), *limits));
                cx.notify();
            }
        }
    }

    /// The button is up: a drag becomes an edit, a click opens the number for typing.
    fn dropped(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.gesture, Gesture::None) {
            Gesture::Number {
                place,
                whole,
                limits,
                now: Some(now),
                ..
            } => {
                if let Some(value) = self.number_value(&place, whole, limits, now, cx) {
                    self.edit(&place, value, cx);
                }
            }
            Gesture::Number {
                place,
                whole,
                limits,
                from,
                now: None,
                ..
            } => {
                let name = number_name(&place, whole);
                self.type_in(
                    place,
                    name,
                    schema::readable(from),
                    window,
                    cx,
                    move |inspector, place, text, cx| {
                        let number = schema::limited(text.trim().parse().ok()?, limits);
                        inspector.number_value(place, whole, limits, number, cx)
                    },
                );
            }
            other => self.gesture = other,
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
        read: impl Fn(&Self, &Place, &str, &App) -> Option<Value> + 'static,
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
                    && let Some(value) = read(inspector, &place, &typed, cx)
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
            if let (ColorPickerEvent::Release(color), Gesture::Color { place, .. }) =
                (event, &inspector.gesture)
            {
                let place = place.clone();
                let channels = to_rgba8(*color).map(|channel| f64::from(channel) / 255.);
                let shown = inspector.model.read(cx).known.shown.as_ref();
                let old =
                    shown.and_then(|shown| place.read(shown.components.get(&place.component)?));
                if let Some(new) = old.and_then(|old| schema::write_color(channels, old)) {
                    inspector.edit(&place, new, cx);
                }
            }
            cx.notify();
        });
        self.gesture = Gesture::Color {
            place,
            picker,
            _done: done,
        };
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
        value: f64,
        limits: Limits,
        cx: &Context<Self>,
    ) -> AnyElement {
        let name = number_name(place, rest);
        if let Some(field) = self.typing(&name, cx) {
            return field;
        }
        let dragged = match &self.gesture {
            Gesture::Number {
                place: at,
                whole,
                now,
                ..
            } if at == place && *whole == rest => *now,
            _ => None,
        };
        let colors = cx.theme().colors;
        // Godot's and Blender's colours of the axes.
        let tint = match axis {
            Some("x") => hsla(0.99, 0.8, 0.66, 1.),
            Some("y") => hsla(0.27, 0.6, 0.55, 1.),
            Some("z") => hsla(0.59, 0.85, 0.68, 1.),
            _ => colors.muted_foreground,
        };
        let place = place.clone();
        div()
            .id(SharedString::from(name))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .h(BOX)
            .px_1p5()
            .rounded(px(5.))
            .bg(if dragged.is_some() {
                colors.selection
            } else {
                colors.secondary
            })
            .hover(|style| style.bg(colors.secondary_hover))
            .cursor(CursorStyle::ResizeLeftRight)
            .children(axis.map(|axis| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(tint)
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
        let colors = cx.theme().colors;
        let (place, text) = (place.clone(), value.to_string());
        div()
            .id(SharedString::from(name.clone()))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(BOX)
            .px_1p5()
            .rounded(px(5.))
            .bg(colors.secondary)
            .hover(|style| style.bg(colors.secondary_hover))
            .cursor(CursorStyle::IBeam)
            .child(div().flex_1().min_w_0().truncate().child(text.clone()))
            .on_click(cx.listener(move |inspector, _, window, cx| {
                inspector.type_in(
                    place.clone(),
                    name.clone(),
                    text.clone(),
                    window,
                    cx,
                    |_, _, text, _| Some(json!(text)),
                );
            }))
            .into_any_element()
    }

    /// One of several words. `make` turns the one chosen into the new value.
    fn choice(
        &self,
        place: &Place,
        words: impl Iterator<Item = String>,
        chosen: &str,
        make: impl Fn(&str) -> Value + Clone + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors;
        let items: Vec<_> = words
            .map(|word| {
                let (inspector, place, make) = (cx.entity(), place.clone(), make.clone());
                MenuItem::radio(word.clone(), word == chosen).on_select(move |_, cx| {
                    inspector.update(cx, |inspector, cx| inspector.edit(&place, make(&word), cx));
                })
            })
            .collect();
        DropdownMenu::new(SharedString::from(place.name()))
            .trigger(
                boxed(place, cx)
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
                            .size(px(12.))
                            .color(colors.muted_foreground),
                    ),
            )
            .items(items)
            .into_any_element()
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
        let colors = cx.theme().colors;
        Popover::new(SharedString::from(place.name()))
            .open(picking.is_some())
            .on_open_change(move |open, _, cx| {
                inspector.update(cx, |inspector, cx| match open {
                    true => inspector.pick_color(at.clone(), color, cx),
                    false => {
                        inspector.gesture = Gesture::None;
                        cx.notify();
                    }
                });
            })
            .trigger(
                boxed(place, cx)
                    .accessibility_label("Choose a colour")
                    .child(
                        div()
                            .w(px(28.))
                            .h(px(14.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(colors.input)
                            .bg(color),
                    )
                    .child(parallax::widgets::color_picker::to_hex(color)),
            )
            .content(move |_, _, _| {
                div().w(px(240.)).children(
                    picking
                        .as_ref()
                        .map(|picker| ColorPicker::new(picker).alpha(true)),
                )
            })
            .into_any_element()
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
            Kind::Number(limits) => match value.as_f64() {
                Some(number) => one(self.number(place, Rest::Alone, None, number, *limits, cx)),
                None => one(raw(value, cx)),
            },
            Kind::Choice(words) => one(self.choice(
                place,
                words.iter().cloned(),
                value.as_str().unwrap_or("–"),
                |word| json!(word),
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
                        number.and_then(Value::as_f64).unwrap_or_default(),
                        Limits::default(),
                        cx,
                    )
                });
                one(across(boxes))
            }
            Kind::Rotation => match schema::read_rotation(value) {
                Some(quaternion) => {
                    let degrees = schema::degrees(quaternion);
                    let boxes = (["x", "y", "z"].iter().zip(degrees).enumerate()).map(
                        |(axis, (name, angle))| {
                            self.number(
                                place,
                                Rest::Axis(axis),
                                Some(name),
                                angle,
                                Limits::default(),
                                cx,
                            )
                        },
                    );
                    one(across(boxes))
                }
                None => one(raw(value, cx)),
            },
            Kind::Color => one(self.color(place, value, cx)),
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
                let words = shapes.iter().map(|(name, _)| name.clone());
                let made: HashMap<String, Value> = (shapes.iter())
                    .map(|(name, inner)| {
                        let value = inner
                            .as_ref()
                            .map_or(json!(name), |inner| json!({ name: schema::blank(inner) }));
                        (name.clone(), value)
                    })
                    .collect();
                let mut rows =
                    one(self.choice(place, words, chosen, move |word| made[word].clone(), cx));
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
            Kind::Raw => one(raw(value, cx)),
        }
    }

    fn component(&self, name: &str, value: &Value, cx: &Context<Self>) -> AnyElement {
        let colors = cx.theme().colors;
        let folded = self.folded.contains(name);
        let (fold, remove) = (name.to_string(), name.to_string());
        let heading = div()
            .id(SharedString::from(format!("{name}-heading")))
            .flex()
            .items_center()
            .gap_1()
            .h(px(28.))
            .pl_1()
            .bg(colors.muted.opacity(0.6))
            .text_sm()
            .child(
                icon(if folded {
                    "chevron-right"
                } else {
                    "chevron-down"
                })
                .size(px(14.))
                .color(colors.muted_foreground),
            )
            // A type two crates share comes by its full path: the end tells most.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(name.rsplit("::").next().unwrap_or(name).to_string()),
            )
            .child(
                Button::new(SharedString::from(format!("{name}-remove")))
                    .icon(icon("x").size(px(13.)).color(colors.muted_foreground))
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
        let rows = match (folded, self.kinds.get(name)) {
            (true, _) => Vec::new(),
            (false, Some(kind)) => self.rows("Value", kind, &Place::component(name), value, 0, cx),
            // A type the engine shows and doesn't let anyone edit.
            (false, None) => vec![row("Value", 0, raw(value, cx), cx)],
        };
        div()
            .flex()
            .flex_col()
            .child(heading)
            .when(!rows.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_1p5()
                        .px_2()
                        .children(rows),
                )
            })
            .into_any_element()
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
                    .icon(icon("plus").size(px(14.)))
                    .label("Add Component")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Small),
            )
            .content(move |_, _, _| {
                let items = missing
                    .iter()
                    .map(|(name, _)| CommandItem::new().label(name.clone()));
                div().w(px(260.)).child(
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

/// Names a number's box and the field that takes its place.
fn number_name(place: &Place, rest: Rest) -> String {
    match rest {
        Rest::Alone => place.name(),
        Rest::Axis(axis) => format!("{}#{axis}", place.name()),
    }
}

/// A button that looks like the other values' boxes.
fn boxed(place: &Place, cx: &App) -> Button {
    let fill = cx.theme().colors.secondary;
    Button::new(SharedString::from(format!("{}-button", place.name())))
        .variant(ButtonVariant::Secondary)
        .size(ControlSize::Small)
        // Its focus ring's width, so the box itself lines up.
        .my(px(-2.))
        .part(ButtonPart::Surface, move |style| {
            style
                .h(BOX)
                .min_h(BOX)
                .px_1p5()
                .rounded(px(5.))
                .bg(fill)
                .text_sm()
                .font_weight(FontWeight::NORMAL)
        })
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
                .w(px(104.))
                // A long name takes a second line: cut, "Shadow maps enabled" and "Shadow map bias" look alike.
                .line_height(px(18.))
                .pl(px(10.) * depth.saturating_sub(1) as f32)
                .text_color(cx.theme().colors.muted_foreground)
                .child(spoken(name)),
        )
        .child(div().flex().flex_1().min_w_0().items_center().child(editor))
        .into_any_element()
}

fn across(boxes: impl Iterator<Item = AnyElement>) -> AnyElement {
    div()
        .flex()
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
        .text_color(cx.theme().colors.muted_foreground)
        .child(value.to_string())
        .into_any_element()
}

impl Render for Inspector {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = &self.model.read(cx).known;
        let base = div().size_full().flex().flex_col().track_focus(&self.focus);
        let Some(shown) = &known.shown else {
            let why = if known.status.is_some() {
                "Select an entity to see its components"
            } else {
                "No engine"
            };
            return base.child(empty(why, cx));
        };
        let colors = cx.theme().colors;
        let more = known.selected().len().saturating_sub(1);
        let heading = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(36.))
            .border_b_1()
            .border_color(colors.border)
            .text_sm()
            .child(div().flex_1().min_w_0().truncate().child(match more {
                0 => label(shown),
                more => format!("{} and {more} more", label(shown)),
            }))
            .child(self.add(&shown.components, cx));
        let mut names: Vec<&String> = shown.components.keys().collect();
        names.sort_by_key(|name| {
            FIRST
                .iter()
                .position(|first| first == name)
                .unwrap_or(FIRST.len())
        });
        let components = names
            .into_iter()
            .map(|name| self.component(name, &shown.components[name], cx));
        let list = div()
            .flex()
            .flex_col()
            .gap_px()
            .children(components.collect::<Vec<_>>());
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
