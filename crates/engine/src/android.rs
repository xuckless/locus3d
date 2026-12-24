//! The way in on Android, where there is no command line. `tools/android.sh` builds the engine as a library and puts it into
//! an APK with the files of a project, whose scene is then played at once.

use std::ffi::{CString, c_int, c_void};
use std::path::Path;
use std::{env, fs, io, process};

use bevy::android::ANDROID_APP;
use bevy::android::android_activity::AndroidApp;
use bevy::android::android_activity::ndk_sys::ANativeActivity;
use bevy::asset::io::file::FileAssetReader;
use bevy::asset::io::{AssetSourceBuilder, AssetSourceId};
use bevy::prelude::*;
use bevy::render::settings::{InstanceFlags, WgpuFeatures, WgpuLimits, WgpuSettings};
use locus_protocol::Command;

use crate::execute::Inbox;
use crate::server::Server;
use crate::unpack::unpack;
use crate::{EnginePlugin, Screen};

/// The number of the engine itself among those that send commands.
const ENGINE: u64 = 0;

unsafe extern "C" {
    /// Of `android_activity`: starts the thread of `android_main`.
    fn ANativeActivity_onCreate(activity: *mut ANativeActivity, state: *mut c_void, size: usize);
    /// Ends the process and runs nothing more in it.
    fn _exit(status: c_int) -> !;
}

/// What the NativeActivity calls first, by its name in the APK's manifest.
///
/// # Safety
///
/// Only Android calls it, with an activity that it has just made.
#[unsafe(no_mangle)]
unsafe extern "C" fn locus_activity(
    activity: *mut ANativeActivity,
    state: *mut c_void,
    size: usize,
) {
    // SAFETY: both are as Android gave them, and the callbacks are there as long as the activity.
    unsafe {
        ANativeActivity_onCreate(activity, state, size);
        (*(*activity).callbacks).onDestroy = Some(end);
    }
}

/// Android ends an activity when it needs the memory, and when a theme changes, and may start it again in the same
/// process. There winit goes on as if nothing were, with Android waiting for it, and it can't begin twice. So the process
/// ends too, and the game starts afresh in the next.
unsafe extern "C" fn end(_: *mut ANativeActivity) {
    // SAFETY: it takes nothing and comes from every state.
    unsafe { _exit(0) }
}

/// Called on a thread of its own.
#[unsafe(no_mangle)]
fn android_main(android: AndroidApp) {
    let _ = ANDROID_APP.set(android.clone());
    if let Err(error) = run(&android) {
        // What is printed goes to Android's log.
        eprintln!("the engine can't start: {error}");
    }
    process::exit(0);
}

fn run(android: &AndroidApp) -> io::Result<()> {
    let files = (android.internal_data_path())
        .ok_or_else(|| io::Error::other("Android gives it no directory"))?;
    let project = files.join("project");
    let assets = android.asset_manager();
    let scene = unpack(&project, |name| {
        let asset = CString::new(name).ok().and_then(|name| assets.open(&name));
        asset.ok_or_else(|| io::Error::other(format!("the APK has no {name}")))
    })?;
    // Elsewhere the engine is started in the project's directory.
    env::set_current_dir(&project)?;

    let mut app = App::new();
    app.add_plugins(EnginePlugin {
        screen: Screen::Window,
    });
    let inbox = app.world().resource::<Inbox>().clone();
    for command in [Command::Open { path: scene.into() }, Command::Play {}] {
        inbox.push(
            ENGINE,
            command,
            None,
            Box::new(|answer| {
                if let Err(error) = answer {
                    error!("the game was not started: {error}");
                }
            }),
        );
    }
    // Only the app itself can get there, and `adb shell run-as` if it may be debugged.
    let socket = files.join("engine.sock");
    let _ = fs::remove_file(&socket);
    app.insert_resource(Server::open(&socket, inbox)?);
    app.run();
    Ok(())
}

/// Bevy would read assets out of the APK, but they are unpacked. Before its `AssetPlugin`.
pub fn read_unpacked(app: &mut App, project: &Path) {
    let assets = project.join("assets");
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || Box::new(FileAssetReader::new(&assets))),
    );
}

/// Of what the GPU can do, only what most phones can. So an emulator, whose GPU is that of a desktop, draws in the same way.
pub fn modest(settings: WgpuSettings) -> WgpuSettings {
    let used = WgpuFeatures::TEXTURE_COMPRESSION_ASTC
        | WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        | WgpuFeatures::INDIRECT_FIRST_INSTANCE
        | WgpuFeatures::DEPTH_CLIP_CONTROL
        | WgpuFeatures::FLOAT32_FILTERABLE
        | WgpuFeatures::RG11B10UFLOAT_RENDERABLE;
    WgpuSettings {
        disabled_features: Some(!used),
        constrained_limits: Some(WgpuLimits::default()),
        // Not even names for what is on the GPU: the emulator's driver crashes on them.
        instance_flags: InstanceFlags::empty(),
        ..settings
    }
}
