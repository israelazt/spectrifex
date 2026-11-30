//! What the user can ask of the player, from the keyboard, the mouse or the
//! window.

use std::path::PathBuf;

use crate::media::MediaTime;
use crate::speed::Speed;

/// Where a seek goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeekTarget {
    Time(MediaTime),
    /// A point of the progress bar: 0.0 is the start and 1.0 the end.
    Fraction(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Open(PathBuf),
    /// Ask the user for a file to open.
    PickFile,
    TogglePlay,
    Seek(SeekTarget),
    /// Forward or back from where it is, in milliseconds.
    SeekRelative(i64),
    /// One frame forward (`true`) or back.
    StepFrame(bool),
    /// In points of the 0 to 100 volume.
    VolumeDelta(i32),
    ToggleMute,
    SetSpeed(Speed),
    /// Places up or down the list of speeds.
    SpeedStep(i32),
    ToggleFullScreen,
    ExitFullScreen,
    PointerMoved,
    Close,
}
