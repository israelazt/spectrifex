//! A whole [`Core`] over fakes of every port, with the handles to what each one
//! recorded and a clock the test moves.

use spectrifex_domain::action::Action;
use spectrifex_domain::media::{MediaInfo, MediaTime};
use spectrifex_domain::ports::{Clock, SessionEvent};

use crate::core::{Core, Ports};
use crate::testing::{FakeHost, FakeOpener, FakeSettings, FakeSurface, ManualClock};

pub fn secs(seconds: i64) -> MediaTime {
    MediaTime::from_micros(seconds * 1_000_000)
}

pub struct Rig {
    pub core: Core,
    pub clock: ManualClock,
    pub opener: FakeOpener,
    pub host: FakeHost,
    pub settings: FakeSettings,
}

impl Rig {
    /// A player with nothing open; every file it opens lasts 100 s and has a
    /// frame every tenth of a second.
    pub fn new() -> Self {
        let clock = ManualClock::default();
        let opener = FakeOpener {
            clock: clock.clone(),
            info: MediaInfo {
                duration: Some(secs(100)),
                ..MediaInfo::default()
            },
            frames: (0..1_000)
                .map(|n| MediaTime::from_micros(n * 100_000))
                .collect(),
            ..FakeOpener::default()
        };
        let host = FakeHost::default();
        let settings = FakeSettings::default();
        let core = Core::new(Ports {
            opener: Box::new(opener.clone()),
            surface: Box::new(FakeSurface::default()),
            host: Box::new(host.clone()),
            settings: Box::new(settings.clone()),
            clock: Box::new(clock.clone()),
        });
        Self {
            core,
            clock,
            opener,
            host,
            settings,
        }
    }

    /// One with a file open and playing.
    pub fn playing() -> Self {
        let mut rig = Self::new();
        rig.core.apply(Action::Open("dir/movie.mkv".into()));
        rig.news(SessionEvent::FirstFrame);
        rig
    }

    pub fn now(&self) -> MediaTime {
        self.clock.monotonic()
    }

    pub fn tick(&mut self) -> Option<MediaTime> {
        let now = self.now();
        self.core.tick_at(now)
    }

    pub fn advance(&mut self, by: MediaTime) {
        self.clock.advance(by);
        self.tick();
    }

    /// The session says something and the player takes it.
    pub fn news(&mut self, news: SessionEvent) {
        self.opener.events.borrow_mut().push(news);
        self.tick();
    }
}
