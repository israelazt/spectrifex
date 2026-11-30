//! Probe: opens a file with FFmpeg and lists its streams. It only reads.
//!
//! `cargo build -p spectrifex-platform --example probe_open`, then
//! `powershell -File tools/run_with_ffmpeg.ps1 target/debug/examples/probe_open.exe <file>`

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
    use std::ffi::{c_char, c_int, CStr, CString};
    use std::ptr;

    use spectrifex_ffmpeg_sys as ff;

    /// An open file, closed when dropped.
    struct Input(*mut ff::AVFormatContext);

    impl Drop for Input {
        fn drop(&mut self) {
            // SAFETY: the pointer came from avformat_open_input and is closed only here.
            unsafe { ff::avformat_close_input(&mut self.0) };
        }
    }

    pub fn run(path: &str) -> Result<(), String> {
        let input = open(path)?;
        // SAFETY: `input` holds an open context.
        let ret = unsafe { ff::avformat_find_stream_info(input.0, ptr::null_mut()) };
        check(ret, "avformat_find_stream_info")?;
        // SAFETY: av_version_info returns a static string.
        println!("FFmpeg {}", text(unsafe { ff::av_version_info() }));
        // SAFETY: after find_stream_info, `streams` holds `nb_streams` valid pointers
        // that live as long as the context.
        let streams = unsafe {
            std::slice::from_raw_parts((*input.0).streams, (*input.0).nb_streams as usize)
        };
        if streams.is_empty() {
            return Err("the file has no streams".into());
        }
        for &stream in streams {
            // SAFETY: a stream of the open context, with its parameters filled in.
            println!("{}", unsafe { describe(&*stream) });
        }
        Ok(())
    }

    fn open(path: &str) -> Result<Input, String> {
        let url = CString::new(path).map_err(|_| "the path has a NUL byte".to_string())?;
        let mut context = ptr::null_mut();
        // SAFETY: `url` outlives the call; a null context asks FFmpeg to allocate one,
        // and on failure it leaves nothing to free.
        let ret = unsafe {
            ff::avformat_open_input(&mut context, url.as_ptr(), ptr::null(), ptr::null_mut())
        };
        check(ret, "avformat_open_input")?;
        Ok(Input(context))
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

    fn text(pointer: *const c_char) -> String {
        if pointer.is_null() {
            return "unknown".into();
        }
        // SAFETY: a non-null string from FFmpeg ends in NUL and is read at once.
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned()
    }

    fn check(ret: c_int, what: &str) -> Result<(), String> {
        if ret >= 0 {
            return Ok(());
        }
        let mut buffer = [0 as c_char; ff::AV_ERROR_MAX_STRING_SIZE as usize];
        // SAFETY: the buffer is as long as the length passed; av_strerror always ends it.
        unsafe { ff::av_strerror(ret, buffer.as_mut_ptr(), buffer.len()) };
        Err(format!("{what} failed: {} ({ret})", text(buffer.as_ptr())))
    }
}
