//! An open file being played: its threads and what they share. The parts that
//! only decide are plain code; the ones that call FFmpeg or Windows are
//! `#[cfg(windows)]`.

// The decoders and the seek take the rest of the queues over in the next tasks.
#![allow(dead_code)]

mod clock;
mod info;
mod queue;
mod samples;

mod nv12;

#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod audio_decoder;
#[cfg(windows)]
mod bench;
#[cfg(windows)]
mod control;
#[cfg(windows)]
mod decoder;
#[cfg(windows)]
mod demux;
#[cfg(all(test, windows))]
mod first_frame;
#[cfg(windows)]
mod frame;
#[cfg(windows)]
mod live;
#[cfg(windows)]
mod open;
#[cfg(windows)]
mod read_info;
#[cfg(windows)]
mod upload;
#[cfg(windows)]
mod video;

#[cfg(windows)]
pub use control::{lock, Waker};
#[cfg(all(test, windows))]
pub use first_frame::first_frame;
#[cfg(windows)]
pub use frame::DecodedFrame;
#[cfg(windows)]
pub use live::{Screen, Shared};
#[cfg(windows)]
pub use open::FfmpegOpener;
#[cfg(windows)]
pub use video::FrameItem;
