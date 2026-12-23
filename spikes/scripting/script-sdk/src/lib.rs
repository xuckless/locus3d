//! What a Rust script links against: the WIT bindings, and `script!` to export its tick.

/// In its own module because the generated export macro also lands in the crate root.
pub mod bindings {
    wit_bindgen::generate!({
        path: "../wit",
        world: "script",
        pub_export_macro: true,
        export_macro_name: "export_script",
    });
}

pub use bindings::locus::script::{ecs, logging};

/// Exports `$tick: fn(f32)` as the script. A panic is logged with its message before it traps,
/// because the trap itself only carries a backtrace.
#[macro_export]
macro_rules! script {
    ($tick:path) => {
        struct Exported;
        impl $crate::bindings::Guest for Exported {
            fn tick(dt: f32) {
                std::panic::set_hook(Box::new(|panic| {
                    $crate::logging::log($crate::logging::Level::Error, &panic.to_string());
                }));
                $tick(dt)
            }
        }
        $crate::bindings::export_script!(Exported with_types_in $crate::bindings);
    };
}
