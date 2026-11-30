//! The video thread: packets in, frames for the screen out.

use std::sync::Arc;

use spectrifex_domain::log_warn;
use spectrifex_domain::media::MediaTime;
use spectrifex_domain::ports::SessionEvent;
use spectrifex_ffmpeg_sys as ff;

use super::control::{lock, Control};
use super::decoder::{Received, VideoDecoder};
use super::frame::{DecodedFrame, Timeline};
use super::queue::{BoundedQueue, Message, PacketQueues, Track};
use super::upload::Uploader;
use crate::ffmpeg::{Frame, Packet};
use crate::gpu::Gpu;

/// The decoded frames waiting for the screen.
pub const FRAMES_AHEAD: usize = 4;

pub enum FrameItem {
    Frame(DecodedFrame),
    /// No frame comes after this one until a seek.
    End {
        serial: u64,
    },
}

pub struct VideoThread {
    pub decoder: VideoDecoder,
    pub gpu: Arc<Gpu>,
    pub timeline: Timeline,
    pub frames: Arc<BoundedQueue<FrameItem>>,
    pub control: Arc<Control>,
}

/// Where the thread is within the stream of one seek.
#[derive(Default)]
struct Run {
    serial: u64,
    /// An exact seek is decoding up to here without showing.
    skip_until: Option<MediaTime>,
    /// The last frame skipped: shown if the file ends before the target.
    skipped: Option<(Frame, MediaTime)>,
    last_pts: MediaTime,
}

impl VideoThread {
    pub fn run(mut self, packets: &PacketQueues<Packet>) {
        let mut run = Run::default();
        let mut uploader = Uploader::default();
        while let Some(message) = packets.pop(Track::Video) {
            let serial = match &message {
                Message::Packet { serial, .. } | Message::End { serial } => *serial,
            };
            if serial != self.control.serial() {
                continue;
            }
            if serial != run.serial {
                run = self.start(serial);
            }
            let result = match message {
                Message::Packet { packet, .. } => {
                    self.decode(Some(&packet), &mut run, &mut uploader)
                }
                Message::End { .. } => self.finish(&mut run, &mut uploader),
            };
            if let Err(reason) = result {
                self.control.tell(SessionEvent::Failed(reason));
                return;
            }
        }
    }

    fn start(&mut self, serial: u64) -> Run {
        self.decoder.flush();
        let seek = self.control.seek();
        Run {
            serial,
            skip_until: (seek.serial == serial && seek.exact).then_some(seek.target),
            ..Run::default()
        }
    }

    /// Sends a packet (or the end) and takes everything that comes out. Only
    /// what cannot be shown at all is an error: a broken packet is skipped.
    fn decode(
        &mut self,
        packet: Option<&Packet>,
        run: &mut Run,
        uploader: &mut Uploader,
    ) -> Result<(), String> {
        if let Err(error) = self.decoder.send(packet) {
            log_warn!("video: a packet was skipped: {error}");
        }
        loop {
            match self.decoder.receive() {
                Ok(Received::Frame(frame)) => {
                    if !self.take(frame, run, uploader)? {
                        return Ok(());
                    }
                }
                Ok(Received::NeedsInput | Received::Drained) => return Ok(()),
                Err(error) => {
                    log_warn!("video: a frame was skipped: {error}");
                    return Ok(());
                }
            }
        }
    }

    /// `false` when a seek made what is being decoded useless.
    fn take(
        &mut self,
        frame: Frame,
        run: &mut Run,
        uploader: &mut Uploader,
    ) -> Result<bool, String> {
        // SAFETY: a decoded frame we own.
        let ticks = unsafe { (*frame.as_ptr()).best_effort_timestamp };
        let pts = self.timeline.media_time(ticks).unwrap_or(run.last_pts);
        run.last_pts = pts;
        if run.skip_until.is_some_and(|target| pts < target) {
            run.skipped = Some((frame, pts));
            return Ok(self.control.serial() == run.serial);
        }
        run.skip_until = None;
        run.skipped = None;
        self.queue(frame, pts, run.serial, uploader)
    }

    fn queue(
        &mut self,
        frame: Frame,
        pts: MediaTime,
        serial: u64,
        uploader: &mut Uploader,
    ) -> Result<bool, String> {
        let path = self.decoder.path_of(&frame);
        lock(&self.control.stats).decode_path = Some(path);
        let decoded = DecodedFrame::new(frame, pts, serial, &self.gpu, uploader)?;
        Ok(self.frames.push(FrameItem::Frame(decoded)))
    }

    fn finish(&mut self, run: &mut Run, uploader: &mut Uploader) -> Result<(), String> {
        self.decode(None, run, uploader)?;
        if let Some((frame, pts)) = run.skipped.take() {
            self.queue(frame, pts, run.serial, uploader)?;
        }
        self.frames.push(FrameItem::End { serial: run.serial });
        Ok(())
    }
}

/// # Safety
/// `stream` is a stream of an open file.
pub unsafe fn time_base(stream: *const ff::AVStream) -> (i32, i32) {
    // SAFETY: the caller's contract.
    let base = unsafe { (*stream).time_base };
    (base.num, base.den)
}
