//! What the interface asks to be drawn, as data: the interface builds the list
//! and the platform paints it, in order, in physical pixels.

use crate::layout::Rect;

/// A colour with its opacity (`a` 255 is opaque).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// The letters of the interface. The platform knows which system font each is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Ui,
    UiBold,
    Mono,
    MonoBold,
}

/// Where a line of text sits inside its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
}

/// A colour at a point of a gradient: `at` goes from 0.0, the left, to 1.0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub at: f32,
    pub color: Rgba,
}

/// One thing to draw. A circle is the one that fits in its square.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    RoundedRect {
        area: Rect,
        radius: f32,
        color: Rgba,
    },
    Circle {
        area: Rect,
        color: Rgba,
    },
    /// A rounded rectangle filled from left to right.
    Gradient {
        area: Rect,
        radius: f32,
        stops: Vec<Stop>,
    },
    /// Light around a rounded rectangle, fading out over `spread` pixels.
    Glow {
        area: Rect,
        radius: f32,
        spread: f32,
        color: Rgba,
    },
    /// One line, centred vertically in `area` and placed inside it as `align`
    /// says. What does not fit is cut off at the edge of `area`.
    Text {
        area: Rect,
        align: Align,
        text: String,
        font: Font,
        size: f32,
        color: Rgba,
    },
    /// A glyph of the icon font (Lucide), centred in `area`.
    Icon {
        area: Rect,
        glyph: char,
        size: f32,
        color: Rgba,
    },
}

/// What to draw, from back to front.
pub type DrawList = Vec<Draw>;
