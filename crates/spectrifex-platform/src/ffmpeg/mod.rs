//! FFmpeg made safe to hold: every object it allocates has one owner that frees
//! it, and its errors and warnings are text. Only this crate calls FFmpeg.

// The decoders and the demuxer take these over in the tasks that follow.
#![allow(dead_code, unused_imports)]

pub mod time;

#[cfg(windows)]
mod error;
#[cfg(windows)]
mod handles;
#[cfg(windows)]
mod logging;

#[cfg(windows)]
pub use error::{check, error_text, text, END_OF_FILE, TRY_AGAIN};
#[cfg(windows)]
pub use handles::{BufferRef, CodecCtx, FilterGraph, FormatCtx, Frame, Packet, Parameters, SwrCtx};
#[cfg(windows)]
pub use logging::init_logging;
