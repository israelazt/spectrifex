//! The Direct3D 11 device and the interfaces of it that are used.

use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11VideoContext1, ID3D11VideoDevice,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
};

// The video interfaces are the presenter's (task 5.2).
#[allow(dead_code)]
pub struct Gpu {
    pub device: ID3D11Device,
    /// The immediate context, protected: several threads use it.
    pub context: ID3D11DeviceContext,
    pub video_device: ID3D11VideoDevice,
    pub video_context: ID3D11VideoContext1,
}

// SAFETY: a Direct3D 11 device is free threaded, and its immediate context (the
// video context is the same object) is protected by ID3D10Multithread, turned
// on before anything else sees it.
unsafe impl Send for Gpu {}
// SAFETY: see above.
unsafe impl Sync for Gpu {}

impl Gpu {
    pub fn new() -> Result<Self, String> {
        let (device, context) = create_device()?;
        protect(&context)?;
        let video_device = device
            .cast()
            .map_err(|e| format!("la gráfica no tiene soporte de vídeo: {e}"))?;
        let video_context = context
            .cast()
            .map_err(|e| format!("la gráfica no tiene ID3D11VideoContext1: {e}"))?;
        Ok(Self {
            device,
            context,
            video_device,
            video_context,
        })
    }
}

fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
    let (mut device, mut context) = (None, None);
    // SAFETY: the out pointers live during the call and there is no software
    // module.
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
    .map_err(|e| format!("no se pudo usar la gráfica: {e}"))?;
    device
        .zip(context)
        .ok_or_else(|| "D3D11CreateDevice no dio un dispositivo".into())
}

fn protect(context: &ID3D11DeviceContext) -> Result<(), String> {
    let threads: ID3D10Multithread = context
        .cast()
        .map_err(|e| format!("sin ID3D10Multithread: {e}"))?;
    // SAFETY: a live interface of the context; the result is the previous state.
    let _ = unsafe { threads.SetMultithreadProtected(true) };
    Ok(())
}
