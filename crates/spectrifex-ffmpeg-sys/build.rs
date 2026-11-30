//! Tells the linker where the FFmpeg import libraries are (`tools/get_ffmpeg.ps1`
//! puts them in `vendor/ffmpeg`). The program loads the DLLs next to it; what
//! cargo runs (tests, `cargo run`) finds a copy of them under `target`.

use std::env;
use std::fs;
use std::path::Path;

/// Cargo adds to the search path of what it runs only the library folders that
/// are under `target`: the DLLs are copied there.
fn copy_dlls(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        println!("cargo:warning=no FFmpeg DLLs: run tools/get_ffmpeg.ps1");
        return;
    };
    fs::create_dir_all(to).expect("cannot create the folder for the DLLs");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "dll") {
            fs::copy(&path, to.join(entry.file_name())).expect("cannot copy a DLL");
        }
    }
    println!("cargo:rustc-link-search=native={}", to.display());
}

fn main() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/ffmpeg/lib");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-search=native={}", lib.display());
    for name in ["avformat", "avcodec", "avutil", "swresample", "avfilter"] {
        println!("cargo:rustc-link-lib=dylib={name}");
    }
    let dlls = Path::new(&env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("dlls");
    copy_dlls(&lib.with_file_name("bin"), &dlls);
}
