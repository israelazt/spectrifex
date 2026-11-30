//! When each frame goes to the screen, and when the screen is touched at all.
//! The platform asks these rules for every frame; they read no clock.

use crate::media::MediaTime;

/// What to do with the next frame of the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDecision {
    /// Present it at the next refresh.
    Show,
    /// Its moment is gone: throw it away.
    Drop,
    /// Sleep until the clock gets here and ask again.
    WaitUntil(MediaTime),
}

/// Decides about the frame due at `next_pts` when the master clock says
/// `clock`, on a screen that refreshes every `refresh`.
pub fn decide_frame(next_pts: MediaTime, clock: MediaTime, refresh: MediaTime) -> FrameDecision {
    let half = MediaTime::from_micros(refresh.as_micros() / 2);
    if clock - next_pts > refresh {
        FrameDecision::Drop
    } else if next_pts - clock <= half {
        FrameDecision::Show
    } else {
        FrameDecision::WaitUntil(next_pts - half)
    }
}

/// Where the audio is: it started at `base` and the device has played
/// `played_frames` sample frames at `rate` hertz, each worth `speed` times its
/// length inside the file. Without a rate it has not moved.
pub fn audio_clock(base: MediaTime, played_frames: u64, rate: u32, speed: f64) -> MediaTime {
    if rate == 0 {
        return base;
    }
    base + MediaTime::from_secs_f64(played_frames as f64 / f64::from(rate) * speed)
}

/// The one rule of presentation: the screen is touched only when there is
/// something new on it.
pub fn should_present(new_frame: bool, overlay_changed: bool, surface_resized: bool) -> bool {
    new_frame || overlay_changed || surface_resized
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far the first refresh is from the first frame. A real screen is
    /// never in step with a file; being in step would leave ties to rounding.
    const PHASE_MICROS: u64 = 1_000;

    struct Playthrough {
        /// The refresh at which each shown frame appeared.
        shown_at: Vec<u64>,
        dropped: u64,
    }

    impl Playthrough {
        /// How many refreshes each frame stayed on screen.
        fn refreshes_per_frame(&self) -> Vec<u64> {
            self.shown_at.windows(2).map(|w| w[1] - w[0]).collect()
        }
    }

    /// Ten seconds of a video at `fps` on a screen at `hz`, with a clock that
    /// moves one refresh at a time.
    fn ten_seconds(fps: u64, hz: u64) -> Playthrough {
        let time = |n: u64, rate: u64| MediaTime::from_micros((n * 1_000_000 / rate) as i64);
        let refresh = time(1, hz);
        let mut next = 0;
        let mut run = Playthrough {
            shown_at: Vec::new(),
            dropped: 0,
        };
        for tick in 0..=10 * hz {
            let clock = time(tick, hz) + MediaTime::from_micros(PHASE_MICROS as i64);
            while next < 10 * fps {
                match decide_frame(time(next, fps), clock, refresh) {
                    FrameDecision::Drop => run.dropped += 1,
                    FrameDecision::Show => run.shown_at.push(tick),
                    FrameDecision::WaitUntil(_) => break,
                }
                next += 1;
                // One frame per refresh; dropped ones take no time.
                if run.shown_at.last() == Some(&tick) {
                    break;
                }
            }
        }
        run
    }

    #[test]
    fn a_24_fps_video_on_144_hz_shows_each_frame_for_six_refreshes() {
        let run = ten_seconds(24, 144);
        assert_eq!((run.shown_at.len(), run.dropped), (240, 0));
        assert!(run.refreshes_per_frame().iter().all(|&n| n == 6));
    }

    #[test]
    fn a_60_fps_video_on_60_hz_drops_nothing() {
        let run = ten_seconds(60, 60);
        assert_eq!((run.shown_at.len(), run.dropped), (600, 0));
        assert!(run.refreshes_per_frame().iter().all(|&n| n == 1));
    }

    #[test]
    fn a_30_fps_video_on_144_hz_alternates_four_and_five_refreshes_without_drops() {
        // 4.8 refreshes per frame: of every five frames, four stay five
        // refreshes and one stays four.
        let run = ten_seconds(30, 144);
        assert_eq!((run.shown_at.len(), run.dropped), (300, 0));
        let pattern = run.refreshes_per_frame();
        assert!(pattern.iter().all(|n| [4, 5].contains(n)), "{pattern:?}");
        assert!(pattern.windows(5).all(|w| w.iter().sum::<u64>() == 24));
    }

    #[test]
    fn a_24_fps_video_on_60_hz_follows_the_three_two_pattern() {
        let run = ten_seconds(24, 60);
        assert_eq!((run.shown_at.len(), run.dropped), (240, 0));
        let pattern = run.refreshes_per_frame();
        assert!(pattern.iter().all(|n| [2, 3].contains(n)), "{pattern:?}");
        assert!(pattern.windows(2).all(|w| w[0] + w[1] == 5), "{pattern:?}");
    }

    #[test]
    fn a_clock_100_ms_ahead_drops_only_the_frames_that_are_gone() {
        let refresh = MediaTime::from_micros(6_944);
        let clock = MediaTime::from_micros(100_000);
        for n in 0..6 {
            let pts = MediaTime::from_micros(n * 41_667);
            let gone = clock - pts > refresh;
            let decision = decide_frame(pts, clock, refresh);
            assert_eq!(decision == FrameDecision::Drop, gone, "frame {n}");
        }
        assert_eq!(
            decide_frame(MediaTime::from_micros(100_000), clock, refresh),
            FrameDecision::Show
        );
    }

    #[test]
    fn a_clock_that_jumps_back_drops_nothing_and_waits() {
        let refresh = MediaTime::from_micros(16_666);
        let pts = MediaTime::from_micros(5_000_000);
        let decision = decide_frame(pts, MediaTime::from_micros(1_000_000), refresh);
        assert_eq!(
            decision,
            FrameDecision::WaitUntil(MediaTime::from_micros(5_000_000 - 8_333))
        );
    }

    #[test]
    fn the_audio_clock_counts_played_frames_at_the_chosen_speed() {
        let base = MediaTime::from_micros(2_000_000);
        let at = |frames, speed| audio_clock(base, frames, 48_000, speed).as_micros();
        assert_eq!(at(0, 1.0), 2_000_000);
        assert_eq!(at(24_000, 1.0), 2_500_000);
        assert_eq!(at(48_000, 2.0), 4_000_000);
        assert_eq!(at(48_000, 0.25), 2_250_000);
        assert_eq!(audio_clock(base, 48_000, 0, 1.0), base);
    }

    #[test]
    fn nothing_is_presented_when_nothing_changed() {
        assert!(!should_present(false, false, false));
        assert!(should_present(true, false, false));
        assert!(should_present(false, true, false));
        assert!(should_present(false, false, true));
    }
}
