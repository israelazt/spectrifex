//! What a media file holds, and the time inside it. Plain data: the platform
//! fills it in from what it reads.

use std::ops::{Add, Sub};

use serde::Serialize;

use crate::layout::{PixelSize, Rotation};

const MICROS_PER_SECOND: f64 = 1_000_000.0;

/// A moment or a length of time inside a file, in microseconds. It may be
/// negative: the difference of two moments, or a file that starts before zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize)]
pub struct MediaTime(i64);

impl MediaTime {
    pub const ZERO: Self = Self(0);

    pub const fn from_micros(micros: i64) -> Self {
        Self(micros)
    }

    pub const fn as_micros(self) -> i64 {
        self.0
    }

    /// The nearest microsecond. What is not a number is zero, and what does
    /// not fit stays at the largest or smallest time.
    pub fn from_secs_f64(seconds: f64) -> Self {
        // A float to integer `as` saturates and turns NaN into zero.
        Self((seconds * MICROS_PER_SECOND).round() as i64)
    }

    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / MICROS_PER_SECOND
    }
}

impl Add for MediaTime {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl Sub for MediaTime {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

/// The matrix that turns the luma and chroma of a picture into RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorMatrix {
    Bt601,
    Bt709,
    Bt2020,
}

/// The curve that turns the stored values into light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Transfer {
    #[default]
    Sdr,
    /// SMPTE 2084, the curve of HDR10.
    Pq,
}

/// How the colours of a picture are written down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Colorimetry {
    /// `None` when the file does not say.
    pub matrix: Option<ColorMatrix>,
    pub transfer: Transfer,
    /// Values use 0 to 255 instead of the usual 16 to 235.
    pub full_range: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VideoFormat {
    /// The stored size, before the aspect and the rotation.
    pub size: PixelSize,
    /// The shape of one pixel, width to height.
    pub sample_aspect: (u32, u32),
    pub rotation: Rotation,
    /// The average the file declares; the pace comes from each frame's time.
    pub fps: Option<f64>,
    pub color: Colorimetry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AudioFormat {
    /// In hertz.
    pub sample_rate: u32,
    pub channels: u16,
}

impl Default for VideoFormat {
    /// An empty picture of square pixels: what to start filling from.
    fn default() -> Self {
        Self {
            size: PixelSize::default(),
            sample_aspect: (1, 1),
            rotation: Rotation::None,
            fps: None,
            color: Colorimetry::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StreamKind {
    Video(VideoFormat),
    Audio(AudioFormat),
    /// Subtitles, data and attachments: listed, never played.
    Other,
}

/// One track of a file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StreamInfo {
    /// Its number inside the file.
    pub index: usize,
    pub codec: String,
    pub language: Option<String>,
    /// The file marks it as the one to play.
    pub is_default: bool,
    #[serde(flatten)]
    pub kind: StreamKind,
}

/// What a file has.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct MediaInfo {
    /// `None` when the file does not say how long it is.
    #[serde(rename = "duration_us")]
    pub duration: Option<MediaTime>,
    pub streams: Vec<StreamInfo>,
}

/// Where the video is decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodePath {
    /// In the fixed function block of the GPU.
    Hardware,
    /// In the processor, and why.
    Software { reason: String },
}

/// How a playback is going.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaybackStats {
    pub shown: u64,
    pub dropped: u64,
    pub repeated: u64,
    /// `None` until the video has a decoder, or when there is no video.
    pub decode_path: Option<DecodePath>,
    /// How long the last seek took, in milliseconds.
    pub last_seek_ms: Option<u64>,
}

/// How far ahead the reader of a file may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueLimits {
    pub video_packets: usize,
    pub audio_packets: usize,
    /// Of the packets waiting, in all the queues together.
    pub max_bytes: usize,
}

impl Default for QueueLimits {
    fn default() -> Self {
        Self {
            video_packets: 120,
            audio_packets: 200,
            max_bytes: 64 * 1024 * 1024,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_become_the_nearest_microsecond_and_back() {
        assert_eq!(MediaTime::from_secs_f64(1.5).as_micros(), 1_500_000);
        assert_eq!(MediaTime::from_secs_f64(0.000_000_6).as_micros(), 1);
        assert_eq!(MediaTime::from_micros(-250_000).as_secs_f64(), -0.25);
    }

    #[test]
    fn seconds_that_are_not_a_time_never_panic() {
        assert_eq!(MediaTime::from_secs_f64(f64::NAN), MediaTime::ZERO);
        assert_eq!(
            MediaTime::from_secs_f64(f64::INFINITY).as_micros(),
            i64::MAX
        );
    }

    #[test]
    fn times_add_subtract_saturate_and_order() {
        let two = MediaTime::from_micros(2);
        let five = MediaTime::from_micros(5);
        assert_eq!(two + five, MediaTime::from_micros(7));
        assert_eq!(two - five, MediaTime::from_micros(-3));
        assert!(two < five);
        let last = MediaTime::from_micros(i64::MAX);
        assert_eq!(last + two, last);
    }
}
