//! Fakes of the ports, for the tests of this crate. A fake records what it
//! was asked and answers what the test scripts. Cloning a fake gives another
//! handle to the same record, so the test keeps one and hands over the other.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use spectrifex_domain::decode_report::DecodeReport;
use spectrifex_domain::draw::DrawList;
use spectrifex_domain::layout::{PixelSize, Rect};
use spectrifex_domain::media::{DecodePath, MediaInfo, MediaTime, PlaybackStats};
use spectrifex_domain::ports::{
    Clock, DecodeBencher, Host, MediaOpener, MediaSession, SessionEvent, SettingsStore, Surface,
};
use spectrifex_domain::settings::Settings;
use spectrifex_domain::speed::Speed;

/// A clock that moves only when the test says so.
#[derive(Clone, Default)]
pub struct ManualClock {
    now: Rc<Cell<MediaTime>>,
}

impl ManualClock {
    pub fn advance(&self, time: MediaTime) {
        self.now.set(self.now.get() + time);
    }
}

impl Clock for ManualClock {
    fn monotonic(&self) -> MediaTime {
        self.now.get()
    }
}

/// What was asked of the opener and of the sessions it opened.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Open(PathBuf),
    Play,
    Pause,
    Seek(MediaTime, bool),
    Volume(f32, bool),
    Speed(Speed),
    Step(bool),
    /// A session was dropped.
    Close,
}

/// Opens sessions that play a list of frame times at the pace of a
/// [`ManualClock`].
#[derive(Clone, Default)]
pub struct FakeOpener {
    pub clock: ManualClock,
    pub info: MediaInfo,
    /// The times of the frames of every file, in order.
    pub frames: Vec<MediaTime>,
    /// When set, every open fails with this reason.
    pub failure: Rc<RefCell<Option<String>>>,
    pub orders: Rc<RefCell<Vec<Order>>>,
    /// What the session will tell the next time it is drained.
    pub events: Rc<RefCell<Vec<SessionEvent>>>,
}

impl MediaOpener for FakeOpener {
    fn open(&self, path: &Path) -> Result<Box<dyn MediaSession>, String> {
        self.orders.borrow_mut().push(Order::Open(path.into()));
        if let Some(reason) = self.failure.borrow().clone() {
            return Err(reason);
        }
        Ok(Box::new(FakeSession {
            shared: self.clone(),
            from: MediaTime::ZERO,
            playing_since: None,
            speed: Speed::NORMAL,
        }))
    }
}

/// Answers with the frames it was asked for.
impl DecodeBencher for FakeOpener {
    fn decode_bench(&self, _: &Path, frames: u32, _: bool) -> Result<DecodeReport, String> {
        Ok(DecodeReport {
            decoder: "fake".into(),
            path: DecodePath::Hardware,
            frames,
            elapsed: MediaTime::ZERO,
            cpu: MediaTime::ZERO,
        })
    }
}

pub struct FakeSession {
    shared: FakeOpener,
    /// Where it was when it last started, stopped or jumped.
    from: MediaTime,
    /// The clock's time when it started to play from there.
    playing_since: Option<MediaTime>,
    speed: Speed,
}

impl FakeSession {
    fn record(&self, order: Order) {
        self.shared.orders.borrow_mut().push(order);
    }

    /// Where the playback is, between frames or not.
    fn now(&self) -> MediaTime {
        let Some(since) = self.playing_since else {
            return self.from;
        };
        let elapsed = (self.shared.clock.monotonic() - since).as_secs_f64();
        self.from + MediaTime::from_secs_f64(elapsed * self.speed.value())
    }

    /// Keeps the position and counts from here on.
    fn settle(&mut self) {
        self.from = self.now();
        self.playing_since = self.playing_since.map(|_| self.shared.clock.monotonic());
    }
}

impl MediaSession for FakeSession {
    fn info(&self) -> &MediaInfo {
        &self.shared.info
    }

    fn play(&mut self) {
        self.record(Order::Play);
        self.settle();
        self.playing_since = Some(self.shared.clock.monotonic());
    }

    fn pause(&mut self) {
        self.record(Order::Pause);
        self.settle();
        self.playing_since = None;
    }

    fn seek(&mut self, target: MediaTime, exact: bool) {
        self.record(Order::Seek(target, exact));
        self.settle();
        self.from = target;
    }

    fn set_volume(&mut self, gain: f32, muted: bool) {
        self.record(Order::Volume(gain, muted));
    }

    fn set_speed(&mut self, speed: Speed) {
        self.record(Order::Speed(speed));
        self.settle();
        self.speed = speed;
    }

    fn step_frame(&mut self, forward: bool) {
        self.record(Order::Step(forward));
    }

    /// The last frame whose time has come.
    fn position(&self) -> MediaTime {
        let now = self.now();
        let due = self.shared.frames.iter().rev().find(|&&pts| pts <= now);
        due.copied().unwrap_or(MediaTime::ZERO)
    }

    fn stats(&self) -> PlaybackStats {
        PlaybackStats::default()
    }

    fn drain_events(&mut self) -> Vec<SessionEvent> {
        self.shared.events.take()
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.record(Order::Close);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SurfaceCall {
    Resize(PixelSize, f32),
    Overlay(DrawList, u64),
    VideoArea(Rect),
    Refresh(MediaTime),
}

#[derive(Clone, Default)]
pub struct FakeSurface {
    pub calls: Rc<RefCell<Vec<SurfaceCall>>>,
}

impl Surface for FakeSurface {
    fn resize(&mut self, size: PixelSize, scale: f32) {
        self.calls
            .borrow_mut()
            .push(SurfaceCall::Resize(size, scale));
    }

    fn set_overlay(&mut self, list: DrawList, revision: u64) {
        self.calls
            .borrow_mut()
            .push(SurfaceCall::Overlay(list, revision));
    }

    fn set_video_area(&mut self, area: Rect) {
        self.calls.borrow_mut().push(SurfaceCall::VideoArea(area));
    }

    fn set_refresh(&mut self, period: MediaTime) {
        self.calls.borrow_mut().push(SurfaceCall::Refresh(period));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCall {
    FullScreen(bool),
    PickFile,
    Cursor(bool),
    Awake(bool),
}

#[derive(Clone, Default)]
pub struct FakeHost {
    pub calls: Rc<RefCell<Vec<HostCall>>>,
    /// What the user chooses the next time they are asked for a file.
    pub choice: Rc<RefCell<Option<PathBuf>>>,
}

impl Host for FakeHost {
    fn set_full_screen(&mut self, on: bool) {
        self.calls.borrow_mut().push(HostCall::FullScreen(on));
    }

    fn pick_file(&mut self) -> Option<PathBuf> {
        self.calls.borrow_mut().push(HostCall::PickFile);
        self.choice.take()
    }

    fn show_cursor(&mut self, on: bool) {
        self.calls.borrow_mut().push(HostCall::Cursor(on));
    }

    fn keep_display_awake(&mut self, on: bool) {
        self.calls.borrow_mut().push(HostCall::Awake(on));
    }
}

#[derive(Clone, Default)]
pub struct FakeSettings {
    pub stored: Rc<Cell<Settings>>,
    /// Every attempt to save, failed ones too.
    pub saves: Rc<RefCell<Vec<Settings>>>,
    pub fails: Rc<Cell<bool>>,
}

impl SettingsStore for FakeSettings {
    fn load(&self) -> Settings {
        self.stored.get()
    }

    fn save(&self, settings: &Settings) -> Result<(), String> {
        self.saves.borrow_mut().push(*settings);
        if self.fails.get() {
            return Err("the disk is full".into());
        }
        self.stored.set(*settings);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn micros(n: i64) -> MediaTime {
        MediaTime::from_micros(n)
    }

    #[test]
    fn the_manual_clock_moves_only_when_told() {
        let clock = ManualClock::default();
        let held = clock.clone();
        assert_eq!(held.monotonic(), MediaTime::ZERO);
        clock.advance(micros(7));
        assert_eq!(held.monotonic(), micros(7));
    }

    #[test]
    fn the_fake_session_records_its_orders_and_its_close() {
        let opener = FakeOpener::default();
        let mut session = opener.open(Path::new("a.mp4")).unwrap();
        session.play();
        session.pause();
        session.seek(micros(5), true);
        session.set_volume(0.5, false);
        session.set_speed(Speed::NORMAL);
        session.step_frame(true);
        drop(session);
        assert_eq!(
            *opener.orders.borrow(),
            [
                Order::Open("a.mp4".into()),
                Order::Play,
                Order::Pause,
                Order::Seek(micros(5), true),
                Order::Volume(0.5, false),
                Order::Speed(Speed::NORMAL),
                Order::Step(true),
                Order::Close,
            ]
        );
    }

    #[test]
    fn the_fake_session_shows_the_frames_as_the_clock_reaches_them() {
        let opener = FakeOpener {
            frames: vec![micros(0), micros(40), micros(80)],
            ..FakeOpener::default()
        };
        let mut session = opener.open(Path::new("a.mp4")).unwrap();
        session.play();
        opener.clock.advance(micros(50));
        assert_eq!(session.position(), micros(40));
        session.pause();
        opener.clock.advance(micros(500));
        assert_eq!(session.position(), micros(40));
        session.set_speed(Speed::NORMAL.next());
        session.play();
        opener.clock.advance(micros(24));
        assert_eq!(session.position(), micros(80));
    }

    #[test]
    fn the_fake_opener_fails_when_told_and_the_session_tells_the_scripted_events() {
        let opener = FakeOpener::default();
        let mut session = opener.open(Path::new("a")).unwrap();
        opener.events.borrow_mut().push(SessionEvent::Ended);
        assert_eq!(session.drain_events(), [SessionEvent::Ended]);
        assert!(session.drain_events().is_empty());
        *opener.failure.borrow_mut() = Some("broken".into());
        assert_eq!(opener.open(Path::new("b")).err(), Some("broken".into()));
    }

    #[test]
    fn the_fake_surface_records_what_it_was_given() {
        let surface = FakeSurface::default();
        let mut handed = surface.clone();
        handed.resize(PixelSize::default(), 1.5);
        handed.set_overlay(DrawList::new(), 3);
        handed.set_video_area(Rect::default());
        handed.set_refresh(micros(6_944));
        assert_eq!(
            *surface.calls.borrow(),
            [
                SurfaceCall::Resize(PixelSize::default(), 1.5),
                SurfaceCall::Overlay(DrawList::new(), 3),
                SurfaceCall::VideoArea(Rect::default()),
                SurfaceCall::Refresh(micros(6_944)),
            ]
        );
    }

    #[test]
    fn the_fake_host_records_what_it_was_asked_and_answers_once() {
        let host = FakeHost::default();
        *host.choice.borrow_mut() = Some("movie.mkv".into());
        let mut handed = host.clone();
        assert_eq!(handed.pick_file(), Some("movie.mkv".into()));
        assert_eq!(handed.pick_file(), None);
        handed.set_full_screen(true);
        handed.show_cursor(false);
        handed.keep_display_awake(true);
        assert_eq!(
            *host.calls.borrow(),
            [
                HostCall::PickFile,
                HostCall::PickFile,
                HostCall::FullScreen(true),
                HostCall::Cursor(false),
                HostCall::Awake(true),
            ]
        );
    }

    #[test]
    fn the_fake_settings_keep_what_was_saved_unless_they_fail() {
        let store = FakeSettings::default();
        let quiet = Settings {
            volume: 10,
            muted: true,
        };
        store.save(&quiet).unwrap();
        assert_eq!(store.load(), quiet);
        store.fails.set(true);
        assert!(store.save(&Settings::default()).is_err());
        assert_eq!(store.load(), quiet);
        assert_eq!(store.saves.borrow().len(), 2);
    }
}
