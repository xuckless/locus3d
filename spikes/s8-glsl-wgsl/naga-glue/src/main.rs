// Native probe: translate one GLSL file with naga, print WGSL or the error. Used for fast iteration only.
use naga::front::glsl::{Frontend, Options};
use naga::ShaderStage;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let stage = if a[1] == "vert" { ShaderStage::Vertex } else { ShaderStage::Fragment };
    let src = std::fs::read_to_string(&a[2]).unwrap();
    let mut f = Frontend::default();
    match f.parse(&Options::from(stage), &src) {
        Ok(m) => {
            let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m);
            match info {
                Ok(info) => println!("{}", naga::back::wgsl::write_string(&m, &info, naga::back::wgsl::WriterFlags::empty()).unwrap()),
                Err(e) => println!("VALIDATION ERR: {e:?}"),
            }
        }
        Err(e) => println!("PARSE ERR: {e:?}"),
    }
}
