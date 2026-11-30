//! The graphics card: one Direct3D 11 device shared by the decoder and the
//! screen, so a frame never leaves it.

mod device;

pub use device::Gpu;
