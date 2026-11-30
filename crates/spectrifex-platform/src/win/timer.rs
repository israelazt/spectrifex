//! A waitable timer of high resolution: how a thread sleeps until the moment of
//! a frame without waking before, and without raising the system's tick.

use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimerEx,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};

pub struct Timer(HANDLE);

// SAFETY: a timer handle may be set and waited on from any thread.
unsafe impl Send for Timer {}

impl Timer {
    pub fn new() -> Result<Self, String> {
        // SAFETY: no attributes and no name.
        unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .map(Self)
        .map_err(|e| format!("CreateWaitableTimerExW: {e}"))
    }

    /// Signals once, `after` from now.
    pub fn set(&self, after: Duration) -> Result<(), String> {
        // In units of 100 ns; negative means from now.
        let due = -i64::try_from(after.as_nanos() / 100).unwrap_or(i64::MAX);
        // SAFETY: our own timer and a due time that lives through the call; no
        // period, completion routine or wake context.
        unsafe { SetWaitableTimerEx(self.0, &due, 0, None, None, None, 0) }
            .map_err(|e| format!("SetWaitableTimerEx: {e}"))
    }

    pub fn cancel(&self) {
        // SAFETY: our own live timer. It can only fail for a bad handle.
        let _ = unsafe { CancelWaitableTimer(self.0) };
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        // SAFETY: ours, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}
