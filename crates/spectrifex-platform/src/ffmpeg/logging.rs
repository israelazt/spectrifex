//! FFmpeg's own warnings, sent to the log of the program.

use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

use spectrifex_domain::log_warn;
use spectrifex_ffmpeg_sys as ff;

use super::text;

/// A broken file can warn thousands of times a second: this many get written.
const LINES_PER_SECOND: u64 = 5;

/// Sends FFmpeg's warnings to the log. Safe to call many times.
pub fn init_logging() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: the callback is safe from any thread and lives for ever.
        unsafe {
            ff::av_log_set_level(ff::AV_LOG_WARNING as c_int);
            ff::av_log_set_callback(Some(forward));
        }
    });
}

/// Whether one more line fits in this second.
fn within_budget(second: u64) -> bool {
    // The second in the high bits and the lines written in it in the low ones.
    static USED: AtomicU64 = AtomicU64::new(0);
    let used = USED.load(Ordering::Relaxed);
    let (last, lines) = (used >> 16, used & 0xffff);
    let lines = if last == second { lines } else { 0 };
    if lines >= LINES_PER_SECOND {
        return false;
    }
    USED.store((second << 16) | (lines + 1), Ordering::Relaxed);
    true
}

unsafe extern "C" fn forward(
    source: *mut c_void,
    level: c_int,
    format: *const c_char,
    arguments: ff::va_list,
) {
    if level > ff::AV_LOG_WARNING as c_int {
        return;
    }
    let second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if !within_budget(second) {
        return;
    }
    let mut line = [0 as c_char; 1024];
    let mut prefix: c_int = 1;
    // SAFETY: the arguments are the ones FFmpeg gave for this format, used once;
    // the buffer is as long as the length passed and the result ends in NUL.
    unsafe {
        ff::av_log_format_line2(
            source,
            level,
            format,
            arguments,
            line.as_mut_ptr(),
            line.len() as c_int,
            &mut prefix,
        );
    }
    log_warn!("ffmpeg: {}", text(line.as_ptr()).trim_end());
}
