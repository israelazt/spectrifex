//! Where the program keeps what it writes: the only place it writes to.

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// `%LOCALAPPDATA%\Fexarium\Spectrifex`, the `data_dirs` of `fexarium.json`.
/// It may not exist yet.
pub fn data_folder() -> Result<PathBuf, String> {
    // SAFETY: the identifier is a constant of the system, and the current user
    // is asked for (no token).
    let found = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }
        .map_err(|e| format!("Windows no dice dónde está LocalAppData: {e}"))?;
    // SAFETY: on success the pointer is a null terminated string.
    let text = unsafe { found.to_string() };
    // SAFETY: the string was allocated by the call above and is freed once,
    // after it was copied.
    unsafe { CoTaskMemFree(Some(found.0 as *const _)) };
    let local = text.map_err(|e| format!("la ruta de LocalAppData no es válida: {e}"))?;
    Ok(PathBuf::from(local).join("Fexarium").join("Spectrifex"))
}
