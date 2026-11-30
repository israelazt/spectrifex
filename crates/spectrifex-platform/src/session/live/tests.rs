//! The whole engine without a window, on the test clips. They need the GPU and
//! the sound card (the session is muted: nothing is heard).

use std::thread::sleep;
use std::time::{Duration, Instant};

use spectrifex_domain::ports::MediaOpener;

use super::*;
use crate::session::open::{FfmpegOpener, Opened};
use crate::test_media::{
    handle_count, peak, peak_growth_mib, sample, video_memory_bytes, working_set_bytes,
};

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
    // The first picture of a seek is shown whatever the clock says.
    let serial = shared.control.serial();
    if !shared.control.arrived_at(serial)
        && shared
            .frames
            .peek(|item| matches!(item, FrameItem::Frame(f) if f.serial == serial))
            == Some(true)
    {
        shared.picture_arrived(serial);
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

/// The first frame decoded after the latest seek, thrown away what came before.
fn first_frame_after_the_seek(session: &FfmpegSession) -> MediaTime {
    let shared = &session.shared;
    let started = Instant::now();
    loop {
        match shared.frames.pop() {
            Some(FrameItem::Frame(frame)) if frame.serial == shared.control.serial() => {
                return frame.pts;
            }
            Some(FrameItem::End { serial }) if serial == shared.control.serial() => {
                panic!("the video ended before giving a frame");
            }
            Some(_) => {}
            None => {
                assert!(started.elapsed() < Duration::from_secs(10), "no frame came");
                sleep(Duration::from_millis(1));
            }
        }
    }
}

/// A fixed sequence that looks random (Knuth's multiplicative generator).
fn scattered(count: usize) -> impl Iterator<Item = f64> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    std::iter::repeat_with(move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 11) as f64 / (1u64 << 53) as f64
    })
    .take(count)
}

#[test]
#[ignore = "needs bench/media, a GPU and a sound card (tools/media_tests.ps1)"]
fn fifty_exact_seeks_land_within_one_frame() {
    let mut session = open("h264_1080p30.mp4");
    session.set_volume(0.0, true);
    first_frame_after_the_seek(&session);
    let one_frame = MediaTime::from_secs_f64(1.0 / 30.0);
    let mut times = Vec::new();
    for part in scattered(50) {
        let target = MediaTime::from_secs_f64(part * 29.9);
        let asked = Instant::now();
        session.seek(target, true);
        let landed = first_frame_after_the_seek(&session);
        times.push(asked.elapsed().as_secs_f64() * 1_000.0);
        let off = (landed - target).as_micros().abs();
        assert!(
            off < one_frame.as_micros(),
            "asked {target:?}, landed {landed:?}"
        );
    }
    times.sort_by(f64::total_cmp);
    eprintln!(
        "seek ms: median {:.1}, p95 {:.1}, worst {:.1}",
        times[24], times[47], times[49]
    );
}

#[test]
#[ignore = "needs bench/media, a GPU and a sound card (tools/media_tests.ps1)"]
fn a_burst_of_seeks_while_playing_ends_at_the_last_one() {
    let mut session = open("h264_1080p30.mp4");
    session.set_volume(0.0, true);
    session.play();
    for second in [20, 3, 27, 11, 8] {
        session.seek(MediaTime::from_micros(second * 1_000_000), true);
    }
    let landed = first_frame_after_the_seek(&session);
    assert!((landed.as_secs_f64() - 8.0).abs() < 0.04, "{landed:?}");
    let control = Arc::clone(&session.shared.control);
    let now = || control.clock.read(control.now()).as_secs_f64();
    sleep(Duration::from_millis(100));
    assert!(
        (now() - 8.0).abs() < 0.001,
        "the sound did not wait: {}",
        now()
    );
    session.shared.picture_arrived(control.serial());
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(1) {
        sleep(Duration::from_millis(5));
        take_due_frames(&session);
    }
    let clock = now();
    eprintln!("a second after the picture the clock says {clock:.3} s");
    assert!((8.9..9.05).contains(&clock), "{clock}");
}

#[test]
#[ignore = "needs bench/media and a sound card (tools/media_tests.ps1)"]
fn a_seek_in_a_file_of_sound_alone_says_when_it_arrived() {
    let mut session = open("audioonly.flac");
    session.set_volume(0.0, true);
    sleep(Duration::from_millis(500));
    assert_eq!(session.drain_events(), [SessionEvent::FirstFrame]);
    session.seek(MediaTime::from_micros(20_000_000), true);
    sleep(Duration::from_millis(500));
    let news = session.drain_events();
    assert!(
        matches!(news[..], [SessionEvent::SeekDone { .. }]),
        "{news:?}"
    );
    assert_eq!(session.position(), MediaTime::from_micros(20_000_000));
}

/// What the process holds after a session is gone.
struct Held {
    memory: Vec<u64>,
    video_memory: Vec<u64>,
    handles: Vec<u64>,
}

/// Plays `count` sessions of a second each, one after another, and reads what
/// is held after each one.
fn play_sessions(opener: &FfmpegOpener, count: usize) -> Held {
    let path = sample("h264_1080p30.mp4");
    let mut held = Held {
        memory: Vec::new(),
        video_memory: Vec::new(),
        handles: Vec::new(),
    };
    for n in 1..=count {
        let mut session = opener.open(&path).unwrap();
        session.set_volume(0.0, true);
        session.play();
        sleep(Duration::from_secs(1));
        drop(session);
        assert_eq!(RUNNING_THREADS.load(Ordering::SeqCst), 0, "session {n}");
        held.memory.push(working_set_bytes());
        held.video_memory
            .push(video_memory_bytes(&opener.gpu().unwrap()));
        held.handles.push(handle_count());
        if n % 50 == 0 {
            eprintln!(
                "after {n}: {} bytes, {} of video, {} handles",
                held.memory[n - 1],
                held.video_memory[n - 1],
                held.handles[n - 1]
            );
        }
    }
    held
}

#[test]
#[ignore = "needs bench/media, a GPU and a sound card; takes minutes (tools/media_tests.ps1)"]
fn six_hundred_sessions_end_all_their_threads_and_keep_the_memory() {
    let held = play_sessions(&FfmpegOpener::new(), 600);
    // Sessions 51 to 150 against 501 to 600: what loads once is loaded by then.
    let (early, late) = (50..150, 500..600);
    let memory = peak_growth_mib(&held.memory[early.clone()], &held.memory[late.clone()]);
    let video = peak_growth_mib(
        &held.video_memory[early.clone()],
        &held.video_memory[late.clone()],
    );
    let handles = peak(&held.handles[late]) as i64 - peak(&held.handles[early]) as i64;
    eprintln!("peaks grew: {memory:+.2} MiB, {video:+.2} MiB of video, {handles:+} handles");
    assert!(memory <= 5.0, "memory grew {memory:.2} MiB");
    assert!(video <= 1.0, "video memory grew {video:.2} MiB");
    assert!(handles <= 20, "{handles} more handles");
}
