//! What the threads of a session share to be told to stop.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct Control {
    stopping: AtomicBool,
}

impl Control {
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }
}
