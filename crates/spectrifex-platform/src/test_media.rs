//! What the tests that need the test clips or the machine share. They are
//! `#[ignore]`: `tools/media_tests.ps1` runs them on a PC with a GPU, after
//! `tools/make_media.ps1` made the clips.

use std::path::PathBuf;

use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;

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
