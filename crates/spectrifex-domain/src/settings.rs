//! What the player remembers from one run to the next.

use crate::volume::MAX_PERCENT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// 0 to 100, as the user sees it.
    pub volume: i32,
    pub muted: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: MAX_PERCENT,
            muted: false,
        }
    }
}
