//! What the interface knows of the mouse and of the files being dragged.

/// Where the pointer is, in physical pixels, and what it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pointer {
    /// `None` when it is outside the window.
    pub position: Option<(i32, i32)>,
    /// A file is being dragged over the window.
    pub file_over: bool,
}

impl Pointer {
    pub fn at(x: i32, y: i32) -> Self {
        Self {
            position: Some((x, y)),
            file_over: false,
        }
    }
}
