//! The thread that reads the file ahead, hands each packet to the queue of its
//! track and goes where a seek says.

use spectrifex_domain::log_warn;
use spectrifex_domain::media::MediaTime;
use spectrifex_ffmpeg_sys as ff;

use super::control::{Control, SeekRequest};
use super::queue::{Message, PacketQueues, Track};
use super::read_info::start_time;
use crate::ffmpeg::{error_text, FormatCtx, Packet, END_OF_FILE};

/// The streams of the file that are played, by their number in it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Played {
    pub video: Option<usize>,
    pub audio: Option<usize>,
}

impl Played {
    fn track(self, stream: usize) -> Option<Track> {
        if self.video == Some(stream) {
            Some(Track::Video)
        } else if self.audio == Some(stream) {
            Some(Track::Audio)
        } else {
            None
        }
    }
}

pub struct Demuxer {
    input: FormatCtx,
    played: Played,
    /// Where the file's times start.
    start: MediaTime,
    serial: u64,
    ended: bool,
}

impl Demuxer {
    pub fn new(input: FormatCtx, played: Played) -> Self {
        for (index, &stream) in input.streams().iter().enumerate() {
            if played.track(index).is_none() {
                // SAFETY: a stream of our open file, before anything reads it.
                unsafe { (*stream).discard = ff::AVDiscard_AVDISCARD_ALL };
            }
        }
        Self {
            start: start_time(&input),
            input,
            played,
            serial: 0,
            ended: false,
        }
    }

    /// Reads until told to stop.
    pub fn run(mut self, queues: &PacketQueues<Packet>, control: &Control) {
        while !control.stopping() {
            // Read first, so an interruption after it ends the waits below.
            let seen = queues.interruptions();
            let seek = control.seek();
            if seek.serial != self.serial {
                self.seek(seek);
            }
            if self.ended {
                queues.wait_for_interruption(seen);
            } else if queues.wait_for_room(seen) {
                self.read_one(queues);
            }
        }
    }

    /// Goes to the key frame at or before the target: an exact seek decodes
    /// from there. What is read from now on carries the new serial.
    fn seek(&mut self, request: SeekRequest) {
        self.serial = request.serial;
        self.ended = false;
        // With no stream named, FFmpeg counts in microseconds.
        let target = (request.target + self.start).as_micros();
        if self.seek_file(target, target) < 0 {
            // Nothing at or before it: the first place after will do.
            let ret = self.seek_file(target, i64::MAX);
            if ret < 0 {
                log_warn!("the seek failed: {}", error_text(ret));
            }
        }
    }

    fn seek_file(&mut self, target: i64, latest: i64) -> i32 {
        // SAFETY: our open file; no stream, bounds around the target.
        unsafe { ff::avformat_seek_file(self.input.as_ptr(), -1, i64::MIN, target, latest, 0) }
    }

    fn read_one(&mut self, queues: &PacketQueues<Packet>) {
        let packet = match Packet::new() {
            Ok(packet) => packet,
            Err(error) => {
                log_warn!("demux: {error}");
                return self.end(queues);
            }
        };
        // SAFETY: our open file and an empty packet of our own.
        let ret = unsafe { ff::av_read_frame(self.input.as_ptr(), packet.as_ptr()) };
        if ret < 0 {
            // A file cut short ends where it can no longer be read.
            if ret != END_OF_FILE {
                log_warn!("the file could not be read on: {}", error_text(ret));
            }
            return self.end(queues);
        }
        // SAFETY: the packet was just filled.
        let (stream, size) = unsafe {
            let raw = &*packet.as_ptr();
            (raw.stream_index, raw.size)
        };
        let track = usize::try_from(stream)
            .ok()
            .and_then(|s| self.played.track(s));
        if let Some(track) = track {
            let message = Message::Packet {
                serial: self.serial,
                size: usize::try_from(size).unwrap_or(0),
                packet,
            };
            queues.push(track, message);
        }
    }

    fn end(&mut self, queues: &PacketQueues<Packet>) {
        self.ended = true;
        for track in [Track::Video, Track::Audio] {
            queues.push(
                track,
                Message::End {
                    serial: self.serial,
                },
            );
        }
    }
}
