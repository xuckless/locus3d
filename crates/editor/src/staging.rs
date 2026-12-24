//! What floats over the view for staging: the steps of the gizmo, the poses to take, and the camera that is looked through,
//! with the edges and the thirds of its picture.

use std::path::Path;

use locus_protocol::{Command, PoseFrom, Steps, Through};
use parallax::{
    gpui::{Size, black, relative, white},
    icons::icon,
    prelude::*,
    widgets::{ControlSize, DropdownMenu, MenuItem, Tooltip},
};

use crate::{
    actions::{Act, Do},
    files::Kind,
    known::label,
    look::{ICON, Tone},
    model::Model,
    viewport::{slip, switch},
};

/// The steps on offer, by the field that they are of, 0 for none.
type Offer = (
    &'static str,
    &'static str,
    fn(&mut Steps) -> &mut f32,
    &'static [f32],
);
const STEPS: [Offer; 3] = [
    (
        "Move",
        " m",
        |steps| &mut steps.metres,
        &[0., 0.1, 0.25, 0.5, 1., 2.],
    ),
    (
        "Turn",
        "°",
        |steps| &mut steps.degrees,
        &[0., 5., 15., 45., 90.],
    ),
    ("Scale", "", |steps| &mut steps.scale, &[0., 0.1, 0.25, 0.5]),
];

/// Pictures by their width to their height, as cinemas, screens and phones have them.
const RATIOS: [(&str, Option<f32>); 6] = [
    ("As the View", None),
    ("16:9", Some(16. / 9.)),
    ("2.39:1", Some(2.39)),
    ("4:3", Some(4. / 3.)),
    ("1:1", Some(1.)),
    ("9:16", Some(9. / 16.)),
];

fn asks(model: &Entity<Model>, command: Command) -> impl Fn(&mut Window, &mut App) + 'static {
    let model = model.clone();
    move |_, cx| {
        let command = command.clone();
        model.update(cx, |model, cx| model.tell(command, cx));
    }
}

/// A button that opens a menu, on a slip.
fn menu(
    name: &'static str,
    image: &'static str,
    on: bool,
    text: Option<String>,
    items: Vec<MenuItem>,
    cx: &App,
) -> DropdownMenu {
    let button = switch(name, Some(image), on, cx);
    let button = match text {
        Some(text) => button.label(text),
        None => button,
    };
    DropdownMenu::new(SharedString::from(format!("{name}-menu")))
        .trigger(button)
        .items(items)
}

/// Beside the tools: in which steps the gizmo goes.
pub fn steps(model: &Entity<Model>, cx: &App) -> Option<DropdownMenu> {
    let steps = model.read(cx).known.status.as_ref()?.steps;
    let groups = STEPS.map(|(name, unit, field, sizes)| {
        let items = sizes.iter().map(|size| {
            let mut new = steps;
            *field(&mut new) = *size;
            let title = match *size {
                0. => "Free".to_string(),
                size => format!("{size}{unit}"),
            };
            MenuItem::radio(title, new == steps)
                .on_select(asks(model, Command::UseSteps { steps: new }))
        });
        MenuItem::submenu(name, items.collect::<Vec<_>>())
    });
    let sockets = Steps {
        sockets: !steps.sockets,
        ..steps
    };
    let sockets = MenuItem::checkbox("Sockets Jump Together", steps.sockets)
        .on_select(asks(model, Command::UseSteps { steps: sockets }));
    let items = groups.into_iter().chain([MenuItem::separator(), sockets]);
    let is_on = steps.metres.max(steps.degrees).max(steps.scale) > 0.;
    Some(menu("Steps", "magnet", is_on, None, items.collect(), cx))
}

/// While the tool is the one for joints: the poses of the project, for the model that is chosen.
pub fn poses(model: &Entity<Model>, home: &FocusHandle, cx: &App) -> impl IntoElement + use<> {
    let known = &model.read(cx).known;
    let Some(id) = known.posed() else {
        return slip(cx)
            .px_2p5()
            .child("Choose a model, then drag one of its joints");
    };
    let files = model.read(cx).files.files.iter();
    let poses: Vec<_> = files.filter(|file| file.kind == Kind::Pose).collect();
    let take = |mirrored: bool| {
        poses.iter().map(move |file| {
            let command = Command::UsePose {
                id,
                from: PoseFrom::File(file.path.to_string_lossy().into_owned()),
                mirrored,
                amount: 1.,
            };
            MenuItem::new(file.title().0).on_select(asks(model, command))
        })
    };
    let rest = Command::UsePose {
        id,
        from: PoseFrom::Rest,
        mirrored: false,
        amount: 1.,
    };
    let rest = MenuItem::new("As in Its File").on_select(asks(model, rest));
    let mut items = vec![rest, MenuItem::separator()];
    items.extend(take(false));
    if !poses.is_empty() {
        let mirrored = take(true).collect::<Vec<_>>();
        items.extend([
            MenuItem::separator(),
            MenuItem::submenu("In a Mirror", mirrored),
        ]);
    }
    let home = home.clone();
    let mut acts = vec![Act::SavePose];
    acts.extend(known.swings().map(|_| Act::Swing));
    let buttons = acts.into_iter().map(|act| {
        let (row, home) = (act.row(), home.clone());
        let button = switch(row.title, Some(row.icon), act.is_on(known), cx)
            .on_click(move |_, window, cx| home.dispatch_action(&Do(act), window, cx));
        Tooltip::new(format!("{act:?}-tip"), row.title).trigger(button)
    });
    let buttons: Vec<_> = buttons.collect();
    let take = menu("Take a Pose", "bone", false, Some("Pose".into()), items, cx);
    slip(cx).gap_0p5().child(take).children(buttons)
}

/// While the view looks through a camera: which one, the form of its picture, and the way out.
pub fn seat(model: &Entity<Model>, cx: &App) -> Option<impl IntoElement + use<>> {
    let known = &model.read(cx).known;
    let Through { id, ratio } = known.status.as_ref()?.through?;
    let camera = known.entities.iter().find(|entity| entity.id == id)?;
    let items = RATIOS.map(|(name, new)| {
        let command = Command::UseCamera {
            id: Some(id),
            ratio: new,
        };
        MenuItem::radio(name, new == ratio).on_select(asks(model, command))
    });
    let name = RATIOS.iter().find(|(_, known)| *known == ratio);
    let name = name.map_or_else(
        || format!("{:.2}:1", ratio.unwrap_or_default()),
        |(name, _)| (*name).into(),
    );
    let leave = asks(
        model,
        Command::UseCamera {
            id: None,
            ratio: None,
        },
    );
    Some(
        slip(cx)
            .gap_1()
            .pl_2p5()
            .child(icon("video").size(ICON).color(Tone::Camera.of(cx)))
            .child(format!("Through {}", label(camera)))
            .child(menu(
                "Form of the Picture",
                "ratio",
                false,
                Some(name),
                items.into(),
                cx,
            ))
            .child(
                Button::new("leave-camera")
                    .label("Leave")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Small)
                    .on_click(move |_, window, cx| leave(window, cx)),
            ),
    )
}

/// The picture's place in a view, from its middle: what part of the width and of the height it takes.
fn picture(ratio: Option<f32>, view: f32) -> (f32, f32) {
    let ratio = ratio.unwrap_or(view) / view;
    (ratio.min(1.), (1. / ratio).min(1.))
}

/// Over the view: dark beside the picture of the camera that is looked through, and its thirds.
pub fn guides(model: &Entity<Model>, view: Size<Pixels>, cx: &App) -> Option<Div> {
    let ratio = model.read(cx).known.status.as_ref()?.through?.ratio;
    let (wide, high) = picture(ratio, view.width / view.height);
    let (side, above) = (relative((1. - wide) / 2.), relative((1. - high) / 2.));
    let shade = || div().absolute().bg(black().opacity(0.45));
    let line = || div().absolute().bg(white().opacity(0.22));
    let shades = [
        shade().left_0().top_0().bottom_0().w(side),
        shade().right_0().top_0().bottom_0().w(side),
        shade().left_0().right_0().top_0().h(above),
        shade().left_0().right_0().bottom_0().h(above),
    ];
    let thirds = [1. / 3., 2. / 3.].into_iter().flat_map(|third| {
        [
            line().left(relative(third)).top_0().bottom_0().w_px(),
            line().top(relative(third)).left_0().right_0().h_px(),
        ]
    });
    let inside = div()
        .absolute()
        .left(side)
        .right(side)
        .top(above)
        .bottom(above)
        .border_1()
        .border_color(white().opacity(0.5))
        .children(thirds);
    Some(div().absolute().inset_0().children(shades).child(inside))
}

/// The path of a file that a person chose, from the project's directory, with the ending that its kind has.
pub fn within(project: &Path, chosen: &Path, ending: &str) -> Result<String, String> {
    let inside = chosen.strip_prefix(project);
    let inside = inside.map_err(|_| "Choose a place inside of the project.")?;
    let name = inside.to_string_lossy();
    Ok(match name.ends_with(ending) {
        true => name.into_owned(),
        // Without the ends that a dialog may have given it.
        false => {
            let name = name.trim_end_matches(".json").trim_end_matches(".pose");
            format!("{name}{ending}")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_all_in_the_view() {
        let rows = [
            (None, 1.5, (1., 1.)),
            (Some(3.), 1.5, (1., 0.5)),
            (Some(1.), 2., (0.5, 1.)),
        ];
        for (ratio, view, expected) in rows {
            assert_eq!(picture(ratio, view), expected);
        }
    }

    #[test]
    fn a_chosen_file_gets_its_ending() {
        let rows = [
            ("/p/poses/wave", ".pose.json", Some("poses/wave.pose.json")),
            (
                "/p/poses/wave.json",
                ".pose.json",
                Some("poses/wave.pose.json"),
            ),
            ("/p/a.pose.json", ".pose.json", Some("a.pose.json")),
            ("/p/scenes/house", ".bsn", Some("scenes/house.bsn")),
            ("/q/house.bsn", ".bsn", None),
        ];
        for (chosen, ending, expected) in rows {
            let found = within(Path::new("/p"), Path::new(chosen), ending);
            assert_eq!(found.ok().as_deref(), expected);
        }
    }
}
