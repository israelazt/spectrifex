//! What whoever shows the video does next, given what waits at the head of the
//! queue of decoded frames.

use crate::media::MediaTime;
use crate::sync::{decide_frame, FrameDecision};

/// What is first in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    Nothing,
    Frame {
        pts: MediaTime,
    },
    /// No frame comes after this until a seek.
    End,
}

/// How things stand when the question is asked.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    pub playing: bool,
    /// The first picture after opening or after the latest seek is up.
    pub arrived: bool,
    /// Where the master clock is.
    pub clock: MediaTime,
    /// The time between two refreshes of the screen.
    pub refresh: MediaTime,
    /// Until when the last picture shown has to stay.
    pub last_ends: MediaTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextStep {
    /// Nothing to do until something happens.
    Wait,
    /// The first picture after a seek: shown whatever the clock says, because
    /// what leads the clock waits for it.
    ShowFirst,
    Show,
    /// Its moment is gone.
    Drop,
    /// Ask again when the clock gets here.
    SleepUntil(MediaTime),
    /// The seek gave no picture at all: what waits for one can go on.
    NothingToShow,
    /// The video is over.
    Finish,
}

pub fn next_step(head: Head, moment: &Moment) -> NextStep {
    match head {
        Head::Nothing => NextStep::Wait,
        Head::Frame { .. } if !moment.arrived => NextStep::ShowFirst,
        Head::End if !moment.arrived => NextStep::NothingToShow,
        _ if !moment.playing => NextStep::Wait,
        Head::Frame { pts } => match decide_frame(pts, moment.clock, moment.refresh) {
            FrameDecision::Show => NextStep::Show,
            FrameDecision::Drop => NextStep::Drop,
            FrameDecision::WaitUntil(time) => NextStep::SleepUntil(time),
        },
        Head::End if moment.clock < moment.last_ends => NextStep::SleepUntil(moment.last_ends),
        Head::End => NextStep::Finish,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: i64) -> MediaTime {
        MediaTime::from_micros(millis * 1_000)
    }

    /// Playing at one second, on a screen of 100 Hz.
    fn playing() -> Moment {
        Moment {
            playing: true,
            arrived: true,
            clock: ms(1_000),
            refresh: ms(10),
            last_ends: ms(1_000),
        }
    }

    fn frame(millis: i64) -> Head {
        Head::Frame { pts: ms(millis) }
    }

    #[test]
    fn the_first_picture_of_a_seek_is_shown_even_while_paused() {
        let paused = Moment {
            playing: false,
            arrived: false,
            ..playing()
        };
        assert_eq!(next_step(frame(9_000), &paused), NextStep::ShowFirst);
        assert_eq!(next_step(Head::End, &paused), NextStep::NothingToShow);
    }

    #[test]
    fn paused_with_a_picture_up_nothing_else_is_done() {
        let paused = Moment {
            playing: false,
            ..playing()
        };
        for head in [Head::Nothing, frame(0), frame(1_000), Head::End] {
            assert_eq!(next_step(head, &paused), NextStep::Wait, "{head:?}");
        }
    }

    #[test]
    fn playing_a_frame_follows_the_clock() {
        assert_eq!(next_step(frame(1_000), &playing()), NextStep::Show);
        assert_eq!(next_step(frame(900), &playing()), NextStep::Drop);
        assert_eq!(
            next_step(frame(1_040), &playing()),
            NextStep::SleepUntil(ms(1_035))
        );
        assert_eq!(next_step(Head::Nothing, &playing()), NextStep::Wait);
    }

    #[test]
    fn the_video_ends_when_the_last_picture_has_had_its_time() {
        let early = Moment {
            last_ends: ms(1_030),
            ..playing()
        };
        assert_eq!(
            next_step(Head::End, &early),
            NextStep::SleepUntil(ms(1_030))
        );
        assert_eq!(next_step(Head::End, &playing()), NextStep::Finish);
    }
}
