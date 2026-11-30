//! The rules and the data of Spectrifex. No Windows, no threads, no disk, no
//! network: the system is reached only through the traits in [`ports`].
//! See `ARCHITECTURE.md`.

#![forbid(unsafe_code)]

pub mod action;
pub mod color;
pub mod decode_report;
pub mod draw;
pub mod events;
pub mod keys;
pub mod layout;
pub mod log;
pub mod media;
pub mod media_files;
pub mod media_report;
pub mod model;
pub mod playback;
pub mod ports;
pub mod presentation;
pub mod settings;
pub mod speed;
pub mod sync;
pub mod texts;
pub mod timecode;
pub mod tracks;
pub mod volume;
