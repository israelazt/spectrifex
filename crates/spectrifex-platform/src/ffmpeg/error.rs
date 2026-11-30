//! FFmpeg's results and strings.

use std::ffi::{c_char, c_int, CStr};

use spectrifex_ffmpeg_sys as ff;

/// `AVERROR_EOF`: a macro, so bindgen leaves it out.
pub const END_OF_FILE: c_int = -i32::from_le_bytes(*b"EOF ");
/// `AVERROR(EAGAIN)`.
pub const TRY_AGAIN: c_int = -11;

/// A string FFmpeg returned.
pub fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return "desconocido".into();
    }
    // SAFETY: a non-null string from FFmpeg ends in NUL and is read at once.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

/// What FFmpeg says about a negative result.
pub fn error_text(code: c_int) -> String {
    let mut buffer = [0 as c_char; ff::AV_ERROR_MAX_STRING_SIZE as usize];
    // SAFETY: the buffer is as long as the length passed; av_strerror ends it.
    unsafe { ff::av_strerror(code, buffer.as_mut_ptr(), buffer.len()) };
    text(buffer.as_ptr())
}

/// A negative result as an error that says what failed.
pub fn check(ret: c_int, what: &str) -> Result<c_int, String> {
    if ret >= 0 {
        return Ok(ret);
    }
    Err(format!("{what}: {} ({ret})", error_text(ret)))
}
