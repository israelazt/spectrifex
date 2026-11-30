//! The graphics card: one Direct3D 11 device shared by the decoder and the
//! screen, so a frame never leaves it.

mod device;
// The presenter (task 5.3) puts it on the screen; until then only its test does.
#[allow(dead_code)]
mod painter;

pub use device::Gpu;
