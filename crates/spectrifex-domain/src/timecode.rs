//! How a moment of a file is written, and when what is written changes.

use crate::media::MediaTime;

const MICROS_PER_SECOND: i64 = 1_000_000;

/// "HH:MM:SS"; while paused, and when the pace is known, "HH:MM:SS:FF" with the
/// number of the frame inside its second. A time before the start is the start.
pub fn format_position(t: MediaTime, fps: Option<f64>, paused: bool) -> String {
    let micros = t.as_micros().max(0);
    let seconds = micros / MICROS_PER_SECOND;
    let clock = format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    match fps.filter(|fps| paused && fps.is_finite() && *fps > 0.0) {
        Some(fps) => format!("{clock}:{:02}", frame_in_second(micros, fps)),
        None => clock,
    }
}

/// The frame shown `micros` after the start of its second.
fn frame_in_second(micros: i64, fps: f64) -> u64 {
    // A frame's time is rounded to a microsecond, maybe down: one more keeps
    // it from reading as the frame before.
    let inside = (micros % MICROS_PER_SECOND + 1) as f64 / MICROS_PER_SECOND as f64;
    let last = (fps.ceil() - 1.0).max(0.0);
    (inside * fps).floor().min(last) as u64
}

/// The moment of the file at which the written position changes next: the next
/// whole second while playing, never while paused.
pub fn next_text_change(t: MediaTime, paused: bool) -> Option<MediaTime> {
    if paused {
        return None;
    }
    let second = t.as_micros().max(0) / MICROS_PER_SECOND;
    Some(MediaTime::from_micros(
        second.saturating_add(1).saturating_mul(MICROS_PER_SECOND),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: f64) -> MediaTime {
        MediaTime::from_secs_f64(seconds)
    }

    #[test]
    fn the_start_is_all_zeros() {
        assert_eq!(
            format_position(MediaTime::ZERO, Some(24.0), false),
            "00:00:00"
        );
        assert_eq!(format_position(at(-3.0), None, false), "00:00:00");
    }

    #[test]
    fn while_playing_the_position_has_no_frames() {
        assert_eq!(format_position(at(765.75), Some(24.0), false), "00:12:45");
    }

    #[test]
    fn while_paused_the_position_ends_in_the_frame_number() {
        assert_eq!(format_position(at(765.75), Some(24.0), true), "00:12:45:18");
        assert_eq!(format_position(at(765.75), None, true), "00:12:45");
        assert_eq!(format_position(at(765.75), Some(0.0), true), "00:12:45");
    }

    #[test]
    fn a_frame_time_rounded_down_still_reads_as_its_own_frame() {
        // Frame 1 of 24 fps starts at 41 666.67 µs.
        let rounded_down = MediaTime::from_micros(41_666);
        assert_eq!(
            format_position(rounded_down, Some(24.0), true),
            "00:00:00:01"
        );
        let end = MediaTime::from_micros(999_999);
        assert_eq!(format_position(end, Some(29.97), true), "00:00:00:29");
    }

    #[test]
    fn long_files_keep_counting_hours() {
        assert_eq!(format_position(at(360_000.0), None, false), "100:00:00");
    }

    #[test]
    fn the_text_changes_at_the_next_whole_second_only_while_playing() {
        assert_eq!(next_text_change(at(12.3), false), Some(at(13.0)));
        assert_eq!(next_text_change(at(13.0), false), Some(at(14.0)));
        assert_eq!(next_text_change(at(12.3), true), None);
    }
}
