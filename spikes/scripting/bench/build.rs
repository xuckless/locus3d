//! Links the system's JavaScriptCore (the runtime package has no unversioned .so to link by name),
//! but only into binaries that use it, so the `size` examples stay honest.
fn main() {
    println!("cargo:rustc-link-arg=-Wl,--as-needed");
    println!("cargo:rustc-link-arg=/usr/lib64/libjavascriptcoregtk-6.0.so.1");
}
