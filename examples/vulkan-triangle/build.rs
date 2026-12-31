//! Compiles the WGSL shader to SPIR-V, so no external shader compiler is needed.

use naga::{back::spv, front::wgsl, valid};

fn main() {
    println!("cargo:rerun-if-changed=src/triangle.wgsl");
    let source = std::fs::read_to_string("src/triangle.wgsl").unwrap();
    let module = wgsl::parse_str(&source).expect("shader syntax");
    let info = valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::PUSH_CONSTANT)
        .validate(&module)
        .expect("invalid shader");
    let options = spv::Options { lang_version: (1, 0), ..Default::default() };
    let words = spv::write_vec(&module, &info, &options, None).expect("SPIR-V");
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("triangle.spv"), bytes).unwrap();
}
