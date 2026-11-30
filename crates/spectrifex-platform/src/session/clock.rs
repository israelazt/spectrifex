//! The master clock of a session: where the playback is at any moment. While
//! there is audio the device sets it; without audio it runs with the system's.
//! Whoever reads it never waits: the running time is one number, `where it
//! would have been when the system clock read zero`, so it cannot be read half
//! written. One thread writes it.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

use spectrifex_domain::media::MediaTime;

pub struct MasterClock {
    running: AtomicBool,
    /// While running: the position minus `now` times the speed.
    offset: AtomicI64,
    /// While stopped: the position.
    frozen: AtomicI64,
    /// The bits of the speed, an `f64`.
    speed: AtomicU64,
}

impl Default for MasterClock {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            offset: AtomicI64::new(0),
            frozen: AtomicI64::new(0),
            speed: AtomicU64::new(1.0f64.to_bits()),
        }
    }
}

impl MasterClock {
    pub fn speed(&self) -> f64 {
        f64::from_bits(self.speed.load(Ordering::SeqCst))
    }

    fn scaled(&self, now: MediaTime) -> i64 {
        (now.as_micros() as f64 * self.speed()).round() as i64
    }

    /// Where the playback is when the system clock reads `now`.
    pub fn read(&self, now: MediaTime) -> MediaTime {
        let micros = if self.running.load(Ordering::SeqCst) {
            self.offset.load(Ordering::SeqCst) + self.scaled(now)
        } else {
            self.frozen.load(Ordering::SeqCst)
        };
        MediaTime::from_micros(micros)
    }

    /// Stops it at `position`.
    pub fn set(&self, position: MediaTime) {
        self.frozen.store(position.as_micros(), Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
    }

    /// Says that at `now` the playback is at `position`, running or not.
    pub fn publish(&self, position: MediaTime, now: MediaTime) {
        self.frozen.store(position.as_micros(), Ordering::SeqCst);
        let offset = position.as_micros() - self.scaled(now);
        self.offset.store(offset, Ordering::SeqCst);
    }

    pub fn start(&self, now: MediaTime) {
        if !self.running.load(Ordering::SeqCst) {
            self.publish(self.read(now), now);
            self.running.store(true, Ordering::SeqCst);
        }
    }

    pub fn stop(&self, now: MediaTime) {
        self.set(self.read(now));
    }

    /// Changes the pace from where it is.
    pub fn set_speed(&self, speed: f64, now: MediaTime) {
        let position = self.read(now);
        self.speed.store(speed.to_bits(), Ordering::SeqCst);
        self.publish(position, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(micros: i64) -> MediaTime {
        MediaTime::from_micros(micros)
    }

    #[test]
    fn it_runs_only_between_start_and_stop() {
        let clock = MasterClock::default();
        clock.set(at(100));
        assert_eq!(clock.read(at(5_000)), at(100));
        clock.start(at(5_000));
        assert_eq!(clock.read(at(5_040)), at(140));
        clock.stop(at(5_040));
        assert_eq!(clock.read(at(9_000)), at(140));
        clock.start(at(9_000));
        clock.start(at(9_500));
        assert_eq!(
            clock.read(at(9_500)),
            at(640),
            "a second start changes nothing"
        );
    }

    #[test]
    fn the_device_corrects_it_while_it_runs() {
        let clock = MasterClock::default();
        clock.start(at(0));
        clock.publish(at(990), at(1_000));
        assert_eq!(clock.read(at(1_010)), at(1_000));
    }

    #[test]
    fn a_new_speed_counts_from_where_it_is() {
        let clock = MasterClock::default();
        clock.start(at(0));
        clock.set_speed(2.0, at(1_000));
        assert_eq!(clock.read(at(1_500)), at(2_000));
        clock.stop(at(1_500));
        assert_eq!(clock.read(at(8_000)), at(2_000));
    }
}
