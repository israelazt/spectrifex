//! Opens a file with FFmpeg and starts the threads of its session. Dropping the
//! session stops and joins them before anything of FFmpeg is freed.

use std::cell::OnceCell;
use std::path::Path;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use spectrifex_domain::log_warn;
use spectrifex_domain::media::{MediaInfo, MediaTime, PlaybackStats, QueueLimits, StreamKind};
use spectrifex_domain::ports::{MediaOpener, MediaSession, SessionEvent};
use spectrifex_domain::speed::Speed;
use spectrifex_domain::texts;
use spectrifex_domain::tracks::pick_audio;

use super::control::Control;
use super::demux::{Demuxer, Played};
use super::queue::PacketQueues;
use super::read_info::media_info;
use crate::ffmpeg::{init_logging, FormatCtx, Packet, Parameters};
use crate::gpu::Gpu;

/// How much of the file is read to find out what it has.
const PROBE_OPTIONS: [(&str, &str); 2] = [("probesize", "1000000"), ("analyzeduration", "1000000")];

#[derive(Default)]
pub struct FfmpegOpener {
    /// Made the first time something needs it: listing a file does not.
    gpu: OnceCell<Arc<Gpu>>,
}

impl FfmpegOpener {
    pub fn new() -> Self {
        init_logging();
        Self::default()
    }

    pub(super) fn gpu(&self) -> Result<Arc<Gpu>, String> {
        if let Some(gpu) = self.gpu.get() {
            return Ok(Arc::clone(gpu));
        }
        let gpu = Arc::new(Gpu::new()?);
        Ok(Arc::clone(self.gpu.get_or_init(|| gpu)))
    }
}

/// The number and the codec parameters of the video that gets played.
pub(super) fn video_parameters(input: &FormatCtx) -> Result<Option<(usize, Parameters)>, String> {
    let info = media_info(input);
    let Some(index) = played(&info)?.video else {
        return Ok(None);
    };
    let stream = *input.streams().get(index).ok_or("pista desconocida")?;
    // SAFETY: a stream of the open file.
    let parameters = unsafe { Parameters::copy_of((*stream).codecpar) }?;
    Ok(Some((index, parameters)))
}

impl MediaOpener for FfmpegOpener {
    fn open(&self, path: &Path) -> Result<Box<dyn MediaSession>, String> {
        FfmpegSession::open(path).map(|s| Box::new(s) as Box<dyn MediaSession>)
    }
}

/// The streams of a file that get played: its first video and the audio the
/// domain picks.
fn played(info: &MediaInfo) -> Result<Played, String> {
    let video = info
        .streams
        .iter()
        .find(|s| matches!(s.kind, StreamKind::Video(_)))
        .map(|s| s.index);
    let audio = pick_audio(&info.streams);
    if video.is_none() && audio.is_none() {
        return Err(texts::NO_TRACKS.into());
    }
    Ok(Played { video, audio })
}

pub(super) fn open_input(path: &Path) -> Result<FormatCtx, String> {
    if !path.is_file() {
        return Err(texts::MISSING_FILE.into());
    }
    FormatCtx::open(path.as_os_str(), &PROBE_OPTIONS).map_err(|error| {
        // The detail is for the log: the user reads a plain reason.
        log_warn!("the file did not open: {error}");
        texts::DAMAGED_FILE.into()
    })
}

struct FfmpegSession {
    info: MediaInfo,
    queues: Arc<PacketQueues<Packet>>,
    control: Arc<Control>,
    threads: Vec<JoinHandle<()>>,
}

impl FfmpegSession {
    fn open(path: &Path) -> Result<Self, String> {
        let input = open_input(path)?;
        let info = media_info(&input);
        let tracks = played(&info)?;
        let queues = Arc::new(PacketQueues::new(
            QueueLimits::default(),
            tracks.video.is_some(),
            tracks.audio.is_some(),
            Box::new(|| {}),
        ));
        let control = Arc::new(Control::new(Arc::new(|| {})));
        let mut session = Self {
            info,
            queues,
            control,
            threads: Vec::new(),
        };
        let demuxer = Demuxer::new(input, tracks);
        let (queues, control) = (Arc::clone(&session.queues), Arc::clone(&session.control));
        session.spawn("demux", move || demuxer.run(&queues, &control))?;
        Ok(session)
    }

    fn spawn(&mut self, name: &str, run: impl FnOnce() + Send + 'static) -> Result<(), String> {
        let thread = thread::Builder::new()
            .name(name.into())
            .spawn(run)
            .map_err(|e| format!("no se pudo crear el hilo {name}: {e}"))?;
        self.threads.push(thread);
        Ok(())
    }
}

impl Drop for FfmpegSession {
    fn drop(&mut self) {
        self.control.stop();
        self.queues.close();
        for thread in self.threads.drain(..) {
            if thread.join().is_err() {
                log_warn!("a thread of the session ended badly");
            }
        }
    }
}

impl MediaSession for FfmpegSession {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    // The decoders (4.3, 4.4) and the seek (4.5) give these their work.
    fn play(&mut self) {}
    fn pause(&mut self) {}
    fn seek(&mut self, _target: MediaTime, _exact: bool) {}
    fn set_volume(&mut self, _gain: f32, _muted: bool) {}
    fn set_speed(&mut self, _speed: Speed) {}
    fn step_frame(&mut self, _forward: bool) {}

    fn position(&self) -> MediaTime {
        MediaTime::ZERO
    }

    fn stats(&self) -> PlaybackStats {
        PlaybackStats::default()
    }

    fn drain_events(&mut self) -> Vec<SessionEvent> {
        Vec::new()
    }
}
