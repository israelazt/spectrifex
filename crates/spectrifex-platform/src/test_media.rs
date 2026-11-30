//! What the tests that need the test clips or the machine share. They are
//! `#[ignore]`: `tools/media_tests.ps1` runs them on a PC with a GPU, after
//! `tools/make_media.ps1` made the clips.

use std::path::PathBuf;

use windows::core::Interface;
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter3, IDXGIDevice, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

use crate::gpu::Gpu;

/// A test clip of `bench/media`.
pub fn sample(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../bench/media")
        .join(name);
    assert!(
        path.is_file(),
        "{name} is missing: run tools/make_media.ps1"
    );
    path
}

/// The memory this process holds in RAM.
pub fn working_set_bytes() -> u64 {
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    // SAFETY: the pseudo handle of this process and a structure of the size said.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    assert!(ok.as_bool(), "GetProcessMemoryInfo failed");
    counters.WorkingSetSize as u64
}

/// The memory of the graphics card this process holds.
pub fn video_memory_bytes(gpu: &Gpu) -> u64 {
    let device: IDXGIDevice = gpu.device.cast().unwrap();
    // SAFETY: a live device.
    let adapter: IDXGIAdapter3 = unsafe { device.GetAdapter() }.unwrap().cast().unwrap();
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: a live adapter and an out pointer to the structure it fills.
    unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.unwrap();
    info.CurrentUsage
}

/// How many handles this process holds open.
pub fn handle_count() -> u64 {
    let mut count = 0;
    // SAFETY: the pseudo handle of this process and an out pointer.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
    u64::from(count)
}

/// The highest of the readings. Working memory goes up and down by steps as the
/// allocator works, so a leak shows in the highest ones, not between two.
pub fn peak(readings: &[u64]) -> u64 {
    readings.iter().copied().max().unwrap_or(0)
}

/// How much higher `late` peaks than `early`, in MiB.
pub fn peak_growth_mib(early: &[u64], late: &[u64]) -> f64 {
    (peak(late) as f64 - peak(early) as f64) / (1024.0 * 1024.0)
}
