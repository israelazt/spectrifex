//! The states of a playback and the only ways from one to another.

use crate::media::MediaTime;

/// What the player is doing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Playback {
    #[default]
    Empty,
    Opening,
    Paused,
    Playing,
    /// Looking for a moment; `resume` says whether it plays when it gets there.
    Seeking {
        resume: bool,
    },
    Ended,
    /// Why the file cannot be played, said for the user.
    Failed(String),
}

/// What happens to a playback: orders of the user and news of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackEvent {
    Open,
    FirstFrame,
    Play,
    Pause,
    Seek,
    SeekDone,
    Ended,
    Failed(String),
    Close,
}

/// A state without its data, to look it up in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Empty,
    Opening,
    Paused,
    Playing,
    SeekingToPause,
    SeekingToPlay,
    Ended,
    Failed,
}

/// An event without its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    Open,
    FirstFrame,
    Play,
    Pause,
    Seek,
    SeekDone,
    Ended,
    Failed,
    Close,
}

/// Every transition there is, as (from, on, to). What is not here is not allowed.
const TRANSITIONS: &[(State, On, State)] = {
    use State as S;
    &[
        (S::Empty, On::Open, S::Opening),
        (S::Opening, On::Open, S::Opening),
        (S::Opening, On::FirstFrame, S::Paused),
        (S::Opening, On::Failed, S::Failed),
        (S::Opening, On::Close, S::Empty),
        (S::Paused, On::Open, S::Opening),
        (S::Paused, On::Play, S::Playing),
        (S::Paused, On::Seek, S::SeekingToPause),
        (S::Paused, On::Ended, S::Ended),
        (S::Paused, On::Failed, S::Failed),
        (S::Paused, On::Close, S::Empty),
        (S::Playing, On::Open, S::Opening),
        (S::Playing, On::Pause, S::Paused),
        (S::Playing, On::Seek, S::SeekingToPlay),
        (S::Playing, On::Ended, S::Ended),
        (S::Playing, On::Failed, S::Failed),
        (S::Playing, On::Close, S::Empty),
        (S::SeekingToPause, On::Open, S::Opening),
        (S::SeekingToPause, On::Play, S::SeekingToPlay),
        (S::SeekingToPause, On::Seek, S::SeekingToPause),
        (S::SeekingToPause, On::SeekDone, S::Paused),
        (S::SeekingToPause, On::Ended, S::Ended),
        (S::SeekingToPause, On::Failed, S::Failed),
        (S::SeekingToPause, On::Close, S::Empty),
        (S::SeekingToPlay, On::Open, S::Opening),
        (S::SeekingToPlay, On::Pause, S::SeekingToPause),
        (S::SeekingToPlay, On::Seek, S::SeekingToPlay),
        (S::SeekingToPlay, On::SeekDone, S::Playing),
        (S::SeekingToPlay, On::Ended, S::Ended),
        (S::SeekingToPlay, On::Failed, S::Failed),
        (S::SeekingToPlay, On::Close, S::Empty),
        (S::Ended, On::Open, S::Opening),
        // Playing again is a seek to the start: see `rewind_target`.
        (S::Ended, On::Play, S::SeekingToPlay),
        (S::Ended, On::Seek, S::SeekingToPause),
        (S::Ended, On::Failed, S::Failed),
        (S::Ended, On::Close, S::Empty),
        (S::Failed, On::Open, S::Opening),
        (S::Failed, On::Close, S::Empty),
    ]
};

fn state_of(playback: &Playback) -> State {
    match playback {
        Playback::Empty => State::Empty,
        Playback::Opening => State::Opening,
        Playback::Paused => State::Paused,
        Playback::Playing => State::Playing,
        Playback::Seeking { resume: false } => State::SeekingToPause,
        Playback::Seeking { resume: true } => State::SeekingToPlay,
        Playback::Ended => State::Ended,
        Playback::Failed(_) => State::Failed,
    }
}

fn kind_of(event: &PlaybackEvent) -> On {
    match event {
        PlaybackEvent::Open => On::Open,
        PlaybackEvent::FirstFrame => On::FirstFrame,
        PlaybackEvent::Play => On::Play,
        PlaybackEvent::Pause => On::Pause,
        PlaybackEvent::Seek => On::Seek,
        PlaybackEvent::SeekDone => On::SeekDone,
        PlaybackEvent::Ended => On::Ended,
        PlaybackEvent::Failed(_) => On::Failed,
        PlaybackEvent::Close => On::Close,
    }
}

/// The state after `event`, or `None` when that transition is not allowed.
pub fn next(state: &Playback, event: PlaybackEvent) -> Option<Playback> {
    let (from, on) = (state_of(state), kind_of(&event));
    let to = TRANSITIONS
        .iter()
        .find(|(f, o, _)| *f == from && *o == on)?
        .2;
    Some(match to {
        State::Empty => Playback::Empty,
        State::Opening => Playback::Opening,
        State::Paused => Playback::Paused,
        State::Playing => Playback::Playing,
        State::SeekingToPause => Playback::Seeking { resume: false },
        State::SeekingToPlay => Playback::Seeking { resume: true },
        State::Ended => Playback::Ended,
        State::Failed => match event {
            PlaybackEvent::Failed(reason) => Playback::Failed(reason),
            // The table only reaches `Failed` on a failure.
            _ => return None,
        },
    })
}

/// Where the session has to seek before `event` takes effect: playing again a
/// file that ended starts from zero.
pub fn rewind_target(state: &Playback, event: &PlaybackEvent) -> Option<MediaTime> {
    (*state == Playback::Ended && *event == PlaybackEvent::Play).then_some(MediaTime::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Playback, events: &[PlaybackEvent]) -> Playback {
        events.iter().fold(start, |state, event| {
            next(&state, event.clone())
                .unwrap_or_else(|| panic!("{event:?} is not allowed in {state:?}"))
        })
    }

    #[test]
    fn a_paused_video_stays_paused_after_a_seek() {
        let end = after(
            Playback::Paused,
            &[PlaybackEvent::Seek, PlaybackEvent::SeekDone],
        );
        assert_eq!(end, Playback::Paused);
    }

    #[test]
    fn a_playing_video_resumes_after_a_seek() {
        let seeking = after(
            Playback::Playing,
            &[PlaybackEvent::Seek, PlaybackEvent::Seek],
        );
        assert_eq!(seeking, Playback::Seeking { resume: true });
        assert_eq!(
            after(seeking, &[PlaybackEvent::SeekDone]),
            Playback::Playing
        );
    }

    #[test]
    fn play_and_pause_during_a_seek_decide_what_happens_when_it_arrives() {
        let seek = PlaybackEvent::Seek;
        let end = after(
            Playback::Paused,
            &[seek.clone(), PlaybackEvent::Play, PlaybackEvent::SeekDone],
        );
        assert_eq!(end, Playback::Playing);
        let end = after(
            Playback::Playing,
            &[seek, PlaybackEvent::Pause, PlaybackEvent::SeekDone],
        );
        assert_eq!(end, Playback::Paused);
    }

    #[test]
    fn the_end_goes_to_ended_and_play_restarts_from_zero() {
        let ended = after(Playback::Playing, &[PlaybackEvent::Ended]);
        assert_eq!(ended, Playback::Ended);
        assert_eq!(
            rewind_target(&ended, &PlaybackEvent::Play),
            Some(MediaTime::ZERO)
        );
        assert_eq!(
            after(ended, &[PlaybackEvent::Play, PlaybackEvent::SeekDone]),
            Playback::Playing
        );
        assert_eq!(rewind_target(&Playback::Paused, &PlaybackEvent::Play), None);
    }

    #[test]
    fn a_failed_open_goes_to_failed_and_open_again_is_allowed() {
        let reason = "broken".to_string();
        let failed = after(
            Playback::Empty,
            &[PlaybackEvent::Open, PlaybackEvent::Failed(reason.clone())],
        );
        assert_eq!(failed, Playback::Failed(reason));
        assert_eq!(after(failed, &[PlaybackEvent::Open]), Playback::Opening);
    }

    #[test]
    fn transitions_not_in_the_table_are_rejected() {
        let rejected = [
            (Playback::Empty, PlaybackEvent::Play),
            (Playback::Empty, PlaybackEvent::Failed("x".into())),
            (Playback::Opening, PlaybackEvent::Play),
            (Playback::Paused, PlaybackEvent::Pause),
            (Playback::Playing, PlaybackEvent::FirstFrame),
            (Playback::Paused, PlaybackEvent::SeekDone),
            (Playback::Failed("x".into()), PlaybackEvent::Play),
        ];
        for (state, event) in rejected {
            assert_eq!(next(&state, event.clone()), None, "{state:?} on {event:?}");
        }
    }

    #[test]
    fn no_state_and_event_appear_twice_in_the_table() {
        for (i, (from, on, _)) in TRANSITIONS.iter().enumerate() {
            let again = TRANSITIONS[i + 1..]
                .iter()
                .any(|(f, o, _)| f == from && o == on);
            assert!(!again, "{from:?} on {on:?} is twice in the table");
        }
    }
}
