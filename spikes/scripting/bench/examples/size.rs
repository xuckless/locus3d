//! Built only to weigh it: one tick on every engine whose feature is on. See "Size" in the README.
use js_bench::{Js, world};

fn main() {
    let engines: Vec<Box<dyn Js>> = vec![
        #[cfg(feature = "lumen")]
        Box::new(js_bench::lumen_engine::Lumen::new(
            lumen::bytecode::Tier::Jit,
        )),
        #[cfg(feature = "quickjs")]
        Box::new(js_bench::quickjs::QuickJs::create()),
        #[cfg(feature = "v8")]
        Box::new(js_bench::v8_engine::V8::new("")),
    ];
    for mut js in engines {
        js.eval(
            "function tick() { const all = query(); writeTransforms(all, readTransforms(all)); }",
        );
        js.call("tick", 1.0);
    }
    println!("{}", world::checksum());
}
