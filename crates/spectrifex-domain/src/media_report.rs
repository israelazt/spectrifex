//! How what a file has is written, as text for the user and as JSON for tools.

use crate::media::{MediaInfo, StreamInfo, StreamKind};
use crate::timecode::format_position;

impl MediaInfo {
    /// The length and one line per track.
    pub fn to_text(&self) -> String {
        let length = self.duration.map_or_else(
            || "desconocida".to_string(),
            |d| format_position(d, None, false),
        );
        let mut lines = vec![format!("duración {length}")];
        lines.extend(self.streams.iter().map(stream_line));
        lines.join("\n")
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }
}

fn stream_line(stream: &StreamInfo) -> String {
    let what = match &stream.kind {
        StreamKind::Video(video) => {
            let fps = video
                .fps
                .map_or_else(String::new, |f| format!(" {f:.3} fps"));
            let size = video.size;
            format!("vídeo {} {}x{}{fps}", stream.codec, size.width, size.height)
        }
        StreamKind::Audio(audio) => {
            let channels = if audio.channels == 1 {
                "canal"
            } else {
                "canales"
            };
            format!(
                "audio {} {} {channels} {} Hz",
                stream.codec, audio.channels, audio.sample_rate
            )
        }
        StreamKind::Other => format!("otra {}", stream.codec),
    };
    let language = stream
        .language
        .as_deref()
        .map_or_else(String::new, |l| format!(" [{l}]"));
    let default = if stream.is_default {
        " (por defecto)"
    } else {
        ""
    };
    format!("#{} {what}{language}{default}", stream.index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::PixelSize;
    use crate::media::{AudioFormat, MediaTime, VideoFormat};

    fn movie() -> MediaInfo {
        let video = VideoFormat {
            size: PixelSize {
                width: 1920,
                height: 1080,
            },
            fps: Some(23.976),
            ..VideoFormat::default()
        };
        let audio = AudioFormat {
            sample_rate: 48_000,
            channels: 6,
        };
        let track = |index, codec: &str, kind| StreamInfo {
            index,
            codec: codec.into(),
            language: None,
            is_default: index == 0,
            kind,
        };
        MediaInfo {
            duration: Some(MediaTime::from_secs_f64(3_725.5)),
            streams: vec![
                track(0, "hevc", StreamKind::Video(video)),
                track(1, "ac3", StreamKind::Audio(audio)),
            ],
        }
    }

    #[test]
    fn the_text_has_the_length_and_one_line_per_track() {
        assert_eq!(
            movie().to_text(),
            "duración 01:02:05\n\
             #0 vídeo hevc 1920x1080 23.976 fps (por defecto)\n\
             #1 audio ac3 6 canales 48000 Hz"
        );
    }

    #[test]
    fn the_json_has_stable_names() {
        let json: serde_json::Value = serde_json::from_str(&movie().to_json()).unwrap();
        assert_eq!(json["duration_us"], 3_725_500_000_i64);
        let video = &json["streams"][0];
        assert_eq!(video["kind"], "video");
        assert_eq!(video["codec"], "hevc");
        assert_eq!(video["size"]["width"], 1920);
        assert_eq!(video["sample_aspect"], serde_json::json!([1, 1]));
        assert_eq!(video["rotation"], "none");
        assert_eq!(video["color"]["transfer"], "sdr");
        assert_eq!(json["streams"][1]["channels"], 6);
    }
}
