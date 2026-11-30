//! The services of Spectrifex. They work only against the ports of
//! `spectrifex-domain`, so they are tested with fakes and without touching the
//! system. See `ARCHITECTURE.md`.

#![forbid(unsafe_code)]

pub mod command;
pub mod playback_service;
pub mod status;
#[cfg(test)]
mod testing;

pub use command::{Command, Output};
pub use status::StatusService;
