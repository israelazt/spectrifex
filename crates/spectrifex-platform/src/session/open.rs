//! Opens a file with FFmpeg: what it has, and what its threads need to start.

use std::cell::OnceCell;
use std::path::Path;
use std::sync::Arc;

use spectrifex_domain::log_warn;
use spectrifex_domain::media::{MediaInfo, StreamKind};
use spectrifex_domain::ports::{MediaOpener, MediaSession};
use spectrifex_domain::texts;
use spectrifex_domain::tracks::pick_audio;

use super::control::Waker;
use super::demux::Played;
use super::frame::Timeline;
use super::live::{FfmpegSession, Screen};
use super::read_info::{media_info, start_time};
use crate::ffmpeg::{init_logging, FormatCtx, Parameters};
use crate::gpu::Gpu;

/// How much of the file is read to find out what it has.
const PROBE_OPTIONS: [(&str, &str); 2] = [("probesize", "1000000"), ("analyzeduration", "1000000")];

pub struct FfmpegOpener {
    /// Made the first time something needs it.
    gpu: OnceCell<Arc<Gpu>>,
    /// Rung when a session has news.
    waker: Waker,
    /// Where the video is shown; the console has none.
    screen: Option<Arc<dyn Screen>>,
}

impl Default for FfmpegOpener {
    fn default() -> Self {
        Self::new()
    }
}

impl FfmpegOpener {
    /// For the console: nobody has to be woken.
    pub fn new() -> Self {
        Self::with_waker(Arc::new(|| {}))
    }

    /// For a window, whose thread sleeps until `waker` is called (from any
    /// thread) or something happens to it.
    pub fn with_waker(waker: Arc<dyn Fn() + Send + Sync>) -> Self {
        init_logging();
        Self {
            gpu: OnceCell::new(),
            waker,
            screen: None,
        }
    }

    /// For the window whose screen draws with `gpu`.
    pub fn on_screen(gpu: Arc<Gpu>, screen: Arc<dyn Screen>, waker: Waker) -> Self {
        let mut opener = Self::with_waker(waker);
        opener.gpu = OnceCell::from(gpu);
        opener.screen = Some(screen);
        opener
    }

    pub(super) fn gpu(&self) -> Result<Arc<Gpu>, String> {
        if let Some(gpu) = self.gpu.get() {
            return Ok(Arc::clone(gpu));
        }
        let gpu = Arc::new(Gpu::new()?);
        Ok(Arc::clone(self.gpu.get_or_init(|| gpu)))
    }
}

impl MediaOpener for FfmpegOpener {
    fn open(&self, path: &Path) -> Result<Box<dyn MediaSession>, String> {
        let opened = Opened::new(path)?;
        let gpu = match opened.played.video {
            Some(_) => Some(self.gpu()?),
            None => None,
        };
        let has_video = gpu.is_some();
        let mut session = FfmpegSession::start(opened, gpu, Arc::clone(&self.waker))?;
        if let Some(screen) = self.screen.as_ref().filter(|_| has_video) {
            session.show_on(Arc::clone(screen));
        }
        Ok(Box::new(session))
    }
}

/// An open file before any thread reads it.
pub struct Opened {
    pub input: FormatCtx,
    pub info: MediaInfo,
    pub played: Played,
}

impl Opened {
    pub fn new(path: &Path) -> Result<Self, String> {
        let input = open_input(path)?;
        let info = media_info(&input);
        let played = played(&info)?;
        Ok(Self {
            input,
            info,
            played,
        })
    }

    /// What the decoder of one of its streams needs: a copy of its codec
    /// parameters and how to read its times.
    pub fn stream(&self, index: usize) -> Result<(Parameters, Timeline), String> {
        let stream = *self.input.streams().get(index).ok_or("pista desconocida")?;
        // SAFETY: a stream of the open file.
        let (parameters, base) = unsafe {
            (
                Parameters::copy_of((*stream).codecpar)?,
                (*stream).time_base,
            )
        };
        let timeline = Timeline {
            time_base: (base.num, base.den),
            start: start_time(&self.input),
        };
        Ok((parameters, timeline))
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

fn open_input(path: &Path) -> Result<FormatCtx, String> {
    if !path.is_file() {
        return Err(texts::MISSING_FILE.into());
    }
    FormatCtx::open(path.as_os_str(), &PROBE_OPTIONS).map_err(|error| {
        // The detail is for the log: the user reads a plain reason.
        log_warn!("the file did not open: {error}");
        texts::DAMAGED_FILE.into()
    })
}
