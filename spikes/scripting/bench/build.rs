//! Links the system's JavaScriptCore (the runtime package has no unversioned .so to link by name).
fn main() {
    println!("cargo:rustc-link-arg-bins=/usr/lib64/libjavascriptcoregtk-6.0.so.1");
}
