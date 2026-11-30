//! What the probe of presentation asks the system without drawing: the formats the
//! video processor takes, the overlay planes of each monitor and whether the
//! composition swapchain is there.

use windows::core::Interface;
use windows::Win32::Graphics::CompositionSwapchain::{
    CreatePresentationFactory, IPresentationFactory,
};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11VideoProcessorEnumerator, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_TYPE, DXGI_COLOR_SPACE_YCBCR_STUDIO_G2084_LEFT_P2020,
    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P2020, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    DXGI_FORMAT, DXGI_FORMAT_NV12, DXGI_FORMAT_P010,
};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice, IDXGIOutput3, IDXGIOutput4};

const FORMATS: [(&str, DXGI_FORMAT); 2] = [("NV12", DXGI_FORMAT_NV12), ("P010", DXGI_FORMAT_P010)];

/// The format and colour space pairs a video overlay would be asked to show.
const OVERLAY_COLOURS: [(&str, DXGI_FORMAT, DXGI_COLOR_SPACE_TYPE); 3] = [
    (
        "NV12 BT.709",
        DXGI_FORMAT_NV12,
        DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    ),
    (
        "P010 BT.2020",
        DXGI_FORMAT_P010,
        DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P2020,
    ),
    (
        "P010 BT.2020 PQ",
        DXGI_FORMAT_P010,
        DXGI_COLOR_SPACE_YCBCR_STUDIO_G2084_LEFT_P2020,
    ),
];

pub fn adapter_of(device: &ID3D11Device) -> Result<IDXGIAdapter, String> {
    let dxgi: IDXGIDevice = device.cast().map_err(|e| format!("no IDXGIDevice: {e}"))?;
    // SAFETY: a live DXGI device.
    unsafe { dxgi.GetAdapter() }.map_err(|e| format!("GetAdapter failed: {e}"))
}

pub fn report(device: &ID3D11Device, processor: &ID3D11VideoProcessorEnumerator) {
    for (name, format) in FORMATS {
        // SAFETY: a live enumerator.
        match unsafe { processor.CheckVideoProcessorFormat(format) } {
            Ok(flags) => {
                let input = flags & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT.0 as u32 != 0;
                println!("video processor input {name}: {}", yes_no(input));
            }
            Err(error) => println!("video processor input {name}: error {error}"),
        }
    }
    if let Err(error) = overlays(device) {
        println!("overlays: {error}");
    }
    println!("composition swapchain: {}", composition(device));
}

/// One line per monitor, format and colour space.
fn overlays(device: &ID3D11Device) -> Result<(), String> {
    let adapter = adapter_of(device)?;
    for index in 0.. {
        // SAFETY: a live adapter; it fails past the last output.
        let Ok(output) = (unsafe { adapter.EnumOutputs(index) }) else {
            break;
        };
        // SAFETY: a live output.
        let desc = unsafe { output.GetDesc() }.map_err(|e| format!("GetDesc failed: {e}"))?;
        let end = desc.DeviceName.iter().position(|&c| c == 0).unwrap_or(32);
        let name = String::from_utf16_lossy(&desc.DeviceName[..end]);
        let area = desc.DesktopCoordinates;
        let size = format!("{}x{}", area.right - area.left, area.bottom - area.top);
        let three: IDXGIOutput3 = output.cast().map_err(|e| format!("no IDXGIOutput3: {e}"))?;
        for (format_name, format) in FORMATS {
            // SAFETY: a live output and device.
            let flags = unsafe { three.CheckOverlaySupport(format, device) };
            println!("{name} {size} overlay {format_name}: {}", answer(flags));
        }
        let four: IDXGIOutput4 = output.cast().map_err(|e| format!("no IDXGIOutput4: {e}"))?;
        for (colour_name, format, space) in OVERLAY_COLOURS {
            // SAFETY: a live output and device.
            let flags = unsafe { four.CheckOverlayColorSpaceSupport(format, space, device) };
            println!(
                "{name} {size} overlay colour {colour_name}: {}",
                answer(flags)
            );
        }
    }
    Ok(())
}

/// The raw support flags: 0 is "no".
fn answer(flags: windows::core::Result<u32>) -> String {
    match flags {
        Ok(0) => "no (flags 0)".into(),
        Ok(flags) => format!("yes (flags {flags:#x})"),
        Err(error) => format!("error {error}"),
    }
}

fn composition(device: &ID3D11Device) -> String {
    // SAFETY: the device is live; the factory comes back with its own reference.
    let factory: windows::core::Result<IPresentationFactory> =
        unsafe { CreatePresentationFactory(device) };
    match factory {
        // SAFETY: a live factory.
        Ok(factory) => yes_no(unsafe { factory.IsPresentationSupported() } != 0).into(),
        Err(error) => format!("no (CreatePresentationFactory: {error})"),
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}
