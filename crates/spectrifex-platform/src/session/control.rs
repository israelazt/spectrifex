//! What the threads of a session share: whether to stop, which seek is the
//! current one and what they have to tell.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use spectrifex_domain::media::{MediaTime, PlaybackStats};
use spectrifex_domain::ports::SessionEvent;

use super::clock::MasterClock;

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
    /// One more than the serial whose first picture is there; 0 before any.
    picture: AtomicU64,
    /// The user wants it to move.
    playing: AtomicBool,
    seek: Mutex<SeekRequest>,
    news: Mutex<Vec<SessionEvent>>,
    pub stats: Mutex<PlaybackStats>,
    /// Where the playback is. With audio, the audio thread writes it; without,
    /// the session.
    pub clock: MasterClock,
    /// The start of the time the clock is read with.
    epoch: Instant,
    /// When the latest seek was asked.
    asked_at: Mutex<MediaTime>,
    waker: Waker,
}

impl Control {
    pub fn new(waker: Waker) -> Self {
        Self {
            stopping: AtomicBool::new(false),
            serial: AtomicU64::new(0),
            picture: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            seek: Mutex::default(),
            news: Mutex::default(),
            stats: Mutex::default(),
            clock: MasterClock::default(),
            epoch: Instant::now(),
            asked_at: Mutex::default(),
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

    pub fn set_playing(&self, on: bool) {
        self.playing.store(on, Ordering::SeqCst);
    }

    pub fn playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// Whether the first picture (or sound) after the seek of `serial` is
    /// there. The sound does not start before the picture it goes with.
    pub fn arrived_at(&self, serial: u64) -> bool {
        self.picture.load(Ordering::SeqCst) == serial + 1
    }

    /// The system time the master clock counts with.
    pub fn now(&self) -> MediaTime {
        let micros = self.epoch.elapsed().as_micros();
        MediaTime::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
    }

    /// Whoever leads the playback has the first picture (or sound) after the
    /// seek of `serial`, or after opening when it is 0.
    pub fn arrived(&self, serial: u64) {
        if serial != self.serial() {
            return;
        }
        self.picture.store(serial + 1, Ordering::SeqCst);
        if serial == 0 {
            return self.tell(SessionEvent::FirstFrame);
        }
        let took = self.now() - *lock(&self.asked_at);
        let ms = u64::try_from(took.as_micros() / 1_000).unwrap_or(0);
        lock(&self.stats).last_seek_ms = Some(ms);
        self.tell(SessionEvent::SeekDone { ms });
    }

    /// Makes a new seek the current one.
    pub fn request_seek(&self, target: MediaTime, exact: bool) -> SeekRequest {
        *lock(&self.asked_at) = self.now();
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
