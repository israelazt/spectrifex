//! The rules and the data of Spectrifex. No Windows, no threads, no disk, no
//! network: the system is reached only through the traits in [`ports`].
//! See `ARCHITECTURE.md`.

#![forbid(unsafe_code)]

pub mod color;
pub mod example;
pub mod layout;
pub mod log;
pub mod media;
pub mod playback;
pub mod ports;
pub mod sync;
pub mod tracks;
