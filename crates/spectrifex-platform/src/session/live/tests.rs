//! The whole engine without a window, on the test clips. They need the GPU and
//! the sound card (the session is muted: nothing is heard).

use std::thread::sleep;
use std::time::{Duration, Instant};

use super::*;
use crate::session::open::Opened;
use crate::test_media::sample;

pub fn open(name: &str) -> FfmpegSession {
    let opened = Opened::new(&sample(name)).unwrap();
    let gpu = opened.played.video.map(|_| Arc::new(Gpu::new().unwrap()));
    FfmpegSession::start(opened, gpu, Arc::new(|| {})).unwrap()
}

/// Stands in for the presenter: takes frames as their time comes.
pub fn take_due_frames(session: &FfmpegSession) {
    let shared = &session.shared;
    let now = shared.control.clock.read(shared.control.now());
    while shared
        .frames
        .peek(|item| matches!(item, FrameItem::Frame(f) if f.pts <= now))
        == Some(true)
    {
        if let Some(FrameItem::Frame(frame)) = shared.frames.pop() {
            shared.shown.store(frame.pts.as_micros(), Ordering::SeqCst);
        }
    }
}

const WITH_AUDIO: [&str; 15] = [
    "aac71_1080p24.mkv",
    "anamorphic_576p.mkv",
    "audioonly.flac",
    "av1_1080p30.mkv",
    "h264_1080p24.mp4",
    "h264_1080p30.mp4",
    "h264_1080p60.mp4",
    "hdr10_2160p.mkv",
    "hevc10_2160p30.mkv",
    "mpeg2_576i25.ts",
    "mpeg4_480p.avi",
    "rot90_1080p.mp4",
    "vfr_1080p.mkv",
    "vp9_1080p30.webm",
    "long_h264_1080p24.mp4",
];

#[test]
#[ignore = "needs bench/media, a GPU and a sound card (tools/media_tests.ps1)"]
fn five_seconds_of_every_clip_with_sound_play_without_errors() {
    for name in WITH_AUDIO {
        let mut session = open(name);
        session.set_volume(0.0, true);
        session.play();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            sleep(Duration::from_millis(5));
            take_due_frames(&session);
        }
        let control = &session.shared.control;
        let clock = control.clock.read(control.now()).as_secs_f64();
        let news = session.drain_events();
        eprintln!(
            "{name}: clock {clock:.3} s after 5 s, shown {:.3} s, news {news:?}",
            session.position().as_secs_f64()
        );
        assert!(
            !news.iter().any(|n| matches!(n, SessionEvent::Failed(_))),
            "{name}: {news:?}"
        );
        // The card takes a moment to start.
        assert!(
            (4.5..=5.05).contains(&clock),
            "{name}: the clock says {clock}"
        );
    }
}
