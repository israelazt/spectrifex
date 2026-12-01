//! The `present` thread: it takes the decoded frames when their time comes,
//! paints them and presents. It sleeps until a frame arrives, its moment comes
//! or an order does, and it touches the screen only with something new on it.

use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

use spectrifex_domain::draw::DrawList;
use spectrifex_domain::layout::{fit, PixelSize, Rect, Rotation};
use spectrifex_domain::log_error;
use spectrifex_domain::media::MediaTime;
use spectrifex_domain::ports::SessionEvent;
use spectrifex_domain::presentation::{next_step, Head, Moment, NextStep};

use super::swapchain::Swapchain;
use crate::gpu::{Gpu, Picture, VideoPainter};
use crate::overlay::Overlay;
use crate::session::{lock, DecodedFrame, FrameItem, Shared};
use crate::win::{wait_any, Event, Timer};

/// What the thread is told.
pub enum Order {
    Resize(PixelSize),
    Refresh(MediaTime),
    /// What goes over the video; an empty list takes it away.
    Overlay(DrawList),
    /// Where the video goes: the window under its title bar.
    VideoArea(Rect),
    /// Shows the video of this session from now on.
    Attach(Arc<Shared>),
    /// Forgets this session: the screen goes black if it is the one shown.
    Detach(Arc<Shared>),
    Stop,
}

/// A 60 Hz screen, until the window says what it is.
const USUAL_REFRESH: MediaTime = MediaTime::from_micros(16_667);
/// The shortest sleep: while the clock stands still, waiting for the sound to
/// start, a shorter one would only spin.
const SHORTEST_SLEEP: Duration = Duration::from_millis(1);

pub struct Presenter {
    gpu: Arc<Gpu>,
    swapchain: Swapchain,
    painter: VideoPainter,
    /// The title bar and the card; `None` if they could not be made.
    overlay: Option<Overlay>,
    /// Where the video goes; the whole window until it is said.
    video_area: Option<Rect>,
    source: Option<Arc<Shared>>,
    /// The picture on screen: painted again after a resize.
    current: Option<DecodedFrame>,
    /// A minimized window has no size: frames are taken but not painted.
    hidden: bool,
    /// Something changed that the screen does not show yet.
    dirty: bool,
    refresh: MediaTime,
    /// Until when the last picture shown has to stay.
    last_ends: MediaTime,
    /// The serial whose end has been told.
    ended: Option<u64>,
}

impl Presenter {
    pub fn new(gpu: Arc<Gpu>, swapchain: Swapchain, overlay: Option<Overlay>) -> Self {
        Self {
            painter: VideoPainter::new(Arc::clone(&gpu)),
            overlay,
            video_area: None,
            gpu,
            swapchain,
            source: None,
            current: None,
            hidden: false,
            dirty: true,
            refresh: USUAL_REFRESH,
            last_ends: MediaTime::ZERO,
            ended: None,
        }
    }

    /// Runs until told to stop.
    pub fn run(mut self, orders: &Receiver<Order>, bell: &Event, timer: &Timer) {
        loop {
            for order in orders.try_iter() {
                if matches!(order, Order::Stop) {
                    return;
                }
                self.obey(order);
            }
            let sleep = self.advance();
            if self.dirty {
                self.paint();
            }
            match sleep.map(|time| timer.set(time)) {
                None => timer.cancel(),
                Some(Ok(())) => {}
                Some(Err(error)) => return log_error!("{error}"),
            }
            if !self.sleep_until_news(bell, timer) {
                return log_error!("the presenter could not wait");
            }
        }
    }

    /// Waits for an order, the timer or the frames of the session.
    fn sleep_until_news(&self, bell: &Event, timer: &Timer) -> bool {
        let woke = match &self.source {
            Some(source) => wait_any(&[bell.handle(), timer.handle(), source.frames_bell.handle()]),
            None => wait_any(&[bell.handle(), timer.handle()]),
        };
        woke.is_some()
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Resize(size) => self.resize(size),
            Order::Refresh(period) => self.refresh = period,
            Order::Overlay(list) => {
                if let Some(overlay) = &mut self.overlay {
                    overlay.set(list);
                }
                self.dirty = true;
            }
            Order::VideoArea(area) => {
                self.video_area = Some(area);
                self.dirty = true;
            }
            Order::Attach(source) => {
                self.clear();
                self.source = Some(source);
            }
            Order::Detach(gone) => {
                if self.source.as_ref().is_some_and(|s| Arc::ptr_eq(s, &gone)) {
                    self.clear();
                }
            }
            Order::Stop => {}
        }
    }

    /// Lets go of the session shown and everything made for it.
    fn clear(&mut self) {
        self.source = None;
        self.current = None;
        self.ended = None;
        self.last_ends = MediaTime::ZERO;
        self.painter = VideoPainter::new(Arc::clone(&self.gpu));
        self.dirty = true;
    }

    fn resize(&mut self, size: PixelSize) {
        self.hidden = size.width == 0 || size.height == 0;
        if self.hidden || self.swapchain.size() == (size.width, size.height) {
            return;
        }
        self.painter.forget_targets();
        if let Some(overlay) = &mut self.overlay {
            overlay.let_go();
        }
        if let Err(error) = self.swapchain.resize((size.width, size.height)) {
            log_error!("{error}");
        }
        if let Some(overlay) = &mut self.overlay {
            overlay.resized();
        }
        self.dirty = true;
    }

    /// Does everything that is due and says how long until more is; `None`
    /// when only something happening brings more.
    fn advance(&mut self) -> Option<Duration> {
        let source = Arc::clone(self.source.as_ref()?);
        self.take_steps(&source);
        loop {
            let control = &source.control;
            let serial = control.serial();
            let clock = control.clock.read(control.now());
            let moment = Moment {
                playing: control.playing(),
                arrived: control.arrived_at(serial),
                clock,
                refresh: self.refresh,
                last_ends: self.last_ends,
            };
            match next_step(head(&source, serial), &moment) {
                NextStep::Wait => return None,
                NextStep::ShowFirst => self.show_next(&source, true),
                NextStep::Show => self.show_next(&source, false),
                NextStep::Drop => {
                    source.frames.pop();
                    lock(&source.control.stats).dropped += 1;
                }
                NextStep::NothingToShow => source.picture_arrived(serial),
                NextStep::SleepUntil(time) => {
                    let wait = (time - clock).as_secs_f64() / control.clock.speed();
                    return Some(Duration::from_secs_f64(wait.max(0.0)).max(SHORTEST_SLEEP));
                }
                NextStep::Finish => {
                    self.finish(&source, serial);
                    return None;
                }
            }
        }
    }

    /// Takes the next frame, puts it on screen and says it arrived.
    fn show_next(&mut self, source: &Shared, first: bool) {
        let Some(FrameItem::Frame(frame)) = source.frames.pop() else {
            return;
        };
        // A seek may have come in between.
        let serial = source.control.serial();
        if frame.serial != serial {
            return;
        }
        let pts = frame.pts;
        self.last_ends = pts + source.look.frame_time;
        self.current = Some(frame);
        self.paint();
        source.shown.store(pts.as_micros(), Ordering::SeqCst);
        lock(&source.control.stats).shown += 1;
        if first {
            source.picture_arrived(serial);
        }
    }

    /// One frame forward for each step asked while paused.
    fn take_steps(&mut self, source: &Shared) {
        let steps = source.steps.swap(0, Ordering::SeqCst);
        if steps == 0 || source.control.playing() {
            return;
        }
        for _ in 0..steps {
            self.show_next(source, false);
        }
        let shown = source.shown.load(Ordering::SeqCst);
        source.control.clock.set(MediaTime::from_micros(shown));
    }

    /// Says once that the video is over. The end stays in the queue, so a
    /// later play of the same stretch finds it again.
    fn finish(&mut self, source: &Shared, serial: u64) {
        if self.ended != Some(serial) {
            self.ended = Some(serial);
            source.control.tell(SessionEvent::Ended);
        }
    }

    fn paint(&mut self) {
        self.dirty = false;
        if self.hidden {
            return;
        }
        self.swapchain.wait_for_room();
        let drawn = self.draw().and_then(|()| self.swapchain.present());
        if let Err(error) = drawn {
            log_error!("{error}");
        }
    }

    /// The picture, as large as it fits, over black, and the card over it.
    fn draw(&mut self) -> Result<(), String> {
        let (width, height) = self.swapchain.size();
        let whole = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let room = self.video_area.unwrap_or(whole);
        match (&self.current, &self.source) {
            (Some(frame), Some(source)) => {
                let visible = PixelSize {
                    width: frame.size.0,
                    height: frame.size.1,
                };
                // Turning the picture is task 7.2.
                let area = fit(visible, source.look.sample_aspect, Rotation::None, room);
                let (texture, slice) = frame.surface();
                let picture = Picture {
                    texture,
                    slice,
                    size: frame.size,
                    color: source.look.color,
                };
                let target = self.swapchain.back_buffer()?;
                self.painter.paint(&picture, target, area)?;
            }
            _ => self.swapchain.clear_black(&self.gpu)?,
        }
        let Some(overlay) = &mut self.overlay else {
            return Ok(());
        };
        overlay.put_over(self.swapchain.back_buffer()?)
    }
}

/// The head of the queue, dropping what a seek made stale.
fn head(source: &Shared, serial: u64) -> Head {
    loop {
        let first = source.frames.peek(|item| match item {
            FrameItem::Frame(frame) => (frame.serial, Head::Frame { pts: frame.pts }),
            FrameItem::End { serial } => (*serial, Head::End),
        });
        match first {
            None => return Head::Nothing,
            Some((of, head)) if of == serial => return head,
            Some(_) => {
                source.frames.pop();
            }
        }
    }
}
