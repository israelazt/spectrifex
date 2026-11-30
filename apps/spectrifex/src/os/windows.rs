//! The program's own calls to Windows.

use windows::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
};

/// From now on, a DLL loaded by name is looked for in the program's folder and in
/// Windows' own, never in the current folder or the `PATH`: the program runs from
/// wherever it was installed, next to its own DLLs.
pub fn search_dlls_safely() -> Result<(), String> {
    // SAFETY: only a flag is passed; it changes how this process searches for DLLs.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
        .map_err(|e| format!("SetDefaultDllDirectories failed: {e}"))
}
