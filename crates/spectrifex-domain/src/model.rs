//! What the interface sees of the player.

use crate::speed::Speed;

/// What fills the window under the title bar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum View {
    /// No file.
    #[default]
    Empty,
    /// A file that cannot be played, in two lines.
    Error {
        title: String,
        reason: String,
    },
    Video,
}

/// Everything the card of controls shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    /// The name of the file; empty without one.
    pub title: String,
    /// The written position and length of the file.
    pub position: String,
    pub duration: String,
    /// How much of the file is behind, 0.0 to 1.0.
    pub progress: f64,
    /// The length in seconds, to name the moment under the mouse; zero when
    /// it is not known.
    pub duration_secs: f64,
    /// Whether it is playing, or about to: the button shows "pause".
    pub playing: bool,
    /// 0 to 100.
    pub volume: i32,
    pub muted: bool,
    pub speed: Speed,
    pub controls_visible: bool,
    pub full_screen: bool,
    pub view: View,
    /// Grows only when something above changes: the card is painted again
    /// only then.
    pub revision: u64,
}
