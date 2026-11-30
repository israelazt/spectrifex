//! The first frame of a file's video, for the test of the colours.

use std::path::Path;
use std::sync::Arc;

use spectrifex_domain::media::MediaInfo;

use super::live::FfmpegSession;
use super::open::Opened;
use super::video::FrameItem;
use crate::gpu::Gpu;

pub fn first_frame(
    path: &Path,
    gpu: &Arc<Gpu>,
) -> Result<(super::frame::DecodedFrame, MediaInfo), String> {
    let opened = Opened::new(path)?;
    let info = opened.info.clone();
    let session = FfmpegSession::start(opened, Some(Arc::clone(gpu)), Arc::new(|| {}))?;
    for _ in 0..10_000 {
        match session.shared.frames.pop() {
            // The frame keeps its own surface alive after the session goes.
            Some(FrameItem::Frame(frame)) => return Ok((frame, info)),
            Some(FrameItem::End { .. }) => break,
            None => std::thread::sleep(std::time::Duration::from_millis(1)),
        }
    }
    Err("no frame came".into())
}
