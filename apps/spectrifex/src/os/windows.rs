//! The program's own calls to Windows.

use std::path::PathBuf;
use std::sync::Arc;

use spectrifex_domain::ports::Host;
use spectrifex_domain::{log_error, media_files, texts};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, IShellItem, SIGDN_FILESYSPATH};
use winit::window::{Fullscreen, Window};

/// From now on, a DLL loaded by name is looked for in the program's folder and in
/// Windows' own, never in the current folder or the `PATH`: the program runs from
/// wherever it was installed, next to its own DLLs.
pub fn search_dlls_safely() -> Result<(), String> {
    // SAFETY: only a flag is passed; it changes how this process searches for DLLs.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
        .map_err(|e| format!("SetDefaultDllDirectories failed: {e}"))
}

/// What the player asks of the window that holds it.
pub struct WindowHost {
    window: Arc<Window>,
    /// The number Windows knows the window by.
    handle: isize,
}

impl WindowHost {
    pub fn new(window: Arc<Window>, handle: isize) -> Self {
        Self { window, handle }
    }
}

impl Host for WindowHost {
    fn set_full_screen(&mut self, on: bool) {
        self.window
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
    }

    fn pick_file(&mut self) -> Option<PathBuf> {
        let owner = HWND(self.handle as *mut std::ffi::c_void);
        match ask_for_file(owner) {
            Ok(chosen) => chosen,
            Err(error) => {
                log_error!("the dialog to open a file failed: {error}");
                None
            }
        }
    }

    fn show_cursor(&mut self, on: bool) {
        self.window.set_cursor_visible(on);
    }

    // Task 5.5.
    fn keep_display_awake(&mut self, _on: bool) {}
}

/// The system's dialog to open a file; `None` when the user closes it.
fn ask_for_file(owner: HWND) -> windows::core::Result<Option<PathBuf>> {
    // SAFETY: winit initialized COM on this thread, the window's, for drag and
    // drop.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }?;
    set_filters(&dialog)?;
    // SAFETY: a live dialog and the live window that owns it.
    if let Err(error) = unsafe { dialog.Show(Some(owner)) } {
        let closed = error.code() == ERROR_CANCELLED.to_hresult();
        return if closed { Ok(None) } else { Err(error) };
    }
    // SAFETY: the dialog closed with a choice.
    let item = unsafe { dialog.GetResult() }?;
    path_of(&item).map(Some)
}

fn set_filters(dialog: &IFileOpenDialog) -> windows::core::Result<()> {
    let names = [
        HSTRING::from(texts::MEDIA_FILTER),
        HSTRING::from(texts::ALL_FILES_FILTER),
    ];
    let patterns = [HSTRING::from(media_files::pattern()), HSTRING::from("*.*")];
    let filters: Vec<COMDLG_FILTERSPEC> = names
        .iter()
        .zip(&patterns)
        .map(|(name, pattern)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        })
        .collect();
    // SAFETY: the strings outlive the call, which copies them.
    unsafe { dialog.SetFileTypes(&filters) }
}

fn path_of(item: &IShellItem) -> windows::core::Result<PathBuf> {
    // SAFETY: a live item; the string it gives is freed below.
    let name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }?;
    // SAFETY: a null terminated string.
    let text = unsafe { name.to_string() };
    // SAFETY: allocated by the call above, copied already and freed once.
    unsafe { CoTaskMemFree(Some(name.0 as *const _)) };
    Ok(PathBuf::from(text?))
}
