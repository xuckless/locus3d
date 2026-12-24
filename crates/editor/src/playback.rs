//! What the shown entity's model can play: a row for each animation, with a button that plays it in the view, and a bar to
//! go through it by hand. The scene stays as it is: the engine only shows the pose.

use std::time::{Duration, Instant};

use locus_protocol::{Animation, Command, Id, Mode};
use parallax::{
    icons::icon,
    prelude::*,
    widgets::{ControlSize, Slider, SliderEvent, SliderState},
};

use crate::{
    look::{FIELD, ROW, SMALL_ICON, Tone},
    model::Model,
};

/// How long after one pose comes the next.
const FRAME: Duration = Duration::from_millis(16);

pub struct Playback {
    model: Entity<Model>,
    showing: Option<Showing>,
}

/// The animation that the model is posed by.
struct Showing {
    id: Id,
    animation: Animation,
    /// How far it is, in seconds.
    at: f32,
    runs: bool,
    bar: Entity<SliderState>,
    _dragged: Subscription,
    _going_on: Task<()>,
}

impl Playback {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |playback, model, cx| {
            let known = &model.read(cx).known;
            let stays = playback.showing.as_ref().is_none_or(|showing| {
                known.mode() == Some(Mode::Edit)
                    && (known.shown.as_ref()).is_some_and(|shown| shown.id == showing.id)
                    && known.animations.contains(&showing.animation)
            });
            if !stays {
                playback.end(cx);
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            showing: None,
        }
    }

    /// Has the model stand again as it does in the scene.
    fn end(&mut self, cx: &mut Context<Self>) {
        if let Some(Showing { id, .. }) = self.showing.take() {
            let rest = Command::Pose {
                id,
                animation: None,
                seconds: 0.,
            };
            // The entity may be gone, or a game may run: then there is no pose to end.
            drop(self.model.read(cx).quietly(rest, None));
        }
        cx.notify();
    }

    /// Plays an animation, or holds it where it is.
    fn toggle(&mut self, animation: &Animation, cx: &mut Context<Self>) {
        if let Some(showing) = &mut self.showing
            && showing.animation == *animation
        {
            showing.runs = !showing.runs;
            return cx.notify();
        }
        let Some(id) = (self.model.read(cx).known.shown.as_ref()).map(|shown| shown.id) else {
            return;
        };
        let bar = cx.new(|_| SliderState::new().max(animation.seconds).step(0.));
        let dragged = cx.subscribe(&bar, |playback, _, event, cx| {
            if let (SliderEvent::Change(value), Some(showing)) = (event, &mut playback.showing) {
                (showing.at, showing.runs) = (value.end(), false);
                cx.notify();
            }
        });
        self.showing = Some(Showing {
            id,
            animation: animation.clone(),
            at: 0.,
            runs: true,
            bar,
            _dragged: dragged,
            _going_on: Self::go_on(cx),
        });
        cx.notify();
    }

    /// Asks for one pose after the other, each when the one before is there, so that a slow engine is not flooded.
    fn go_on(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |playback, cx| {
            let (mut last, mut asked) = (Instant::now(), None);
            loop {
                let passed = last.elapsed().as_secs_f32();
                last = Instant::now();
                let next = playback.update(cx, |playback, cx| {
                    let showing = playback.showing.as_mut()?;
                    if showing.runs {
                        // A single pose has no length to go round in.
                        let whole = showing.animation.seconds.max(f32::EPSILON);
                        showing.at = (showing.at + passed) % whole;
                        let at = showing.at;
                        showing.bar.update(cx, |bar, cx| bar.set_value(at, cx));
                        cx.notify();
                    }
                    let pose = Command::Pose {
                        id: showing.id,
                        animation: Some(showing.animation.name.clone()),
                        seconds: showing.at,
                    };
                    let is_new = asked != Some(showing.at);
                    asked = Some(showing.at);
                    Some(is_new.then(|| playback.model.read(cx).quietly(pose, None)))
                });
                match next {
                    Ok(Some(Some(posed))) => drop(posed.await),
                    Ok(Some(None)) => {}
                    Ok(None) | Err(_) => return,
                }
                cx.background_executor().timer(FRAME).await;
            }
        })
    }

    fn row(&self, animation: &Animation, editing: bool, cx: &Context<Self>) -> Div {
        let showing = self
            .showing
            .as_ref()
            .filter(|showing| showing.animation == *animation);
        let runs = showing.is_some_and(|showing| showing.runs);
        let quiet = Tone::Quiet.of(cx);
        let name = &animation.name;
        let button = |act: &str, image, tint: Hsla| {
            Button::new(SharedString::from(format!("{act}-{name}")))
                .icon(icon(image).size(SMALL_ICON).color(tint))
                .accessibility_label(format!("{act} {name}"))
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Small)
                .disabled(!editing)
        };
        let (toggled, seconds) = (animation.clone(), animation.seconds);
        let play = match runs {
            true => button("Hold", "pause", Tone::Accent.of(cx)),
            false => button("Play", "play", quiet),
        };
        let head = div()
            .flex()
            .items_center()
            .gap_1()
            .h(ROW)
            .child(play.on_click(cx.listener(move |playback, _, _, cx| {
                playback.toggle(&toggled, cx);
            })))
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(quiet)
                    .child(match showing {
                        Some(showing) => format!("{:.2} of {seconds:.2} s", showing.at),
                        None => format!("{seconds:.2} s"),
                    }),
            );
        div()
            .flex()
            .flex_col()
            .rounded(FIELD)
            .pr_2()
            .map(|this| match showing {
                None => this.child(head),
                Some(showing) => this
                    .bg(Tone::Accent.faint(cx))
                    .child(
                        head.child(
                            button("End", "x", quiet)
                                .on_click(cx.listener(|playback, _, _, cx| playback.end(cx))),
                        ),
                    )
                    .child(
                        (div().px_2().pb_1()).child(
                            Slider::new(&showing.bar)
                                .size(ControlSize::Small)
                                .accessibility_label(format!("Time in {name}")),
                        ),
                    ),
            })
    }
}

impl Render for Playback {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = &self.model.read(cx).known;
        let editing = known.mode() == Some(Mode::Edit);
        let rows = known.animations.iter();
        let rows = rows.map(|animation| self.row(animation, editing, cx));
        div()
            .flex()
            .flex_col()
            .text_sm()
            .children(rows.collect::<Vec<_>>())
    }
}
