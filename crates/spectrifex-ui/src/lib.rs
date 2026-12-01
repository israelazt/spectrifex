//! The look of Spectrifex: what the window shows and what a click means, from
//! the model alone. It only builds data (`DrawList`, `Action`); the platform
//! paints it.

#![forbid(unsafe_code)]

pub mod icons;
pub mod layout;
pub mod theme;
pub mod titlebar;

/// The icon font (Lucide, cut down to the icons used): the program hands it to
/// the platform, which keeps it private and never installs it.
pub const LUCIDE_FONT: &[u8] = include_bytes!("../assets/fonts/lucide.ttf");
