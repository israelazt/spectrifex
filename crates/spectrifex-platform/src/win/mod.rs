//! Small pieces of Windows the engine's threads wait on.

mod event;

pub use event::{wait_any, Event};
