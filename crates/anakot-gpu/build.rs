use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let shaders_dir = manifest_dir.join("shaders");

    for shader in [
        "ui_sdf.slang",
        "compositor.slang",
        "waveform.slang",
        "modifiers.slang",
        "background.slang",
    ] {
        let path = shaders_dir.join(shader);
        if let Err(err) = anakot_slang_build::compile_slang_to_wgsl(&path, &out_dir) {
            panic!("Failed to compile Slang shader {}: {err}", path.display());
        }
    }
}
