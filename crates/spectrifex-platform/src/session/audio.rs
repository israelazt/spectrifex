//! The audio thread: decodes ahead, feeds the sound card when it asks and sets
//! the master clock with what the card has played.

use std::sync::mpsc::Receiver;
use std::sync::Arc;

use spectrifex_domain::log_warn;
use spectrifex_domain::media::MediaTime;
use spectrifex_domain::ports::SessionEvent;
use spectrifex_domain::speed::Speed;
use spectrifex_domain::sync::audio_clock;

use super::audio_decoder::{AudioDecoder, Resampler};
use super::control::Control;
use super::decoder::Received;
use super::frame::Timeline;
use super::queue::{Message, PacketQueues, Track};
use super::samples::SampleQueue;
use crate::audio::{AudioDevice, ComThread, ProAudioThread};
use crate::ffmpeg::{Frame, Packet};
use crate::win::{wait_any, Event};

/// What the session asks of the audio thread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioOrder {
    Play,
    Pause,
    /// A new seek is in [`Control`].
    Seek,
    Volume(f32, bool),
    Speed(Speed),
}

/// What the thread is given to work with.
pub struct AudioSetup {
    pub decoder: AudioDecoder,
    pub timeline: Timeline,
    pub orders: Receiver<AudioOrder>,
    /// Set after an order is sent and when a packet arrives.
    pub bell: Arc<Event>,
    pub control: Arc<Control>,
    pub packets: Arc<PacketQueues<Packet>>,
    /// Without video, the audio says when the file is open, there and over.
    pub leads: bool,
}

/// What belongs to one seek: it starts again with each.
struct Stretch {
    serial: u64,
    samples: SampleQueue,
    /// Where the next frame without a time of its own starts.
    next_pts: MediaTime,
    /// The packets ran out and the decoder gave everything.
    drained: bool,
    /// Whether this seek (or the opening) has been answered.
    announced: bool,
    over: bool,
}

struct AudioThread {
    setup: AudioSetup,
    device: AudioDevice,
    resampler: Resampler,
    stretch: Stretch,
    playing: bool,
    /// The device is running.
    started: bool,
}

/// The thread's whole life. A card that cannot be used ends the session.
pub fn run(setup: AudioSetup) {
    // Declared first, so it outlives every COM object below.
    let _com = ComThread::enter();
    let _priority = ProAudioThread::enter();
    let control = Arc::clone(&setup.control);
    let result = AudioThread::new(setup).and_then(AudioThread::run);
    if let Err(reason) = result {
        log_warn!("{reason}");
        control.tell(SessionEvent::Failed(reason));
    }
}

impl AudioThread {
    fn new(setup: AudioSetup) -> Result<Self, String> {
        let device = AudioDevice::open()?;
        let stretch = Stretch::new(&device, 0, MediaTime::ZERO);
        Ok(Self {
            resampler: Resampler::new(device.format),
            setup,
            device,
            stretch,
            playing: false,
            started: false,
        })
    }

    fn run(mut self) -> Result<(), String> {
        while !self.setup.control.stopping() {
            self.obey()?;
            self.follow_seek()?;
            self.fill()?;
            self.feed()?;
            self.announce();
            let handles = [self.setup.bell.handle(), self.device.wanted.handle()];
            wait_any(&handles).ok_or("audio: la espera falló")?;
        }
        self.device.stop()
    }

    fn obey(&mut self) -> Result<(), String> {
        while let Ok(order) = self.setup.orders.try_recv() {
            match order {
                AudioOrder::Play => self.playing = true,
                AudioOrder::Pause => self.pause()?,
                // The serial in Control says it.
                AudioOrder::Seek => {}
                AudioOrder::Volume(gain, muted) => self.device.set_volume(gain, muted)?,
                // Speed arrives with its filter (task 5.6).
                AudioOrder::Speed(_) => {}
            }
        }
        Ok(())
    }

    fn pause(&mut self) -> Result<(), String> {
        self.playing = false;
        if self.started {
            self.device.stop()?;
            self.started = false;
            self.setup.control.clock.stop(self.setup.control.now());
        }
        Ok(())
    }

    fn follow_seek(&mut self) -> Result<(), String> {
        let seek = self.setup.control.seek();
        if seek.serial == self.stretch.serial {
            return Ok(());
        }
        // The session already stopped the clock at the target.
        self.device.stop()?;
        self.device.reset()?;
        self.started = false;
        self.setup.decoder.flush();
        self.resampler.reset();
        self.stretch = Stretch::new(&self.device, seek.serial, seek.target);
        Ok(())
    }

    /// Keeps about two device buffers decoded ahead.
    fn fill(&mut self) -> Result<(), String> {
        let wanted = self.device.format.rate as usize / 5;
        while self.stretch.samples.frames() < wanted && !self.stretch.drained {
            let Some(message) = self.setup.packets.try_pop(Track::Audio) else {
                break;
            };
            match message {
                Message::Packet { serial, packet, .. } if serial == self.stretch.serial => {
                    self.decode(Some(&packet))?;
                }
                Message::End { serial } if serial == self.stretch.serial => {
                    self.decode(None)?;
                    self.stretch.drained = true;
                }
                // Left over from before a seek.
                _ => {}
            }
        }
        Ok(())
    }

    fn decode(&mut self, packet: Option<&Packet>) -> Result<(), String> {
        if let Err(error) = self.setup.decoder.send(packet) {
            log_warn!("audio: a packet was skipped: {error}");
        }
        loop {
            match self.setup.decoder.receive() {
                Ok(Received::Frame(frame)) => self.take(&frame)?,
                Ok(Received::NeedsInput | Received::Drained) => return Ok(()),
                Err(error) => {
                    log_warn!("audio: a frame was skipped: {error}");
                    return Ok(());
                }
            }
        }
    }

    fn take(&mut self, frame: &Frame) -> Result<(), String> {
        // SAFETY: a decoded frame we own.
        let raw = unsafe { &*frame.as_ptr() };
        let pts = self.setup.timeline.media_time(raw.best_effort_timestamp);
        let pts = pts.unwrap_or(self.stretch.next_pts);
        let length = f64::from(raw.nb_samples) / f64::from(raw.sample_rate.max(1));
        self.stretch.next_pts = pts + MediaTime::from_secs_f64(length);
        let samples = self.resampler.convert(frame)?;
        self.stretch.samples.push(pts, samples);
        Ok(())
    }

    /// Gives the card what fits, starts it when wanted and reads its clock.
    fn feed(&mut self) -> Result<(), String> {
        let frames = self
            .device
            .free_frames()?
            .min(self.stretch.samples.frames());
        let samples = &mut self.stretch.samples;
        self.device.write(frames, |out| samples.take(out))?;
        let queued = self.device.padding()?;
        // The sound waits for the picture that goes with it.
        let ready = self.setup.leads || self.setup.control.arrived_at(self.stretch.serial);
        if self.playing && ready && !self.started && queued > 0 {
            self.device.start()?;
            self.started = true;
            self.setup.control.clock.start(self.setup.control.now());
        }
        if self.playing && ready && !self.started && self.stretch.drained {
            // Nothing left to hear from here: the clock goes on by itself.
            self.setup.control.clock.start(self.setup.control.now());
        }
        // With nothing queued the clock runs by itself: that carries a video
        // past the end of its sound.
        if self.started && queued > 0 {
            self.publish()?;
        }
        Ok(())
    }

    fn publish(&self) -> Result<(), String> {
        let played = self.device.played_frames()?;
        let control = &self.setup.control;
        // A seek that arrived meanwhile has already set the clock.
        if control.serial() == self.stretch.serial {
            let at = audio_clock(
                self.stretch.samples.base(),
                played,
                self.device.format.rate,
                1.0,
            );
            control.clock.publish(at, control.now());
        }
        Ok(())
    }

    fn announce(&mut self) {
        if !self.setup.leads {
            return;
        }
        let ready = !self.stretch.samples.is_empty()
            || self.stretch.drained
            || self.device.padding().is_ok_and(|p| p > 0);
        if ready && !self.stretch.announced {
            self.stretch.announced = true;
            self.setup.control.arrived(self.stretch.serial);
        }
        let silent = self.stretch.drained
            && self.stretch.samples.is_empty()
            && self.device.padding().is_ok_and(|p| p == 0);
        if self.playing && silent && !self.stretch.over {
            self.stretch.over = true;
            self.setup.control.clock.stop(self.setup.control.now());
            self.setup.control.tell(SessionEvent::Ended);
        }
    }
}

impl Stretch {
    fn new(device: &AudioDevice, serial: u64, target: MediaTime) -> Self {
        Self {
            serial,
            samples: SampleQueue::new(device.format.channels, device.format.rate, target),
            next_pts: target,
            drained: false,
            announced: false,
            over: false,
        }
    }
}
