//! The samples ready for the sound card, and where they start in the file.
//! What a seek must not play is cut off here.

use std::collections::VecDeque;

use spectrifex_domain::media::MediaTime;

/// A gap at the start longer than this is not filled with silence.
const LONGEST_SILENCE: MediaTime = MediaTime::from_micros(10_000_000);

pub struct SampleQueue {
    /// Interleaved samples.
    samples: VecDeque<f32>,
    channels: usize,
    rate: u32,
    /// Nothing before this moment is played.
    target: MediaTime,
    /// Whether the first samples from `target` on have arrived.
    started: bool,
}

impl SampleQueue {
    pub fn new(channels: u16, rate: u32, target: MediaTime) -> Self {
        Self {
            samples: VecDeque::new(),
            channels: usize::from(channels.max(1)),
            rate: rate.max(1),
            target,
            started: false,
        }
    }

    /// The moment of the first sample ever taken out.
    pub fn base(&self) -> MediaTime {
        self.target
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    fn frames_in(&self, time: MediaTime) -> usize {
        (time.as_secs_f64() * f64::from(self.rate)).round().max(0.0) as usize
    }

    /// Adds the samples that start at `pts`. Until the target is reached, what
    /// comes before it is dropped, and silence stands in for what is missing
    /// after it.
    pub fn push(&mut self, pts: MediaTime, samples: &[f32]) {
        let frames = samples.len() / self.channels;
        let mut from = 0;
        if !self.started {
            let early = self.frames_in(self.target - pts);
            if early >= frames {
                return;
            }
            from = early;
            let gap = pts - self.target;
            if gap > MediaTime::ZERO && gap <= LONGEST_SILENCE {
                let silence = self.frames_in(gap) * self.channels;
                self.samples.extend(std::iter::repeat_n(0.0, silence));
            }
            self.started = true;
        }
        self.samples
            .extend(&samples[from * self.channels..frames * self.channels]);
    }

    /// Fills `out`, which holds whole frames and no more than there are.
    pub fn take(&mut self, out: &mut [f32]) {
        let count = out.len().min(self.samples.len());
        for (to, from) in out.iter_mut().zip(self.samples.drain(..count)) {
            *to = from;
        }
        out[count..].fill(0.0);
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue of one channel at 1 000 frames a second: a frame is a millisecond.
    fn queue(target_ms: i64) -> SampleQueue {
        SampleQueue::new(1, 1_000, ms(target_ms))
    }

    fn ms(n: i64) -> MediaTime {
        MediaTime::from_micros(n * 1_000)
    }

    fn all(queue: &mut SampleQueue) -> Vec<f32> {
        let mut out = vec![9.0; queue.frames()];
        queue.take(&mut out);
        out
    }

    #[test]
    fn what_comes_before_the_target_is_not_played() {
        let mut queue = queue(5);
        queue.push(ms(0), &[0.0, 1.0, 2.0]);
        assert!(queue.is_empty());
        queue.push(ms(3), &[3.0, 4.0, 5.0, 6.0]);
        queue.push(ms(7), &[7.0]);
        assert_eq!(all(&mut queue), [5.0, 6.0, 7.0]);
        assert_eq!(queue.base(), ms(5));
    }

    #[test]
    fn silence_stands_for_what_is_missing_after_the_target() {
        let mut queue = queue(0);
        queue.push(ms(2), &[1.0]);
        assert_eq!(all(&mut queue), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_huge_gap_is_not_filled() {
        let mut queue = queue(0);
        queue.push(ms(3_600_000), &[1.0]);
        assert_eq!(queue.frames(), 1);
    }

    #[test]
    fn channels_stay_together_and_a_short_queue_ends_in_silence() {
        let mut queue = SampleQueue::new(2, 1_000, ms(1));
        queue.push(ms(0), &[1.0, 2.0, 3.0, 4.0]);
        let mut out = [9.0; 4];
        queue.take(&mut out);
        assert_eq!(out, [3.0, 4.0, 0.0, 0.0]);
    }
}
