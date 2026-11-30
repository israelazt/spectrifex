//! What the probes that decode share: a Direct3D 11 device of our own and a video
//! decoder that uses D3D11VA on that device, or the CPU when the codec cannot.

use std::ffi::c_void;
use std::ptr;

use spectrifex_ffmpeg_sys as ff;
use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
};

use crate::common::{check, text, Input};

/// FFmpeg's `AVERROR_EOF` and `AVERROR(EAGAIN)`: macros, so bindgen leaves them out.
const END_OF_FILE: i32 = -i32::from_le_bytes(*b"EOF ");
const TRY_AGAIN: i32 = -11;

/// The device the probes decode (and draw) on, with its immediate context protected
/// against use from several threads: FFmpeg decodes on it too.
pub fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
    let (mut device, mut context) = (None, None);
    // SAFETY: the out pointers live during the call and there is no software module.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;
    let (Some(device), Some(context)) = (device, context) else {
        return Err("D3D11CreateDevice returned no device".into());
    };
    let threads: ID3D10Multithread = context
        .cast()
        .map_err(|e| format!("no ID3D10Multithread: {e}"))?;
    // SAFETY: a live interface of the context; the return value is the previous state.
    let _ = unsafe { threads.SetMultithreadProtected(true) };
    Ok((device, context))
}

/// A video decoder over the first video stream of a file. Everything it owns is
/// freed on drop.
pub struct Decoder {
    input: Input,
    stream: i32,
    context: *mut ff::AVCodecContext,
    hardware: *mut ff::AVBufferRef,
    packet: *mut ff::AVPacket,
    frame: *mut ff::AVFrame,
    /// The name of the FFmpeg decoder in use.
    pub name: String,
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: each pointer is null or was allocated by FFmpeg and is freed only
        // here; these functions accept null.
        unsafe {
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.context);
            ff::av_buffer_unref(&mut self.hardware);
        }
    }
}

impl Decoder {
    pub fn open(path: &str, device: &ID3D11Device) -> Result<Self, String> {
        let input = Input::open(path)?;
        let mut codec: *const ff::AVCodec = ptr::null();
        // SAFETY: an open context; `codec` receives a static decoder.
        let stream = unsafe {
            ff::av_find_best_stream(
                input.0,
                ff::AVMediaType_AVMEDIA_TYPE_VIDEO,
                -1,
                -1,
                &mut codec,
                0,
            )
        };
        check(stream, "av_find_best_stream (video)")?;
        let mut decoder = Self {
            input,
            stream,
            context: ptr::null_mut(),
            hardware: ptr::null_mut(),
            // SAFETY: plain allocations; null is checked below.
            packet: unsafe { ff::av_packet_alloc() },
            frame: unsafe { ff::av_frame_alloc() },
            // SAFETY: `codec` is the static decoder just returned.
            name: text(unsafe { (*codec).name }),
        };
        // SAFETY: `codec` is a valid decoder.
        decoder.context = unsafe { ff::avcodec_alloc_context3(codec) };
        if decoder.context.is_null() || decoder.packet.is_null() || decoder.frame.is_null() {
            return Err("FFmpeg could not allocate the decoder".into());
        }
        decoder.configure(codec, device)?;
        Ok(decoder)
    }

    fn configure(
        &mut self,
        codec: *const ff::AVCodec,
        device: &ID3D11Device,
    ) -> Result<(), String> {
        let stream = self.input.streams()[self.stream as usize];
        // SAFETY: a stream of the open file and the context just allocated.
        let ret = unsafe { ff::avcodec_parameters_to_context(self.context, (*stream).codecpar) };
        check(ret, "avcodec_parameters_to_context")?;
        if has_d3d11va(codec) {
            self.hardware = hardware_device(device)?;
            // SAFETY: the context is not open yet; it takes its own reference.
            unsafe {
                (*self.context).hw_device_ctx = ff::av_buffer_ref(self.hardware);
                (*self.context).get_format = Some(pick_d3d11);
                (*self.context).extra_hw_frames = 4;
            }
        } else {
            // SAFETY: the context is not open yet. 0 = as many threads as the CPU has.
            unsafe { (*self.context).thread_count = 0 };
        }
        // SAFETY: the context was allocated for this codec.
        let ret = unsafe { ff::avcodec_open2(self.context, codec, ptr::null_mut()) };
        check(ret, "avcodec_open2")
    }

    /// The next decoded frame, valid until the next call; `None` at the end.
    pub fn next_frame(&mut self) -> Result<Option<*const ff::AVFrame>, String> {
        loop {
            // SAFETY: an open decoder and our own frame (receive unreferences it first).
            let ret = unsafe { ff::avcodec_receive_frame(self.context, self.frame) };
            match ret {
                0 => return Ok(Some(self.frame)),
                END_OF_FILE => return Ok(None),
                TRY_AGAIN => self.feed()?,
                _ => check(ret, "avcodec_receive_frame")?,
            }
        }
    }

    /// Gives the decoder the next packet of the video stream, or the end of it.
    fn feed(&mut self) -> Result<(), String> {
        loop {
            // SAFETY: an open file and our own packet.
            let read = unsafe { ff::av_read_frame(self.input.0, self.packet) };
            if read == END_OF_FILE {
                // SAFETY: a null packet asks the decoder to hand out what it holds.
                let ret = unsafe { ff::avcodec_send_packet(self.context, ptr::null()) };
                return check(ret, "avcodec_send_packet (end)");
            }
            check(read, "av_read_frame")?;
            // SAFETY: the packet was just filled; it is released after being sent.
            let sent = unsafe {
                let ours = (*self.packet).stream_index == self.stream;
                let sent = ours.then(|| ff::avcodec_send_packet(self.context, self.packet));
                ff::av_packet_unref(self.packet);
                sent
            };
            if let Some(ret) = sent {
                return check(ret, "avcodec_send_packet");
            }
        }
    }
}

/// Whether the decoder can use a D3D11VA device at all.
fn has_d3d11va(codec: *const ff::AVCodec) -> bool {
    (0..)
        // SAFETY: a static decoder; the function returns null past its last entry.
        .map(|index| unsafe { ff::avcodec_get_hw_config(codec, index).as_ref() })
        .take_while(Option::is_some)
        .flatten()
        .any(|config| {
            config.device_type == ff::AVHWDeviceType_AV_HWDEVICE_TYPE_D3D11VA
                && config.methods & ff::AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX != 0
        })
}

/// FFmpeg's D3D11VA device wrapped around ours.
fn hardware_device(device: &ID3D11Device) -> Result<*mut ff::AVBufferRef, String> {
    // SAFETY: allocates an empty hardware device of this type.
    let mut buffer =
        unsafe { ff::av_hwdevice_ctx_alloc(ff::AVHWDeviceType_AV_HWDEVICE_TYPE_D3D11VA) };
    if buffer.is_null() {
        return Err("av_hwdevice_ctx_alloc failed".into());
    }
    // SAFETY: for this type `hwctx` is an AVD3D11VADeviceContext. FFmpeg releases the
    // reference it is given when it frees the context, so it gets its own (clone is
    // AddRef, into_raw gives the ownership away).
    let ret = unsafe {
        let generic = (*buffer).data.cast::<ff::AVHWDeviceContext>();
        let d3d11 = (*generic).hwctx.cast::<ff::AVD3D11VADeviceContext>();
        (*d3d11).device = device.clone().into_raw().cast::<c_void>();
        ff::av_hwdevice_ctx_init(buffer)
    };
    if let Err(error) = check(ret, "av_hwdevice_ctx_init") {
        // SAFETY: our only reference.
        unsafe { ff::av_buffer_unref(&mut buffer) };
        return Err(error);
    }
    Ok(buffer)
}

/// Chooses D3D11 frames when the decoder offers them, else the first software format.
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
        // SAFETY: the entry just read was not the terminator.
        next = unsafe { next.add(1) };
    }
    // SAFETY: the arguments FFmpeg gave us.
    unsafe { ff::avcodec_default_get_format(context, formats) }
}
