//! What a file has, from what FFmpeg says of each stream. Plain code: the part
//! that reads FFmpeg only fills in [`RawStream`].

use spectrifex_domain::layout::{PixelSize, Rotation};
use spectrifex_domain::media::{
    AudioFormat, ColorMatrix, Colorimetry, StreamInfo, StreamKind, Transfer, VideoFormat,
};

// The values of FFmpeg's colour enums (`AVColorSpace`, `AVColorTransferCharacteristic`
// and `AVColorRange`), which follow the numbers of ITU-T H.273.
const SPACE_BT709: u32 = 1;
const SPACE_FCC: u32 = 4;
const SPACE_BT470BG: u32 = 5;
const SPACE_SMPTE170M: u32 = 6;
const SPACE_BT2020_NCL: u32 = 9;
const SPACE_BT2020_CL: u32 = 10;
const TRANSFER_PQ: u32 = 16;
const RANGE_FULL: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RawKind {
    Video,
    Audio,
    /// Subtitles, data, and the cover art stored as a video stream.
    #[default]
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct RawStream {
    pub index: usize,
    pub kind: RawKind,
    pub codec: String,
    pub language: Option<String>,
    pub is_default: bool,
    pub width: i32,
    pub height: i32,
    /// The shape of a pixel, width to height.
    pub sample_aspect: (i32, i32),
    /// Counterclockwise degrees of the display matrix, if the file has one.
    pub rotation_degrees: Option<f64>,
    /// Frames per second as a fraction.
    pub frame_rate: (i32, i32),
    pub color_space: u32,
    pub color_transfer: u32,
    pub color_range: u32,
    pub sample_rate: i32,
    pub channels: i32,
}

pub fn stream_info(raw: &RawStream) -> StreamInfo {
    let kind = match raw.kind {
        RawKind::Video => StreamKind::Video(video_format(raw)),
        RawKind::Audio => StreamKind::Audio(AudioFormat {
            sample_rate: u32::try_from(raw.sample_rate).unwrap_or(0),
            channels: u16::try_from(raw.channels).unwrap_or(0),
        }),
        RawKind::Other => StreamKind::Other,
    };
    StreamInfo {
        index: raw.index,
        codec: raw.codec.clone(),
        language: raw.language.clone(),
        is_default: raw.is_default,
        kind,
    }
}

fn video_format(raw: &RawStream) -> VideoFormat {
    let size = |v: i32| u32::try_from(v).unwrap_or(0);
    let (across, down) = raw.sample_aspect;
    let sample_aspect = if across > 0 && down > 0 {
        (size(across), size(down))
    } else {
        (1, 1)
    };
    let (frames, seconds) = raw.frame_rate;
    VideoFormat {
        size: PixelSize {
            width: size(raw.width),
            height: size(raw.height),
        },
        sample_aspect,
        rotation: raw.rotation_degrees.map_or(Rotation::None, rotation),
        fps: (frames > 0 && seconds > 0).then(|| f64::from(frames) / f64::from(seconds)),
        color: colorimetry(raw),
    }
}

/// The nearest quarter turn, clockwise, for a counterclockwise angle.
fn rotation(counterclockwise: f64) -> Rotation {
    if !counterclockwise.is_finite() {
        return Rotation::None;
    }
    let quarters = (-counterclockwise / 90.0).round() as i64;
    match quarters.rem_euclid(4) {
        1 => Rotation::Clockwise90,
        2 => Rotation::Half,
        3 => Rotation::Clockwise270,
        _ => Rotation::None,
    }
}

fn colorimetry(raw: &RawStream) -> Colorimetry {
    let matrix = match raw.color_space {
        SPACE_BT709 => Some(ColorMatrix::Bt709),
        SPACE_FCC | SPACE_BT470BG | SPACE_SMPTE170M => Some(ColorMatrix::Bt601),
        SPACE_BT2020_NCL | SPACE_BT2020_CL => Some(ColorMatrix::Bt2020),
        _ => None,
    };
    let transfer = if raw.color_transfer == TRANSFER_PQ {
        Transfer::Pq
    } else {
        Transfer::Sdr
    };
    Colorimetry {
        matrix,
        transfer,
        full_range: raw.color_range == RANGE_FULL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(raw: RawStream) -> VideoFormat {
        match stream_info(&RawStream {
            kind: RawKind::Video,
            ..raw
        })
        .kind
        {
            StreamKind::Video(format) => format,
            other => panic!("not video: {other:?}"),
        }
    }

    #[test]
    fn a_video_stream_keeps_its_size_pace_and_colours() {
        let format = video(RawStream {
            width: 3840,
            height: 2160,
            frame_rate: (30_000, 1001),
            color_space: SPACE_BT2020_NCL,
            color_transfer: TRANSFER_PQ,
            ..RawStream::default()
        });
        assert_eq!((format.size.width, format.size.height), (3840, 2160));
        assert!((format.fps.unwrap() - 29.97).abs() < 0.01);
        assert_eq!(format.color.matrix, Some(ColorMatrix::Bt2020));
        assert_eq!(format.color.transfer, Transfer::Pq);
        assert!(!format.color.full_range);
    }

    #[test]
    fn what_the_file_does_not_say_takes_its_plain_value() {
        let format = video(RawStream::default());
        assert_eq!(format, VideoFormat::default());
    }

    #[test]
    fn a_counterclockwise_matrix_becomes_a_clockwise_turn() {
        let turned = |degrees| {
            video(RawStream {
                rotation_degrees: Some(degrees),
                ..RawStream::default()
            })
            .rotation
        };
        assert_eq!(turned(90.0), Rotation::Clockwise270);
        assert_eq!(turned(-90.0), Rotation::Clockwise90);
        assert_eq!(turned(180.0), Rotation::Half);
        assert_eq!(turned(-180.0), Rotation::Half);
        assert_eq!(turned(0.4), Rotation::None);
        assert_eq!(turned(f64::NAN), Rotation::None);
    }

    #[test]
    fn an_audio_stream_keeps_its_rate_and_channels() {
        let raw = RawStream {
            kind: RawKind::Audio,
            sample_rate: 48_000,
            channels: 8,
            ..RawStream::default()
        };
        let expected = AudioFormat {
            sample_rate: 48_000,
            channels: 8,
        };
        assert_eq!(stream_info(&raw).kind, StreamKind::Audio(expected));
    }
}
