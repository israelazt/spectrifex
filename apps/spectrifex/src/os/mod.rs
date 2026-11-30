//! What the program itself asks of each system.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{search_dlls_safely, WindowHost};
