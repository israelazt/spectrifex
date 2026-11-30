//! An open file being played: its threads and what they share. The parts that
//! only decide are plain code; the ones that call FFmpeg or Windows are
//! `#[cfg(windows)]`.

// The decoders and the seek take the rest of the queues over in the next tasks.
#![allow(dead_code)]

mod info;
mod queue;

#[cfg(windows)]
mod control;
#[cfg(windows)]
mod demux;
#[cfg(windows)]
mod open;
#[cfg(windows)]
mod read_info;

#[cfg(windows)]
pub use open::FfmpegOpener;
