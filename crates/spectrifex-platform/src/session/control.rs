//! What the threads of a session share: whether to stop, which seek is the
//! current one and what they have to tell.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use spectrifex_domain::media::{MediaTime, PlaybackStats};
use spectrifex_domain::ports::SessionEvent;

/// Called when there is news, to wake the thread of the window.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// A thread that panicked leaves these usable: each holds plain data.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A seek: where to, and whether to that very frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeekRequest {
    pub serial: u64,
    pub target: MediaTime,
    pub exact: bool,
}

pub struct Control {
    stopping: AtomicBool,
    /// The serial of the latest seek: what belongs to an older one is thrown
    /// away.
    serial: AtomicU64,
    seek: Mutex<SeekRequest>,
    news: Mutex<Vec<SessionEvent>>,
    pub stats: Mutex<PlaybackStats>,
    waker: Waker,
}

impl Control {
    pub fn new(waker: Waker) -> Self {
        Self {
            stopping: AtomicBool::new(false),
            serial: AtomicU64::new(0),
            seek: Mutex::default(),
            news: Mutex::default(),
            stats: Mutex::default(),
            waker,
        }
    }

    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    pub fn serial(&self) -> u64 {
        self.serial.load(Ordering::SeqCst)
    }

    /// Makes a new seek the current one.
    pub fn request_seek(&self, target: MediaTime, exact: bool) -> SeekRequest {
        let mut seek = lock(&self.seek);
        *seek = SeekRequest {
            serial: seek.serial + 1,
            target,
            exact,
        };
        self.serial.store(seek.serial, Ordering::SeqCst);
        *seek
    }

    /// The latest seek; serial 0 before the first one.
    pub fn seek(&self) -> SeekRequest {
        *lock(&self.seek)
    }

    pub fn tell(&self, news: SessionEvent) {
        lock(&self.news).push(news);
        (self.waker)();
    }

    pub fn take_news(&self) -> Vec<SessionEvent> {
        std::mem::take(&mut lock(&self.news))
    }
}
