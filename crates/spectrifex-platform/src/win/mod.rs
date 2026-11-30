//! Small pieces of Windows the engine's threads wait on.

mod event;
mod timer;

pub use event::{wait_any, Event};
pub use timer::Timer;
