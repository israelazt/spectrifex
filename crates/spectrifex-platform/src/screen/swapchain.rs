//! The flip model swapchain of the window: what is presented. It keeps one
//! frame of latency and says when it can take the next one.

use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain2, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::Threading::WaitForSingleObject;

use crate::gpu::{Gpu, Target};

const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
/// A window nobody sees may never take the next frame: this long is waited.
const LATENCY_TIMEOUT_MS: u32 = 100;
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub struct Swapchain {
    chain: IDXGISwapChain2,
    latency: HANDLE,
    size: (u32, u32),
    /// The back buffer, taken again after each resize.
    back: Option<Target>,
}

// SAFETY: DXGI objects of a free threaded device; after it is made, only the
// present thread, its single owner, uses the swapchain.
unsafe impl Send for Swapchain {}

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |error| format!("pantalla, {what}: {error}")
}

impl Swapchain {
    /// `window` is the handle of a live window that outlives the swapchain.
    pub fn new(gpu: &Gpu, window: isize, size: (u32, u32)) -> Result<Self, String> {
        let window = HWND(window as *mut std::ffi::c_void);
        let size = (size.0.max(1), size.1.max(1));
        let chain = create_chain(gpu, window, size)?;
        // SAFETY: the swapchain was made with the waitable object flag.
        unsafe { chain.SetMaximumFrameLatency(1) }.map_err(failed("latencia"))?;
        // SAFETY: see above; the handle is ours to close.
        let latency = unsafe { chain.GetFrameLatencyWaitableObject() };
        Ok(Self {
            chain,
            latency,
            size,
            back: None,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The caller has dropped every view of the back buffer.
    pub fn resize(&mut self, size: (u32, u32)) -> Result<(), String> {
        self.back = None;
        // SAFETY: nothing holds a back buffer now; 0 and unknown keep the
        // count and the format.
        unsafe {
            self.chain
                .ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, FLAGS)
        }
        .map_err(failed("cambio de tamaño"))?;
        self.size = size;
        Ok(())
    }

    /// Waits until the swapchain takes a new frame.
    pub fn wait_for_room(&self) {
        // SAFETY: our own waitable object. Timing out only means trying anyway.
        let _ = unsafe { WaitForSingleObject(self.latency, LATENCY_TIMEOUT_MS) };
    }

    /// The buffer to draw the next frame on.
    pub fn back_buffer(&mut self) -> Result<&Target, String> {
        let back = match self.back.take() {
            Some(back) => back,
            None => Target::new(self.buffer()?, self.size),
        };
        Ok(self.back.insert(back))
    }

    fn buffer(&self) -> Result<ID3D11Texture2D, String> {
        // SAFETY: buffer 0 of a flip swapchain is the one to draw on.
        unsafe { self.chain.GetBuffer(0) }.map_err(failed("búfer"))
    }

    pub fn clear_black(&self, gpu: &Gpu) -> Result<(), String> {
        let buffer = self.buffer()?;
        let mut view: Option<ID3D11RenderTargetView> = None;
        // SAFETY: a live render target and an out pointer.
        unsafe {
            gpu.device
                .CreateRenderTargetView(&buffer, None, Some(&mut view))
        }
        .map_err(failed("vista"))?;
        if let Some(view) = &view {
            // SAFETY: the view just made, of our own back buffer.
            unsafe { gpu.context.ClearRenderTargetView(view, &BLACK) };
        }
        Ok(())
    }

    /// Shows what was drawn, at the next refresh.
    pub fn present(&self) -> Result<(), String> {
        // SAFETY: our own swapchain. A covered window answers with a success
        // code, not an error.
        unsafe { self.chain.Present(1, DXGI_PRESENT(0)) }
            .ok()
            .map_err(failed("presentar"))
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        // SAFETY: the waitable object is ours, closed once.
        let _ = unsafe { CloseHandle(self.latency) };
    }
}

fn create_chain(gpu: &Gpu, window: HWND, size: (u32, u32)) -> Result<IDXGISwapChain2, String> {
    let factory = factory(gpu)?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: size.0,
        Height: size.1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: FLAGS.0 as u32,
        ..Default::default()
    };
    // SAFETY: a live device and window, and a complete descriptor.
    let chain = unsafe { factory.CreateSwapChainForHwnd(&gpu.device, window, &desc, None, None) }
        .map_err(failed("swapchain"))?;
    // SAFETY: the window of the swapchain just made. Full screen is the
    // program's, without a change of display mode.
    unsafe { factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER) }
        .map_err(failed("Alt+Intro"))?;
    chain.cast().map_err(failed("IDXGISwapChain2"))
}

/// The factory the device was made by.
fn factory(gpu: &Gpu) -> Result<IDXGIFactory2, String> {
    let device: IDXGIDevice = gpu.device.cast().map_err(failed("IDXGIDevice"))?;
    // SAFETY: a live device; its adapter's parent is the factory.
    unsafe { device.GetAdapter().and_then(|a| a.GetParent()) }.map_err(failed("fábrica DXGI"))
}
