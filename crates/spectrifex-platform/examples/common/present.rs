//! The presentation the probe tries: a flip model swapchain on a window, fed by the
//! fixed function video processor straight from the decoder's textures.

use std::collections::HashMap;
use std::mem::ManuallyDrop;

use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_UNSPECIFIED, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_RATIONAL,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::WaitForSingleObject;

use crate::capabilities::adapter_of;

/// A size in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// The video processor for one video size, and what its calls need.
pub struct Processor {
    pub device: ID3D11VideoDevice,
    context: ID3D11VideoContext1,
    pub enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    /// One view per slice of the decoder's texture array.
    views: HashMap<(usize, u32), ID3D11VideoProcessorInputView>,
}

impl Processor {
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        video: Size,
        output: Size,
    ) -> Result<Self, String> {
        let failed = |what: &str, e: windows::core::Error| format!("{what} failed: {e}");
        let video_device: ID3D11VideoDevice =
            device.cast().map_err(|e| failed("ID3D11VideoDevice", e))?;
        let video_context: ID3D11VideoContext1 = context
            .cast()
            .map_err(|e| failed("ID3D11VideoContext1", e))?;
        let rate = DXGI_RATIONAL {
            Numerator: 30,
            Denominator: 1,
        };
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: video.width,
            InputHeight: video.height,
            OutputFrameRate: rate,
            OutputWidth: output.width,
            OutputHeight: output.height,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: a complete descriptor that lives during the call.
        let enumerator = unsafe { video_device.CreateVideoProcessorEnumerator(&desc) }
            .map_err(|e| failed("CreateVideoProcessorEnumerator", e))?;
        // SAFETY: the enumerator just made; index 0 is the first rate conversion.
        let processor = unsafe { video_device.CreateVideoProcessor(&enumerator, 0) }
            .map_err(|e| failed("CreateVideoProcessor", e))?;
        // SAFETY: setting the state of our own processor.
        unsafe {
            video_context.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            video_context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            // The decoder's texture is the coded size (1080 lines come as 1088).
            let visible = RECT {
                left: 0,
                top: 0,
                right: video.width as i32,
                bottom: video.height as i32,
            };
            video_context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&visible));
        }
        Ok(Self {
            device: video_device,
            context: video_context,
            enumerator,
            processor,
            views: HashMap::new(),
        })
    }

    /// The input view of one slice of a decoder texture.
    fn input_view(
        &mut self,
        texture: &ID3D11Texture2D,
        slice: u32,
    ) -> Result<ID3D11VideoProcessorInputView, String> {
        let key = (texture.as_raw() as usize, slice);
        if let Some(view) = self.views.get(&key) {
            return Ok(view.clone());
        }
        let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: slice,
                },
            },
        };
        let mut view = None;
        // SAFETY: a live texture and enumerator, and an out pointer for the view.
        unsafe {
            self.device.CreateVideoProcessorInputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .map_err(|e| format!("CreateVideoProcessorInputView failed: {e}"))?;
        let view = view.ok_or("no input view")?;
        self.views.insert(key, view.clone());
        Ok(view)
    }
}

/// The swapchain of a window. The output view is made again after each resize.
pub struct Screen {
    swapchain: IDXGISwapChain2,
    latency: HANDLE,
    output: Option<ID3D11VideoProcessorOutputView>,
    pub size: Size,
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: the waitable handle is ours to close, once. A failure changes nothing
        // at the end of a probe.
        let _ = unsafe { CloseHandle(self.latency) };
    }
}

const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

impl Screen {
    pub fn new(device: &ID3D11Device, window: HWND, size: Size) -> Result<Self, String> {
        // SAFETY: the adapter of a live device has a DXGI factory as its parent.
        let factory: IDXGIFactory2 = unsafe { adapter_of(device)?.GetParent() }
            .map_err(|e| format!("no IDXGIFactory2: {e}"))?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.width,
            Height: size.height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
            Flags: FLAGS.0 as u32,
            ..Default::default()
        };
        // SAFETY: a live device and window, and a complete descriptor.
        let swapchain =
            unsafe { factory.CreateSwapChainForHwnd(device, window, &desc, None, None) }
                .map_err(|e| format!("CreateSwapChainForHwnd failed: {e}"))?;
        let swapchain: IDXGISwapChain2 = swapchain
            .cast()
            .map_err(|e| format!("no IDXGISwapChain2: {e}"))?;
        // SAFETY: the swapchain was made with the waitable object flag.
        let latency = unsafe {
            swapchain
                .SetMaximumFrameLatency(1)
                .map_err(|e| format!("SetMaximumFrameLatency failed: {e}"))?;
            swapchain.GetFrameLatencyWaitableObject()
        };
        Ok(Self {
            swapchain,
            latency,
            output: None,
            size,
        })
    }

    pub fn resize(&mut self, size: Size) -> Result<(), String> {
        // The view holds the back buffer, which must be free to resize it.
        self.output = None;
        self.size = size;
        // SAFETY: nothing holds a back buffer now. 0 and unknown keep count and format.
        unsafe {
            self.swapchain.ResizeBuffers(
                0,
                size.width,
                size.height,
                windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN,
                FLAGS,
            )
        }
        .map_err(|e| format!("ResizeBuffers failed: {e}"))
    }

    fn output_view(
        &mut self,
        processor: &Processor,
    ) -> Result<ID3D11VideoProcessorOutputView, String> {
        if let Some(view) = &self.output {
            return Ok(view.clone());
        }
        // SAFETY: buffer 0 of a flip swapchain is the one to draw on.
        let buffer: ID3D11Texture2D =
            unsafe { self.swapchain.GetBuffer(0) }.map_err(|e| format!("GetBuffer failed: {e}"))?;
        let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            Anonymous: Default::default(),
        };
        let mut view = None;
        // SAFETY: the back buffer and the enumerator are live; mip 0 is the zeroed union.
        unsafe {
            processor.device.CreateVideoProcessorOutputView(
                &buffer,
                &processor.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .map_err(|e| format!("CreateVideoProcessorOutputView failed: {e}"))?;
        let view = view.ok_or("no output view")?;
        self.output = Some(view.clone());
        Ok(view)
    }

    /// Waits for the swapchain to take a frame, draws one slice letterboxed and
    /// presents it.
    pub fn show(
        &mut self,
        processor: &mut Processor,
        texture: &ID3D11Texture2D,
        slice: u32,
        video: Size,
    ) -> Result<(), String> {
        // SAFETY: our own waitable object; the timeout keeps a stuck chain from hanging.
        unsafe { WaitForSingleObject(self.latency, 1000) };
        let input = processor.input_view(texture, slice)?;
        let output = self.output_view(processor)?;
        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(input)),
            ..Default::default()
        }];
        // SAFETY: live views of this processor's enumerator.
        let drawn = unsafe {
            processor.context.VideoProcessorSetStreamDestRect(
                &processor.processor,
                0,
                true,
                Some(&letterbox(video, self.size)),
            );
            processor
                .context
                .VideoProcessorBlt(&processor.processor, &output, 0, &streams)
        };
        // SAFETY: the reference put in the array is released here, once.
        unsafe { ManuallyDrop::drop(&mut streams[0].pInputSurface) };
        drawn.map_err(|e| format!("VideoProcessorBlt failed: {e}"))?;
        // SAFETY: a live swapchain with the frame drawn.
        unsafe { self.swapchain.Present(1, DXGI_PRESENT(0)) }
            .ok()
            .map_err(|e| format!("Present failed: {e}"))
    }
}

/// The largest centred rectangle of the video's shape inside the window.
fn letterbox(video: Size, window: Size) -> RECT {
    let (vw, vh) = (u64::from(video.width), u64::from(video.height));
    let (ww, wh) = (u64::from(window.width), u64::from(window.height));
    let (width, height) = if ww * vh <= wh * vw {
        (ww, ww * vh / vw.max(1))
    } else {
        (wh * vw / vh.max(1), wh)
    };
    let (left, top) = (((ww - width) / 2) as i32, ((wh - height) / 2) as i32);
    RECT {
        left,
        top,
        right: left + width as i32,
        bottom: top + height as i32,
    }
}
