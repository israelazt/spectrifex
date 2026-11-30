//! What the probes share: FFmpeg errors and texts, and an open file.

use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr;

use spectrifex_ffmpeg_sys as ff;

/// An open file, closed when dropped.
pub struct Input(pub *mut ff::AVFormatContext);

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: the pointer came from avformat_open_input and is closed only here.
        unsafe { ff::avformat_close_input(&mut self.0) };
    }
}

impl Input {
    /// Opens a file and reads enough of it to know its streams.
    pub fn open(path: &str) -> Result<Self, String> {
        let url = CString::new(path).map_err(|_| "the path has a NUL byte".to_string())?;
        let mut context = ptr::null_mut();
        // SAFETY: `url` outlives the call; a null context asks FFmpeg to allocate one,
        // and on failure it leaves nothing to free.
        let ret = unsafe {
            ff::avformat_open_input(&mut context, url.as_ptr(), ptr::null(), ptr::null_mut())
        };
        check(ret, "avformat_open_input")?;
        let input = Self(context);
        // SAFETY: `input` holds an open context.
        let ret = unsafe { ff::avformat_find_stream_info(input.0, ptr::null_mut()) };
        check(ret, "avformat_find_stream_info")?;
        Ok(input)
    }

    /// The streams of the file.
    pub fn streams(&self) -> &[*mut ff::AVStream] {
        // SAFETY: after find_stream_info, `streams` holds `nb_streams` valid pointers
        // that live as long as the context.
        unsafe { std::slice::from_raw_parts((*self.0).streams, (*self.0).nb_streams as usize) }
    }
}

/// A string FFmpeg returned.
pub fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return "unknown".into();
    }
    // SAFETY: a non-null string from FFmpeg ends in NUL and is read at once.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

/// A negative FFmpeg result as an error that says what failed.
pub fn check(ret: c_int, what: &str) -> Result<(), String> {
    if ret >= 0 {
        return Ok(());
    }
    let mut buffer = [0 as c_char; ff::AV_ERROR_MAX_STRING_SIZE as usize];
    // SAFETY: the buffer is as long as the length passed; av_strerror always ends it.
    unsafe { ff::av_strerror(ret, buffer.as_mut_ptr(), buffer.len()) };
    Err(format!("{what} failed: {} ({ret})", text(buffer.as_ptr())))
}
