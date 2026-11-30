//! Reads from an open file what [`super::info`] needs of each stream.

use std::ffi::CStr;
use std::ptr;

use spectrifex_domain::media::{MediaInfo, MediaTime};
use spectrifex_ffmpeg_sys as ff;

use super::info::{stream_info, RawKind, RawStream};
use crate::ffmpeg::{text, time::NO_PTS, FormatCtx};

pub fn media_info(input: &FormatCtx) -> MediaInfo {
    // SAFETY: an open context.
    let duration = unsafe { (*input.as_ptr()).duration };
    MediaInfo {
        duration: (duration != NO_PTS && duration > 0).then(|| MediaTime::from_micros(duration)),
        streams: input
            .streams()
            .iter()
            // SAFETY: a stream of the open file, with its parameters filled in.
            .map(|&stream| stream_info(&unsafe { raw_stream(input, stream) }))
            .collect(),
    }
}

/// Where the times of the file start, in microseconds: media times count from
/// here.
pub fn start_time(input: &FormatCtx) -> MediaTime {
    // SAFETY: an open context.
    let start = unsafe { (*input.as_ptr()).start_time };
    MediaTime::from_micros(if start == NO_PTS { 0 } else { start })
}

/// # Safety
/// `stream` is one of `input`'s streams.
unsafe fn raw_stream(input: &FormatCtx, stream: *mut ff::AVStream) -> RawStream {
    // SAFETY: the caller's contract; the parameters live as long as the file.
    let (head, par) = unsafe { (&*stream, &*(*stream).codecpar) };
    let attached = head.disposition & ff::AV_DISPOSITION_ATTACHED_PIC as i32 != 0;
    let kind = match par.codec_type {
        ff::AVMediaType_AVMEDIA_TYPE_VIDEO if !attached => RawKind::Video,
        ff::AVMediaType_AVMEDIA_TYPE_AUDIO => RawKind::Audio,
        _ => RawKind::Other,
    };
    // SAFETY: the open file and one of its streams; no frame is needed.
    let aspect =
        unsafe { ff::av_guess_sample_aspect_ratio(input.as_ptr(), stream, ptr::null_mut()) };
    let rate = if head.avg_frame_rate.num > 0 {
        head.avg_frame_rate
    } else {
        head.r_frame_rate
    };
    RawStream {
        index: usize::try_from(head.index).unwrap_or(0),
        kind,
        // SAFETY: returns a static string.
        codec: text(unsafe { ff::avcodec_get_name(par.codec_id) }),
        // SAFETY: the metadata of the stream.
        language: unsafe { language(head.metadata) },
        is_default: head.disposition & ff::AV_DISPOSITION_DEFAULT as i32 != 0,
        width: par.width,
        height: par.height,
        sample_aspect: (aspect.num, aspect.den),
        // SAFETY: the side data of these parameters.
        rotation_degrees: unsafe { rotation_degrees(par) },
        frame_rate: (rate.num, rate.den),
        color_space: par.color_space as u32,
        color_transfer: par.color_trc as u32,
        color_range: par.color_range as u32,
        sample_rate: par.sample_rate,
        channels: par.ch_layout.nb_channels,
    }
}

/// # Safety
/// `metadata` is null or a live dictionary.
unsafe fn language(metadata: *const ff::AVDictionary) -> Option<String> {
    let key: &CStr = c"language";
    // SAFETY: the caller's contract and a static key.
    let entry = unsafe { ff::av_dict_get(metadata, key.as_ptr(), ptr::null(), 0) };
    // SAFETY: a found entry has a value that lives with the dictionary.
    let value = unsafe { entry.as_ref() }.map(|e| text(e.value))?;
    (value != "und").then_some(value)
}

/// # Safety
/// `par` holds the parameters of a stream of an open file.
unsafe fn rotation_degrees(par: &ff::AVCodecParameters) -> Option<f64> {
    /// A display matrix is nine 32 bit numbers.
    const MATRIX_BYTES: usize = 9 * 4;
    // SAFETY: the list and its length come from the same parameters.
    let side = unsafe {
        ff::av_packet_side_data_get(
            par.coded_side_data,
            par.nb_coded_side_data,
            ff::AVPacketSideDataType_AV_PKT_DATA_DISPLAYMATRIX,
        )
    };
    // SAFETY: null or an entry of that list.
    let side = unsafe { side.as_ref() }.filter(|s| s.size >= MATRIX_BYTES)?;
    // SAFETY: at least nine numbers, aligned as FFmpeg allocates them.
    Some(unsafe { ff::av_display_rotation_get(side.data.cast()) })
}
