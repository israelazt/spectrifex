//! Auto reset events: how one thread wakes another that waits on several
//! things at once.

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};

pub struct Event(HANDLE);

// SAFETY: an event handle may be set and waited on from any thread.
unsafe impl Send for Event {}
// SAFETY: see above.
unsafe impl Sync for Event {}

impl Event {
    pub fn new() -> Result<Self, String> {
        // SAFETY: no attributes and no name.
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(|e| format!("CreateEventW: {e}"))
    }

    pub fn set(&self) {
        // SAFETY: our own live handle. It can only fail for a bad handle.
        let _ = unsafe { SetEvent(self.0) };
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: ours, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Waits until one of `handles` is signalled and says which; `None` when the
/// wait itself failed.
pub fn wait_any(handles: &[HANDLE]) -> Option<usize> {
    // SAFETY: the callers pass live handles that outlive the wait.
    let woke = unsafe { WaitForMultipleObjects(handles, false, INFINITE) };
    let index = woke.0.checked_sub(WAIT_OBJECT_0.0)? as usize;
    (index < handles.len()).then_some(index)
}
