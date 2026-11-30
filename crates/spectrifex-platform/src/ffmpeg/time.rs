//! FFmpeg's times, in the time bases of its streams, as media times.

use spectrifex_domain::media::MediaTime;

/// FFmpeg's `AV_NOPTS_VALUE`: no time.
pub const NO_PTS: i64 = i64::MIN;

const MICROS_PER_SECOND: i128 = 1_000_000;

/// `pts` ticks of `tb_num / tb_den` seconds each, to the nearest microsecond.
/// `None` without a time or without a usable base; a time too big for a media
/// time stays at its end.
pub fn pts_to_media_time(pts: i64, tb_num: i32, tb_den: i32) -> Option<MediaTime> {
    if pts == NO_PTS || tb_num <= 0 || tb_den <= 0 {
        return None;
    }
    let scaled = i128::from(pts) * i128::from(tb_num) * MICROS_PER_SECOND;
    let micros = divide_to_nearest(scaled, i128::from(tb_den));
    let micros = micros.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    Some(MediaTime::from_micros(micros as i64))
}

fn divide_to_nearest(value: i128, by: i128) -> i128 {
    let half = by / 2;
    if value >= 0 {
        (value + half) / by
    } else {
        (value - half) / by
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn micros(pts: i64, num: i32, den: i32) -> Option<i64> {
        pts_to_media_time(pts, num, den).map(MediaTime::as_micros)
    }

    #[test]
    fn ticks_of_a_stream_become_microseconds() {
        assert_eq!(micros(90_000, 1, 90_000), Some(1_000_000));
        assert_eq!(micros(1, 1001, 24_000), Some(41_708));
        assert_eq!(micros(-90, 1, 90_000), Some(-1_000));
    }

    #[test]
    fn without_a_time_or_a_base_there_is_no_media_time() {
        assert_eq!(micros(NO_PTS, 1, 1_000), None);
        assert_eq!(micros(10, 0, 1_000), None);
        assert_eq!(micros(10, 1, 0), None);
    }

    #[test]
    fn huge_times_stay_at_the_end_without_overflowing() {
        assert_eq!(micros(i64::MAX, i32::MAX, 1), Some(i64::MAX));
        assert_eq!(micros(i64::MIN + 1, i32::MAX, 1), Some(i64::MIN));
    }
}
