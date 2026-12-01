//! What the rest of the program needs from the system, said by what it needs
//! and not by how Windows (or another system) gives it. The real adapters live
//! in `spectrifex-platform`; the tests use fakes.

use std::path::{Path, PathBuf};

use crate::decode_report::DecodeReport;
use crate::draw::DrawList;
use crate::layout::{PixelSize, Rect};
use crate::media::{MediaInfo, MediaTime, PlaybackStats};
use crate::settings::Settings;
use crate::speed::Speed;

/// What a session has to tell since the last time it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The first frame is ready: the file is open.
    FirstFrame,
    Ended,
    /// The last seek arrived, and how long it took in milliseconds.
    SeekDone {
        ms: u64,
    },
    /// It cannot go on, and why, said for the user.
    Failed(String),
}

/// Opens media files.
pub trait MediaOpener {
    /// Opens a file and starts its threads, paused at the first frame. The
    /// error is the reason, said for the user.
    fn open(&self, path: &Path) -> Result<Box<dyn MediaSession>, String>;
}

/// Measures the decoder of a file, without painting.
pub trait DecodeBencher {
    /// Decodes up to `frames` frames of the video as fast as it can; with
    /// `software`, without the GPU.
    fn decode_bench(
        &self,
        path: &Path,
        frames: u32,
        software: bool,
    ) -> Result<DecodeReport, String>;
}

/// An open file being played. Dropping it closes the file. No call waits for
/// what it asks: the news arrive through [`MediaSession::drain_events`].
pub trait MediaSession {
    fn info(&self) -> &MediaInfo;
    fn play(&mut self);
    fn pause(&mut self);
    /// Goes to `target`; with `exact`, to that frame and not to the nearest
    /// one it can start at. A newer seek replaces one still on its way.
    fn seek(&mut self, target: MediaTime, exact: bool);
    /// `gain` goes from 0.0 to 1.0.
    fn set_volume(&mut self, gain: f32, muted: bool);
    fn set_speed(&mut self, speed: Speed);
    fn step_frame(&mut self, forward: bool);
    /// Position of the frame on screen now.
    fn position(&self) -> MediaTime;
    fn stats(&self) -> PlaybackStats;
    /// Drains what happened since the last call.
    fn drain_events(&mut self) -> Vec<SessionEvent>;
}

/// The window's drawing target, shared by the session (video) and the program
/// (card).
pub trait Surface {
    /// `size` is in physical pixels; `scale` is that of the monitor.
    fn resize(&mut self, size: PixelSize, scale: f32);
    /// What goes over the video. It is painted again only when `revision` is
    /// new; an empty list takes it away.
    fn set_overlay(&mut self, list: DrawList, revision: u64);
    /// Where the video goes: the window under its title bar.
    fn set_video_area(&mut self, area: Rect);
    /// The time between two refreshes of the window's monitor.
    fn set_refresh(&mut self, period: MediaTime);
}

/// What the player asks of the window that holds it.
pub trait Host {
    fn set_full_screen(&mut self, on: bool);
    /// Asks the user for a file; `None` if they do not choose one.
    fn pick_file(&mut self) -> Option<PathBuf>;
    fn show_cursor(&mut self, on: bool);
    /// While on, the screen does not turn off by itself. Idempotent.
    fn keep_display_awake(&mut self, on: bool);
}

/// Where the settings are kept.
pub trait SettingsStore {
    /// What was saved, or the defaults when there is nothing usable.
    fn load(&self) -> Settings;
    fn save(&self, settings: &Settings) -> Result<(), String>;
}

/// The clock: a monotonic time to measure how long things take.
pub trait Clock {
    /// Time since an arbitrary start; only differences mean something.
    fn monotonic(&self) -> MediaTime;
}
