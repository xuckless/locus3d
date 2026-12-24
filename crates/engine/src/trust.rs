//! Whether the project may build and start things (`locus_project::trust`). Who opens one that came from elsewhere to look
//! at it must not run its code by that: cargo runs what a Rust script brings along as soon as it compiles it.

use bevy::prelude::*;
use locus_project::trust::{self, Trusted};

use crate::execute;
use crate::instance::{Stamp, stamp};
use crate::script::{self, Project};

pub use locus_project::trust::REFUSED;

#[derive(Resource, Default, PartialEq)]
pub enum Trust {
    /// Also for a finished game, and wherever the engine is a part of another program.
    #[default]
    Given,
    /// Until a person allows it. With the list as it was read last.
    Awaited(Stamp),
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Trust>()
        .add_systems(PreUpdate, look.before(execute::work));
}

/// For the engine as a program of its own, which is started in whatever directory.
pub fn await_it(app: &mut App) {
    let Project(project) = app.world().resource();
    if !Trusted::own().has(project) {
        warn!("{REFUSED}");
        app.insert_resource(Trust::Awaited(None));
    }
}

pub fn is_given(world: &World) -> bool {
    *world.resource::<Trust>() == Trust::Given
}

/// Goes on with all of it as soon as it is allowed.
fn look(world: &mut World) {
    let Trust::Awaited(seen) = *world.resource::<Trust>() else {
        return;
    };
    let list = Trusted::own();
    let directory = list.file().parent().expect("a file in a directory");
    let now = stamp(directory, trust::FILE);
    if now == seen {
        return;
    }
    let is_given = list.has(&world.resource::<Project>().0);
    world.insert_resource(match is_given {
        true => Trust::Given,
        false => Trust::Awaited(now),
    });
    if is_given {
        script::build_anew(world);
    }
}
