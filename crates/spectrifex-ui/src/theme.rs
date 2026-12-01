//! The colours of the interface, each written once (see "Tema" in the plan).

use spectrifex_domain::draw::{Rgba, Stop};

/// An opaque colour from `0xRRGGBB`.
pub const fn rgb(hex: u32) -> Rgba {
    Rgba {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
        a: 255,
    }
}

/// The same colour with another opacity, in percent.
pub const fn percent(color: Rgba, opacity: u32) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: (255 * opacity / 100) as u8,
    }
}

pub const TITLE_BG: Rgba = rgb(0x0F0F0F);
pub const TITLE_TEXT: Rgba = rgb(0xE6E6E6);
pub const VIDEO_BG: Rgba = rgb(0x000000);
pub const CARD_BG: Rgba = percent(rgb(0x1C1D1D), 92);
pub const CONTROL_BG: Rgba = rgb(0x202020);
pub const TRACK: Rgba = rgb(0x353535);
pub const ACCENT: Rgba = rgb(0x00F2AA);
pub const VOLUME: Rgba = rgb(0x3CF0EF);
pub const THUMB: Rgba = rgb(0xFFFFFF);
pub const TEXT_DIM: Rgba = rgb(0xBDBDBD);
pub const GLOW: Rgba = percent(ACCENT, 35);
/// A button of the title bar under the mouse.
pub const TITLE_HOVER: Rgba = rgb(0x262626);
/// The close button under the mouse.
pub const CLOSE_HOVER: Rgba = rgb(0xC42B1C);

/// The colours of what has been played, along the filled part of the bar.
pub fn fill_stops() -> Vec<Stop> {
    vec![
        Stop {
            at: 0.0,
            color: rgb(0x07F3AC),
        },
        Stop {
            at: 0.5,
            color: rgb(0xBBFEDF),
        },
        Stop {
            at: 1.0,
            color: rgb(0x50F0F7),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_from_its_hexadecimal_digits() {
        assert_eq!(
            (ACCENT.r, ACCENT.g, ACCENT.b, ACCENT.a),
            (0x00, 0xF2, 0xAA, 255)
        );
    }

    #[test]
    fn the_card_is_slightly_see_through() {
        assert_eq!(CARD_BG.a, 234);
        assert_eq!(GLOW.a, 89);
    }
}
