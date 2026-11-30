//! Which track of a file is played.

use crate::media::{StreamInfo, StreamKind};

/// The number (its `index` in the file) of the audio track to play: the one the
/// file marks as default, if not the first one. `None` without audio.
pub fn pick_audio(tracks: &[StreamInfo]) -> Option<usize> {
    let mut audio = tracks
        .iter()
        .filter(|t| matches!(t.kind, StreamKind::Audio(_)));
    let first = audio.clone().next();
    audio.find(|t| t.is_default).or(first).map(|t| t.index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::AudioFormat;

    fn track(index: usize, kind: StreamKind, is_default: bool) -> StreamInfo {
        StreamInfo {
            index,
            codec: "aac".into(),
            language: None,
            is_default,
            kind,
        }
    }

    fn audio(index: usize, is_default: bool) -> StreamInfo {
        let format = AudioFormat {
            sample_rate: 48_000,
            channels: 2,
        };
        track(index, StreamKind::Audio(format), is_default)
    }

    #[test]
    fn the_default_audio_track_wins() {
        assert_eq!(pick_audio(&[audio(1, false), audio(2, true)]), Some(2));
    }

    #[test]
    fn without_a_default_the_first_audio_track_is_played() {
        let tracks = [
            track(0, StreamKind::Other, true),
            audio(1, false),
            audio(2, false),
        ];
        assert_eq!(pick_audio(&tracks), Some(1));
    }

    #[test]
    fn a_file_without_audio_has_no_track_to_pick() {
        assert_eq!(pick_audio(&[track(0, StreamKind::Other, true)]), None);
        assert_eq!(pick_audio(&[]), None);
    }
}
