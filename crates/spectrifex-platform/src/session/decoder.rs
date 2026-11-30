//! The video decoder: in the GPU with D3D11VA on our own device, and in the
//! processor for what the GPU cannot.

use std::ffi::c_void;
use std::ptr;

use spectrifex_domain::media::DecodePath;
use spectrifex_domain::texts;
use spectrifex_ffmpeg_sys as ff;
use windows::core::Interface;

use crate::ffmpeg::{
    check, text, BufferRef, CodecCtx, Frame, Packet, Parameters, END_OF_FILE, TRY_AGAIN,
};
use crate::gpu::Gpu;

/// The surfaces the decoder needs beyond its own: the ones queued and on screen.
const EXTRA_SURFACES: i32 = 6;

/// What a decoder gives when asked.
pub enum Received {
    Frame(Frame),
    NeedsInput,
    /// Everything came out after the end was sent.
    Drained,
}

pub struct VideoDecoder {
    context: CodecCtx,
    /// The name of the FFmpeg decoder in use.
    name: String,
    hardware: Hardware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hardware {
    Used,
    /// `--software`.
    NotWanted,
    /// This decoder has no way to use D3D11VA.
    NoSuchDecoder,
}

impl VideoDecoder {
    pub fn open(parameters: &Parameters, gpu: &Gpu, software: bool) -> Result<Self, String> {
        // SAFETY: the parameters of a stream, copied.
        let id = unsafe { (*parameters.as_ptr()).codec_id };
        // SAFETY: returns one of the static decoders, or null.
        let codec = unsafe { ff::avcodec_find_decoder(id) };
        if codec.is_null() {
            // SAFETY: returns a static string.
            return Err(texts::unsupported_codec(&text(unsafe {
                ff::avcodec_get_name(id)
            })));
        }
        let context = CodecCtx::for_codec(codec)?;
        // SAFETY: a context not yet open and the parameters of its stream.
        let ret =
            unsafe { ff::avcodec_parameters_to_context(context.as_ptr(), parameters.as_ptr()) };
        check(ret, "avcodec_parameters_to_context")?;
        let hardware = if software {
            Hardware::NotWanted
        } else if has_d3d11va(codec) {
            Hardware::Used
        } else {
            Hardware::NoSuchDecoder
        };
        if hardware == Hardware::Used {
            use_gpu(&context, gpu)?;
        } else {
            // SAFETY: not open yet. 0 = as many threads as the processor has.
            unsafe { (*context.as_ptr()).thread_count = 0 };
        }
        // SAFETY: the context was allocated for this decoder.
        let ret = unsafe { ff::avcodec_open2(context.as_ptr(), codec, ptr::null_mut()) };
        check(ret, "avcodec_open2")?;
        Ok(Self {
            context,
            // SAFETY: the static decoder found above.
            name: text(unsafe { (*codec).name }),
            hardware,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where a frame was decoded, and why not in the GPU.
    pub fn path_of(&self, frame: &Frame) -> DecodePath {
        if is_hardware(frame) {
            return DecodePath::Hardware;
        }
        let reason = match self.hardware {
            Hardware::NotWanted => "pedido por software".into(),
            Hardware::NoSuchDecoder => format!("{} no decodifica en la GPU", self.name),
            Hardware::Used => "la GPU no admite este vídeo".into(),
        };
        DecodePath::Software { reason }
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

    /// Forgets what it holds: the next packet comes from somewhere else.
    pub fn flush(&mut self) {
        // SAFETY: an open decoder.
        unsafe { ff::avcodec_flush_buffers(self.context.as_ptr()) };
    }
}

pub fn is_hardware(frame: &Frame) -> bool {
    // SAFETY: a frame we own.
    unsafe { (*frame.as_ptr()).format == ff::AVPixelFormat_AV_PIX_FMT_D3D11 }
}

/// Whether the decoder can use a D3D11VA device at all.
fn has_d3d11va(codec: *const ff::AVCodec) -> bool {
    (0..)
        // SAFETY: a static decoder; the function gives null past its last entry.
        .map(|index| unsafe { ff::avcodec_get_hw_config(codec, index).as_ref() })
        .map_while(|config| config)
        .any(|config| {
            config.device_type == ff::AVHWDeviceType_AV_HWDEVICE_TYPE_D3D11VA
                && config.methods & ff::AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX != 0
        })
}

fn use_gpu(context: &CodecCtx, gpu: &Gpu) -> Result<(), String> {
    let device = hardware_device(gpu)?;
    // SAFETY: the context is not open yet; it takes its own reference of the
    // device and frees it with itself.
    unsafe {
        let raw = context.as_ptr();
        (*raw).hw_device_ctx = ff::av_buffer_ref(device.as_ptr());
        (*raw).get_format = Some(pick_d3d11);
        (*raw).extra_hw_frames = EXTRA_SURFACES;
    }
    Ok(())
}

/// FFmpeg's D3D11VA device around ours.
fn hardware_device(gpu: &Gpu) -> Result<BufferRef, String> {
    // SAFETY: an empty hardware device of this type, which nobody else holds.
    let buffer = unsafe {
        BufferRef::from_raw(ff::av_hwdevice_ctx_alloc(
            ff::AVHWDeviceType_AV_HWDEVICE_TYPE_D3D11VA,
        ))
    }
    .ok_or("av_hwdevice_ctx_alloc falló")?;
    // SAFETY: for this type `hwctx` is an AVD3D11VADeviceContext. FFmpeg
    // releases the reference it is given when it frees the context, so it gets
    // its own: clone is AddRef and into_raw gives the ownership away.
    let ret = unsafe {
        let generic = (*buffer.as_ptr()).data.cast::<ff::AVHWDeviceContext>();
        let d3d11 = (*generic).hwctx.cast::<ff::AVD3D11VADeviceContext>();
        (*d3d11).device = gpu.device.clone().into_raw().cast::<c_void>();
        ff::av_hwdevice_ctx_init(buffer.as_ptr())
    };
    check(ret, "av_hwdevice_ctx_init")?;
    Ok(buffer)
}

/// Chooses D3D11 frames when the decoder offers them, else a software format.
unsafe extern "C" fn pick_d3d11(
    context: *mut ff::AVCodecContext,
    formats: *const ff::AVPixelFormat,
) -> ff::AVPixelFormat {
    let mut next = formats;
    // SAFETY: FFmpeg passes a list that ends in AV_PIX_FMT_NONE.
    while unsafe { *next } != ff::AVPixelFormat_AV_PIX_FMT_NONE {
        // SAFETY: not past the end of the list yet.
        if unsafe { *next } == ff::AVPixelFormat_AV_PIX_FMT_D3D11 {
            return ff::AVPixelFormat_AV_PIX_FMT_D3D11;
        }
        // SAFETY: the entry just read was not the end.
        next = unsafe { next.add(1) };
    }
    // SAFETY: the arguments FFmpeg gave us.
    unsafe { ff::avcodec_default_get_format(context, formats) }
}
