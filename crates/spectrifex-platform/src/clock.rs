//! The clock of the system: a monotonic time.

use std::time::Instant;

use spectrifex_domain::media::MediaTime;
use spectrifex_domain::ports::Clock;

#[derive(Clone, Copy)]
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn monotonic(&self) -> MediaTime {
        let micros = self.start.elapsed().as_micros();
        MediaTime::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
    }
}
