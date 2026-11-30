//! What the player remembers from one run to the next.

use serde::{Deserialize, Serialize};

use crate::volume::MAX_PERCENT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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

impl Settings {
    /// The text of the settings file.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Reads a settings file: what it does not say takes its default and a
    /// volume out of range its nearest end. `None` when it is not settings.
    pub fn from_json(text: &str) -> Option<Self> {
        let read: Self = serde_json::from_str(text).ok()?;
        Some(Self {
            volume: read.volume.clamp(0, MAX_PERCENT),
            ..read
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_survive_the_trip_through_their_file() {
        let settings = Settings {
            volume: 35,
            muted: true,
        };
        assert_eq!(Settings::from_json(&settings.to_json()), Some(settings));
    }

    #[test]
    fn a_file_with_less_or_with_nonsense_is_still_usable_or_refused() {
        let partial = Settings::from_json(r#"{"muted":true}"#).unwrap();
        assert_eq!((partial.volume, partial.muted), (100, true));
        assert_eq!(
            Settings::from_json(r#"{"volume":900}"#).unwrap().volume,
            100
        );
        assert_eq!(Settings::from_json("not settings"), None);
    }
}
