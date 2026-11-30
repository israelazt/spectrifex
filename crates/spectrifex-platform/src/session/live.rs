//! A file being played: its threads, and the orders passed to them. Dropping it
//! stops them all, joins them and only then lets FFmpeg's objects go.

use std::sync::atomic::{AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use spectrifex_domain::color::{color_space, ColorSpaceId};
use spectrifex_domain::log_warn;
use spectrifex_domain::media::{MediaInfo, MediaTime, PlaybackStats, QueueLimits, StreamKind};
use spectrifex_domain::ports::{MediaSession, SessionEvent};
use spectrifex_domain::speed::Speed;

use super::audio::{self, AudioOrder, AudioSetup};
use super::audio_decoder::AudioDecoder;
use super::control::{lock, Control, Waker};
use super::decoder::VideoDecoder;
use super::demux::{Demuxer, Played};
use super::open::Opened;
use super::queue::{Bell, BoundedQueue, PacketQueues};
use super::video::{FrameItem, VideoThread, FRAMES_AHEAD};
use crate::ffmpeg::Packet;
use crate::gpu::Gpu;
use crate::win::Event;

/// Where the video of a session is shown.
pub trait Screen: Send + Sync {
    fn attach(&self, session: Arc<Shared>);
    fn detach(&self, session: Arc<Shared>);
}

/// What the session and whoever shows its frames share.
pub struct Shared {
    pub control: Arc<Control>,
    /// The decoded frames, when there is video.
    pub frames: Arc<BoundedQueue<FrameItem>>,
    /// Rung when a frame arrives or the queue is emptied.
    pub frames_bell: Arc<Event>,
    /// The time of the frame on screen, in microseconds.
    pub shown: AtomicI64,
    /// How the pictures are to be shown.
    pub look: Look,
    /// Frames asked one at a time while paused, not yet taken.
    pub steps: AtomicU32,
    /// Rings the audio thread; `None` without sound.
    audio_bell: Option<Arc<Event>>,
}

impl Shared {
    /// What a session about to start shares; `audio_bell` is `None` without
    /// sound.
    fn new(waker: Waker, look: Look, audio_bell: Option<Arc<Event>>) -> Result<Self, String> {
        let frames_bell = Arc::new(Event::new()?);
        Ok(Self {
            control: Arc::new(Control::new(waker)),
            frames: Arc::new(BoundedQueue::new(FRAMES_AHEAD, ring(&frames_bell))),
            frames_bell,
            shown: AtomicI64::new(0),
            look,
            steps: AtomicU32::new(0),
            audio_bell,
        })
    }

    /// Whoever shows the video has put up the first picture after the seek of
    /// `serial` (0: after opening). What waited for it can start.
    pub fn picture_arrived(&self, serial: u64) {
        let control = &self.control;
        control.arrived(serial);
        match &self.audio_bell {
            Some(bell) => bell.set(),
            None if control.playing() && control.arrived_at(serial) => {
                control.clock.start(control.now());
            }
            None => {}
        }
    }
}

/// What the whole video of a session has in common.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub color: ColorSpaceId,
    /// The shape of one stored pixel, width to height.
    pub sample_aspect: (u32, u32),
    /// How long a picture stays, on average.
    pub frame_time: MediaTime,
}

/// A video that does not say its pace is taken to have this one.
const USUAL_FRAME_TIME: MediaTime = MediaTime::from_micros(40_000);

impl Look {
    /// That of the video stream of number `index`.
    fn of(info: &MediaInfo, index: Option<usize>) -> Self {
        let video = info.streams.iter().find_map(|s| match &s.kind {
            StreamKind::Video(video) if Some(s.index) == index => Some(video.clone()),
            _ => None,
        });
        let video = video.unwrap_or_default();
        let pace = video.fps.filter(|fps| *fps > 0.0);
        Self {
            color: color_space(&video.color, video.size.height),
            sample_aspect: video.sample_aspect,
            frame_time: pace.map_or(USUAL_FRAME_TIME, |fps| MediaTime::from_secs_f64(1.0 / fps)),
        }
    }
}

/// The way to the audio thread.
struct AudioLink {
    orders: Sender<AudioOrder>,
    bell: Arc<Event>,
}

impl AudioLink {
    fn send(&self, order: AudioOrder) {
        // A thread that ended has already said why.
        let _ = self.orders.send(order);
        self.bell.set();
    }
}

pub struct FfmpegSession {
    info: MediaInfo,
    has_video: bool,
    pub(super) shared: Arc<Shared>,
    packets: Arc<PacketQueues<Packet>>,
    audio: Option<AudioLink>,
    /// In the order they are joined in: video, audio, demux.
    threads: Vec<JoinHandle<()>>,
    screen: Option<Arc<dyn Screen>>,
    /// Frames were stepped through, so the sound is no longer where the
    /// picture is.
    stepped: bool,
}

/// The decoders of a file, made before any thread starts, so what cannot be
/// played is an error of opening.
struct Decoders {
    video: Option<(VideoDecoder, super::frame::Timeline)>,
    audio: Option<(AudioDecoder, super::frame::Timeline)>,
}

impl Decoders {
    fn new(opened: &Opened, gpu: Option<&Gpu>) -> Result<Self, String> {
        let video = match (opened.played.video, gpu) {
            (Some(index), Some(gpu)) => {
                let (parameters, timeline) = opened.stream(index)?;
                Some((VideoDecoder::open(&parameters, gpu, false)?, timeline))
            }
            _ => None,
        };
        let audio = opened.played.audio.map(|index| {
            let (parameters, timeline) = opened.stream(index)?;
            AudioDecoder::open(&parameters).map(|d| (d, timeline))
        });
        let audio = match audio {
            Some(Ok(audio)) => Some(audio),
            // A video whose sound cannot be decoded is still worth watching.
            Some(Err(reason)) if video.is_some() => {
                log_warn!("playing without sound: {reason}");
                None
            }
            Some(Err(reason)) => return Err(reason),
            None => None,
        };
        Ok(Self { video, audio })
    }
}

impl FfmpegSession {
    pub fn start(opened: Opened, gpu: Option<Arc<Gpu>>, waker: Waker) -> Result<Self, String> {
        let decoders = Decoders::new(&opened, gpu.as_deref())?;
        let played = Played {
            video: opened.played.video.filter(|_| decoders.video.is_some()),
            audio: opened.played.audio.filter(|_| decoders.audio.is_some()),
        };
        let audio_bell = Arc::new(Event::new()?);
        let packets = Arc::new(PacketQueues::new(
            QueueLimits::default(),
            played.video.is_some(),
            played.audio.is_some(),
            ring(&audio_bell),
        ));
        let look = Look::of(&opened.info, played.video);
        let sound = played.audio.map(|_| Arc::clone(&audio_bell));
        let shared = Arc::new(Shared::new(waker, look, sound)?);
        let mut session = Self {
            info: opened.info,
            has_video: played.video.is_some(),
            shared,
            packets,
            audio: None,
            threads: Vec::new(),
            screen: None,
            stepped: false,
        };
        if let (Some((decoder, timeline)), Some(gpu)) = (decoders.video, gpu) {
            session.start_video(VideoThread {
                decoder,
                gpu,
                timeline,
                frames: Arc::clone(&session.shared.frames),
                control: Arc::clone(&session.shared.control),
            })?;
        }
        if let Some((decoder, timeline)) = decoders.audio {
            session.start_audio(decoder, timeline, audio_bell)?;
        }
        let demuxer = Demuxer::new(opened.input, played);
        let (packets, control) = (
            Arc::clone(&session.packets),
            Arc::clone(&session.shared.control),
        );
        session.spawn("demux", move || demuxer.run(&packets, &control))?;
        Ok(session)
    }

    /// Shows its video on `screen` until it is dropped.
    pub fn show_on(&mut self, screen: Arc<dyn Screen>) {
        screen.attach(Arc::clone(&self.shared));
        self.screen = Some(screen);
    }

    fn start_video(&mut self, video: VideoThread) -> Result<(), String> {
        let packets = Arc::clone(&self.packets);
        self.spawn("video", move || video.run(&packets))
    }

    fn start_audio(
        &mut self,
        decoder: AudioDecoder,
        timeline: super::frame::Timeline,
        bell: Arc<Event>,
    ) -> Result<(), String> {
        let (orders, received) = channel();
        let setup = AudioSetup {
            decoder,
            timeline,
            orders: received,
            bell: Arc::clone(&bell),
            control: Arc::clone(&self.shared.control),
            packets: Arc::clone(&self.packets),
            leads: !self.has_video,
        };
        self.audio = Some(AudioLink { orders, bell });
        self.spawn("audio", move || audio::run(setup))
    }

    fn spawn(&mut self, name: &str, run: impl FnOnce() + Send + 'static) -> Result<(), String> {
        let counted = Running::new();
        let thread = thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _counted = counted;
                run();
            })
            .map_err(|e| format!("no se pudo crear el hilo {name}: {e}"))?;
        self.threads.push(thread);
        Ok(())
    }

    fn tell_audio(&self, order: AudioOrder) {
        if let Some(audio) = &self.audio {
            audio.send(order);
        }
    }
}

/// The threads of all the sessions still running; the tests check they end.
pub static RUNNING_THREADS: AtomicUsize = AtomicUsize::new(0);

/// Counts one thread while it lives.
struct Running;

impl Running {
    fn new() -> Self {
        RUNNING_THREADS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING_THREADS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn ring(event: &Arc<Event>) -> Bell {
    let event = Arc::clone(event);
    Box::new(move || event.set())
}

impl Drop for FfmpegSession {
    fn drop(&mut self) {
        self.shared.control.stop();
        self.packets.close();
        self.shared.frames.close();
        if let Some(audio) = &self.audio {
            audio.bell.set();
        }
        for thread in self.threads.drain(..) {
            if thread.join().is_err() {
                log_warn!("a thread of the session ended badly");
            }
        }
        if let Some(screen) = &self.screen {
            screen.detach(Arc::clone(&self.shared));
        }
    }
}

impl MediaSession for FfmpegSession {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn play(&mut self) {
        if std::mem::take(&mut self.stepped) {
            self.seek(self.position(), true);
        }
        let control = &self.shared.control;
        control.set_playing(true);
        match &self.audio {
            Some(audio) => audio.send(AudioOrder::Play),
            // Without a picture yet, the picture will start the clock.
            None if control.arrived_at(control.serial()) => control.clock.start(control.now()),
            None => {}
        }
        self.shared.frames_bell.set();
    }

    fn pause(&mut self) {
        self.shared.control.set_playing(false);
        match &self.audio {
            Some(audio) => audio.send(AudioOrder::Pause),
            None => {
                let control = &self.shared.control;
                control.clock.stop(control.now());
            }
        }
        self.shared.frames_bell.set();
    }

    fn seek(&mut self, target: MediaTime, exact: bool) {
        self.stepped = false;
        let control = &self.shared.control;
        // The serial first: whoever the next lines wake sees the new one.
        control.request_seek(target, exact);
        // Stopped at the target until the sound, or the first picture, is there.
        control.clock.set(target);
        self.shared
            .shown
            .store(target.as_micros(), Ordering::SeqCst);
        self.packets.interrupt();
        self.shared.frames.flush();
        self.tell_audio(AudioOrder::Seek);
    }

    fn set_volume(&mut self, gain: f32, muted: bool) {
        self.tell_audio(AudioOrder::Volume(gain, muted));
    }

    fn set_speed(&mut self, speed: Speed) {
        self.tell_audio(AudioOrder::Speed(speed));
    }

    /// Forward is the next frame decoded; back has to seek.
    fn step_frame(&mut self, forward: bool) {
        if !self.has_video {
            return;
        }
        if forward {
            self.stepped = true;
            self.shared.steps.fetch_add(1, Ordering::SeqCst);
            self.shared.frames_bell.set();
        } else {
            let before = self.position() - self.shared.look.frame_time;
            self.seek(before.max(MediaTime::ZERO), true);
        }
    }

    fn position(&self) -> MediaTime {
        if self.has_video {
            return MediaTime::from_micros(self.shared.shown.load(Ordering::SeqCst));
        }
        let control = &self.shared.control;
        control.clock.read(control.now()).max(MediaTime::ZERO)
    }

    fn stats(&self) -> PlaybackStats {
        lock(&self.shared.control.stats).clone()
    }

    fn drain_events(&mut self) -> Vec<SessionEvent> {
        self.shared.control.take_news()
    }
}

#[cfg(test)]
mod tests;
