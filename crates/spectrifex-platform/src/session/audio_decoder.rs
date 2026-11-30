//! The audio decoder and the converter to what the sound card takes. The mix to
//! fewer channels is `swresample`'s.

use std::ptr;

use spectrifex_domain::texts;
use spectrifex_ffmpeg_sys as ff;

use super::decoder::Received;
use crate::audio::MixFormat;
use crate::ffmpeg::{
    check, text, CodecCtx, Frame, Packet, Parameters, SwrCtx, END_OF_FILE, TRY_AGAIN,
};

pub struct AudioDecoder {
    context: CodecCtx,
}

impl AudioDecoder {
    pub fn open(parameters: &Parameters) -> Result<Self, String> {
        // SAFETY: the parameters of a stream, copied.
        let id = unsafe { (*parameters.as_ptr()).codec_id };
        // SAFETY: returns one of the static decoders, or null.
        let codec = unsafe { ff::avcodec_find_decoder(id) };
        if codec.is_null() {
            // SAFETY: returns a static string.
            let name = text(unsafe { ff::avcodec_get_name(id) });
            return Err(texts::unsupported_codec(&name));
        }
        let context = CodecCtx::for_codec(codec)?;
        // SAFETY: a context not yet open and the parameters of its stream.
        let ret =
            unsafe { ff::avcodec_parameters_to_context(context.as_ptr(), parameters.as_ptr()) };
        check(ret, "avcodec_parameters_to_context")?;
        // SAFETY: the context was allocated for this decoder.
        let ret = unsafe { ff::avcodec_open2(context.as_ptr(), codec, ptr::null_mut()) };
        check(ret, "avcodec_open2")?;
        Ok(Self { context })
    }

    /// Gives it a packet, or the end of the stream with `None`.
    pub fn send(&mut self, packet: Option<&Packet>) -> Result<(), String> {
        let raw = packet.map_or(ptr::null_mut(), Packet::as_ptr);
        // SAFETY: an open decoder and a live packet, or null for the end.
        let ret = unsafe { ff::avcodec_send_packet(self.context.as_ptr(), raw) };
        check(ret, "avcodec_send_packet").map(drop)
    }

    pub fn receive(&mut self) -> Result<Received, String> {
        let frame = Frame::new()?;
        // SAFETY: an open decoder and an empty frame of our own.
        let ret = unsafe { ff::avcodec_receive_frame(self.context.as_ptr(), frame.as_ptr()) };
        match ret {
            END_OF_FILE => Ok(Received::Drained),
            TRY_AGAIN => Ok(Received::NeedsInput),
            _ => check(ret, "avcodec_receive_frame").map(|_| Received::Frame(frame)),
        }
    }

    pub fn flush(&mut self) {
        // SAFETY: an open decoder.
        unsafe { ff::avcodec_flush_buffers(self.context.as_ptr()) };
    }
}

/// What the converter was built for: it is rebuilt when a frame differs.
#[derive(PartialEq, Eq, Clone, Copy)]
struct Input {
    format: i32,
    rate: i32,
    channels: i32,
}

pub struct Resampler {
    output: MixFormat,
    built: Option<(Input, SwrCtx)>,
    /// Reused for every frame.
    samples: Vec<f32>,
}

/// A channel layout of FFmpeg that frees what it allocated.
struct Layout(ff::AVChannelLayout);

impl Layout {
    fn empty() -> Self {
        // SAFETY: a channel layout of all zeros is the empty one.
        Self(unsafe { std::mem::zeroed() })
    }

    /// The usual layout of so many channels.
    fn usual(channels: i32) -> Self {
        let mut layout = Self::empty();
        // SAFETY: an empty layout to fill.
        unsafe { ff::av_channel_layout_default(&mut layout.0, channels) };
        layout
    }

    /// The speakers Windows names; FFmpeg numbers them the same way.
    fn of_speakers(speakers: u32, channels: i32) -> Self {
        if speakers.count_ones() as i32 != channels {
            return Self::usual(channels);
        }
        let mut layout = Self::empty();
        // SAFETY: an empty layout to fill.
        let ret = unsafe { ff::av_channel_layout_from_mask(&mut layout.0, u64::from(speakers)) };
        if ret < 0 {
            return Self::usual(channels);
        }
        layout
    }
}

impl Drop for Layout {
    fn drop(&mut self) {
        // SAFETY: initialized by one of the constructors.
        unsafe { ff::av_channel_layout_uninit(&mut self.0) };
    }
}

impl Resampler {
    pub fn new(output: MixFormat) -> Self {
        Self {
            output,
            built: None,
            samples: Vec::new(),
        }
    }

    /// Forgets the samples it holds back: what follows comes from elsewhere.
    pub fn reset(&mut self) {
        self.built = None;
    }

    /// The frame as interleaved floats at the rate and channels of the device.
    pub fn convert(&mut self, frame: &Frame) -> Result<&[f32], String> {
        // SAFETY: a decoded frame we own.
        let raw = unsafe { &*frame.as_ptr() };
        let input = Input {
            format: raw.format,
            rate: raw.sample_rate,
            channels: raw.ch_layout.nb_channels,
        };
        if !matches!(&self.built, Some((built, _)) if *built == input) {
            let converter = self.build(raw, input)?;
            self.built = Some((input, converter));
        }
        let Some((_, converter)) = &self.built else {
            return Err("sin conversor de audio".into());
        };
        let channels = usize::from(self.output.channels);
        // SAFETY: a built converter.
        let room = unsafe { ff::swr_get_out_samples(converter.as_ptr(), raw.nb_samples) };
        let room = usize::try_from(check(room, "swr_get_out_samples")?).unwrap_or(0);
        self.samples.resize(room * channels, 0.0);
        let mut out = [self.samples.as_mut_ptr().cast::<u8>()];
        // SAFETY: the output holds `room` interleaved frames; the input planes
        // are those of the frame, with the format the converter was built for.
        let written = unsafe {
            ff::swr_convert(
                converter.as_ptr(),
                out.as_mut_ptr(),
                room as i32,
                raw.extended_data as *mut *const u8,
                raw.nb_samples,
            )
        };
        let written = usize::try_from(check(written, "swr_convert")?).unwrap_or(0);
        self.samples.truncate(written * channels);
        Ok(&self.samples)
    }

    fn build(&self, frame: &ff::AVFrame, input: Input) -> Result<SwrCtx, String> {
        // Some files say how many channels there are but not which.
        let unnamed = frame.ch_layout.order == ff::AVChannelOrder_AV_CHANNEL_ORDER_UNSPEC;
        let usual = unnamed.then(|| Layout::usual(input.channels));
        let source = usual.as_ref().map_or(&frame.ch_layout, |l| &l.0);
        let channels = i32::from(self.output.channels);
        let target = Layout::of_speakers(self.output.speakers, channels);
        let mut converter = ptr::null_mut();
        // SAFETY: both layouts live through the call, which copies them.
        let ret = unsafe {
            ff::swr_alloc_set_opts2(
                &mut converter,
                &target.0,
                ff::AVSampleFormat_AV_SAMPLE_FMT_FLT,
                self.output.rate as i32,
                source,
                input.format,
                input.rate,
                0,
                ptr::null_mut(),
            )
        };
        // SAFETY: null or the converter just allocated, ours alone.
        let converter = unsafe { SwrCtx::from_raw(converter) };
        check(ret, "swr_alloc_set_opts2")?;
        let converter = converter.ok_or("sin conversor de audio")?;
        // SAFETY: a configured converter.
        check(unsafe { ff::swr_init(converter.as_ptr()) }, "swr_init")?;
        Ok(converter)
    }
}
