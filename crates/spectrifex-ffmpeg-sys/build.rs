//! Tells the linker where the FFmpeg import libraries are (`tools/get_ffmpeg.ps1`
//! puts them in `vendor/ffmpeg`). The program loads the DLLs next to it.

use std::path::Path;

fn main() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/ffmpeg/lib");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-search=native={}", lib.display());
    for name in ["avformat", "avcodec", "avutil", "swresample", "avfilter"] {
        println!("cargo:rustc-link-lib=dylib={name}");
    }
}
