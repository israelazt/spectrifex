//! One owner for each object FFmpeg allocates, freed when it is dropped. None
//! can be cloned. Each may move to another thread: FFmpeg's objects have no
//! thread of their own, and one owner means one thread at a time.

use std::ffi::{CString, OsStr};
use std::ptr;

use spectrifex_ffmpeg_sys as ff;

use super::check;

macro_rules! owner {
    ($(#[$doc:meta])* $name:ident($raw:ty), $free:expr) => {
        $(#[$doc])*
        pub struct $name(*mut $raw);

        // SAFETY: the only owner of the object; FFmpeg ties it to no thread.
        unsafe impl Send for $name {}

        impl $name {
            pub fn as_ptr(&self) -> *mut $raw {
                self.0
            }

            /// Takes the ownership of what FFmpeg allocated; `None` for null.
            ///
            /// # Safety
            /// `raw` is null or an object of this kind that nobody else frees.
            pub unsafe fn from_raw(raw: *mut $raw) -> Option<Self> {
                (!raw.is_null()).then_some(Self(raw))
            }
        }

        impl Drop for $name {
            fn drop(&mut self) {
                let free: unsafe fn(&mut *mut $raw) = $free;
                // SAFETY: owned and not null; freed only here.
                unsafe { free(&mut self.0) };
            }
        }
    };
}

owner!(
    /// An open input file.
    FormatCtx(ff::AVFormatContext),
    |p| unsafe { ff::avformat_close_input(p) }
);
owner!(
    /// A decoder.
    CodecCtx(ff::AVCodecContext),
    |p| unsafe { ff::avcodec_free_context(p) }
);
owner!(
    /// A compressed packet.
    Packet(ff::AVPacket),
    |p| unsafe { ff::av_packet_free(p) }
);
owner!(
    /// A decoded frame; its data lives while it does.
    Frame(ff::AVFrame),
    |p| unsafe { ff::av_frame_free(p) }
);
owner!(
    /// One reference to a shared buffer.
    BufferRef(ff::AVBufferRef),
    |p| unsafe { ff::av_buffer_unref(p) }
);
owner!(
    /// A copy of what a stream says its codec needs.
    Parameters(ff::AVCodecParameters),
    |p| unsafe { ff::avcodec_parameters_free(p) }
);
owner!(
    /// An audio converter.
    SwrCtx(ff::SwrContext),
    |p| unsafe { ff::swr_free(p) }
);
owner!(
    /// A graph of filters.
    FilterGraph(ff::AVFilterGraph),
    |p| unsafe { ff::avfilter_graph_free(p) }
);

impl Packet {
    pub fn new() -> Result<Self, String> {
        // SAFETY: a plain allocation that nobody else holds.
        unsafe { Self::from_raw(ff::av_packet_alloc()) }.ok_or_else(|| "sin memoria".into())
    }
}

impl Frame {
    pub fn new() -> Result<Self, String> {
        // SAFETY: a plain allocation that nobody else holds.
        unsafe { Self::from_raw(ff::av_frame_alloc()) }.ok_or_else(|| "sin memoria".into())
    }
}

impl Parameters {
    /// # Safety
    /// `from` points to the parameters of a stream of an open file.
    pub unsafe fn copy_of(from: *const ff::AVCodecParameters) -> Result<Self, String> {
        // SAFETY: a plain allocation that nobody else holds.
        let copy =
            unsafe { Self::from_raw(ff::avcodec_parameters_alloc()) }.ok_or("sin memoria")?;
        // SAFETY: both are valid; the caller vouches for the source.
        let ret = unsafe { ff::avcodec_parameters_copy(copy.0, from) };
        check(ret, "avcodec_parameters_copy")?;
        Ok(copy)
    }
}

impl CodecCtx {
    pub fn for_codec(codec: *const ff::AVCodec) -> Result<Self, String> {
        // SAFETY: `codec` is one of FFmpeg's static decoders, or null.
        unsafe { Self::from_raw(ff::avcodec_alloc_context3(codec)) }
            .ok_or_else(|| "sin memoria".into())
    }
}

impl FormatCtx {
    /// Opens a file with these demuxer options and reads enough of it to know
    /// its streams.
    pub fn open(path: &OsStr, options: &[(&str, &str)]) -> Result<Self, String> {
        // FFmpeg takes UTF-8 and opens it with the wide functions of Windows.
        let path = path.to_str().ok_or("la ruta no es texto válido")?;
        let url = CString::new(path).map_err(|_| "la ruta tiene un byte nulo")?;
        let mut dictionary = Dictionary::new(options)?;
        let mut context = ptr::null_mut();
        // SAFETY: `url` and the dictionary outlive the call; a null context asks
        // FFmpeg to allocate one, and on failure it leaves nothing to free.
        let ret = unsafe {
            ff::avformat_open_input(&mut context, url.as_ptr(), ptr::null(), &mut dictionary.0)
        };
        check(ret, "avformat_open_input")?;
        // SAFETY: just opened, and ours alone.
        let input =
            unsafe { Self::from_raw(context) }.ok_or("avformat_open_input: sin contexto")?;
        // SAFETY: an open context.
        let ret = unsafe { ff::avformat_find_stream_info(input.0, ptr::null_mut()) };
        check(ret, "avformat_find_stream_info")?;
        Ok(input)
    }

    /// The streams of the file, alive as long as it is open.
    pub fn streams(&self) -> &[*mut ff::AVStream] {
        // SAFETY: after find_stream_info, `streams` holds `nb_streams` valid
        // pointers that live as long as the context.
        unsafe {
            let count = (*self.0).nb_streams as usize;
            if count == 0 {
                return &[];
            }
            std::slice::from_raw_parts((*self.0).streams, count)
        }
    }
}

/// A set of options for FFmpeg; what it does not use is freed here.
struct Dictionary(*mut ff::AVDictionary);

impl Dictionary {
    fn new(entries: &[(&str, &str)]) -> Result<Self, String> {
        let mut dictionary = Self(ptr::null_mut());
        for (key, value) in entries {
            let key = CString::new(*key).map_err(|_| "opción con un byte nulo")?;
            let value = CString::new(*value).map_err(|_| "opción con un byte nulo")?;
            // SAFETY: both strings live through the call, which copies them.
            let ret =
                unsafe { ff::av_dict_set(&mut dictionary.0, key.as_ptr(), value.as_ptr(), 0) };
            check(ret, "av_dict_set")?;
        }
        Ok(dictionary)
    }
}

impl Drop for Dictionary {
    fn drop(&mut self) {
        // SAFETY: null or our own dictionary.
        unsafe { ff::av_dict_free(&mut self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_media::{peak_growth_mib, sample, working_set_bytes};

    #[test]
    #[ignore = "needs bench/media (tools/media_tests.ps1)"]
    fn opening_and_closing_a_file_2000_times_keeps_the_memory() {
        let path = sample("h264_1080p30.mp4");
        let open = || drop(FormatCtx::open(path.as_os_str(), &[]).unwrap());
        // The first opens load what stays loaded.
        (0..100).for_each(|_| open());
        // A reading every 10 opens.
        let readings: Vec<u64> = (0..200)
            .map(|_| {
                (0..10).for_each(|_| open());
                working_set_bytes()
            })
            .collect();
        let grown = peak_growth_mib(&readings[..50], &readings[150..]);
        eprintln!("working set: the last 500 opens peak {grown:+.2} MiB over the first 500");
        assert!(grown <= 5.0, "grew {grown:.2} MiB");
    }
}
