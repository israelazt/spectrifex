//! Probe: opens a file with FFmpeg and lists its streams. It only reads.
//!
//! `cargo build -p spectrifex-platform --example probe_open`, then
//! `powershell -File tools/run_with_ffmpeg.ps1 target/debug/examples/probe_open.exe <file>`

#[cfg(windows)]
mod common;

#[cfg(windows)]
fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: probe_open <file>");
        std::process::exit(2);
    };
    if let Err(error) = probe::run(&path) {
        eprintln!("{path}: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod probe {
    use spectrifex_ffmpeg_sys as ff;

    use crate::common::{text, Input};

    pub fn run(path: &str) -> Result<(), String> {
        let input = Input::open(path)?;
        // SAFETY: av_version_info returns a static string.
        println!("FFmpeg {}", text(unsafe { ff::av_version_info() }));
        if input.streams().is_empty() {
            return Err("the file has no streams".into());
        }
        for &stream in input.streams() {
            // SAFETY: a stream of the open context, with its parameters filled in.
            println!("{}", unsafe { describe(&*stream) });
        }
        Ok(())
    }

    /// One line for a stream.
    ///
    /// # Safety
    /// `stream.codecpar` must point to the parameters of an open context.
    unsafe fn describe(stream: &ff::AVStream) -> String {
        // SAFETY: the caller's contract.
        let par = unsafe { &*stream.codecpar };
        // SAFETY: both functions return static strings (or null).
        let (kind, codec) = unsafe {
            (
                text(ff::av_get_media_type_string(par.codec_type)),
                text(ff::avcodec_get_name(par.codec_id)),
            )
        };
        let head = format!("#{} {kind} {codec}", stream.index);
        match par.codec_type {
            ff::AVMediaType_AVMEDIA_TYPE_VIDEO => {
                let rate = stream.avg_frame_rate;
                let fps = f64::from(rate.num) / f64::from(rate.den.max(1));
                format!("{head} {}x{} {fps:.3} fps", par.width, par.height)
            }
            ff::AVMediaType_AVMEDIA_TYPE_AUDIO => format!(
                "{head} {} channels {} Hz",
                par.ch_layout.nb_channels, par.sample_rate
            ),
            _ => head,
        }
    }
}
