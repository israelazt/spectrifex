//! Turns the state of the player into what the interface shows.

use spectrifex_domain::media::{MediaInfo, MediaTime, StreamKind};
use spectrifex_domain::model::{Model, View};
use spectrifex_domain::playback::Playback;
use spectrifex_domain::texts;
use spectrifex_domain::timecode::format_position;

use crate::playback_service::PlaybackService;

/// What the window adds to the state of the playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chrome {
    pub controls_visible: bool,
    pub full_screen: bool,
}

/// The view of the player. Its `revision` is zero: [`crate::Core`] counts it.
pub fn player_view(playback: &PlaybackService, chrome: Chrome) -> Model {
    let state = playback.state();
    let paused = *state == Playback::Paused;
    let position = shown_position(playback.position(), paused);
    let fps = playback.info().and_then(video_fps);
    let duration = playback.duration().unwrap_or_default();
    let progress = if duration > MediaTime::ZERO {
        (position.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let settings = playback.settings();
    Model {
        title: playback.name().to_string(),
        position: format_position(position, fps, paused),
        duration: format_position(duration, None, false),
        progress,
        duration_secs: duration.as_secs_f64(),
        playing: matches!(
            state,
            Playback::Playing | Playback::Seeking { resume: true }
        ),
        volume: settings.volume,
        muted: settings.muted,
        speed: playback.speed(),
        controls_visible: chrome.controls_visible,
        full_screen: chrome.full_screen,
        view: main_view(playback),
        revision: 0,
    }
}

/// While it moves, the bar moves as often as the text does, once a second: the
/// card is not painted again for every frame.
fn shown_position(position: MediaTime, paused: bool) -> MediaTime {
    if paused {
        return position;
    }
    MediaTime::from_micros(position.as_micros() / 1_000_000 * 1_000_000)
}

fn video_fps(info: &MediaInfo) -> Option<f64> {
    info.streams.iter().find_map(|s| match &s.kind {
        StreamKind::Video(video) => video.fps,
        _ => None,
    })
}

fn main_view(playback: &PlaybackService) -> View {
    match playback.state() {
        Playback::Empty => View::Empty,
        Playback::Failed(reason) => View::Error {
            title: texts::cannot_open(playback.name()),
            reason: reason.clone(),
        },
        _ => View::Video,
    }
}
