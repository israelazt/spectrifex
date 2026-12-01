//! The icons of the interface: always Lucide. Each code was read from the
//! `info.json` of `lucide-static` (see `THIRD_PARTY.md`), and the name of the
//! icon in Lucide goes next to it. `tools/subset_fonts.py` cuts the font down
//! to the codes written here.

/// `play`
pub const PLAY: char = '\u{e13c}';
/// `pause`
pub const PAUSE: char = '\u{e12e}';
/// `rotate-ccw`: five seconds back.
pub const BACK: char = '\u{e148}';
/// `rotate-cw`: five seconds forward.
pub const FORWARD: char = '\u{e149}';
/// `chevron-down`: the speed menu.
pub const MENU: char = '\u{e06d}';
/// `volume-2`: above half.
pub const VOLUME_HIGH: char = '\u{e1ab}';
/// `volume-1`
pub const VOLUME_LOW: char = '\u{e1aa}';
/// `volume-x`: muted.
pub const VOLUME_MUTED: char = '\u{e1ac}';
/// `maximize`
pub const FULL_SCREEN: char = '\u{e112}';
/// `minimize`
pub const EXIT_FULL_SCREEN: char = '\u{e11a}';
/// `minus`: the title bar.
pub const MINIMIZE: char = '\u{e11c}';
/// `square`: the title bar.
pub const MAXIMIZE: char = '\u{e167}';
/// `copy`: the title bar of a maximized window.
pub const RESTORE: char = '\u{e09e}';
/// `x`: the title bar.
pub const CLOSE: char = '\u{e1b2}';
/// `film`: no file.
pub const EMPTY: char = '\u{e0d0}';

/// Every icon, for the test of the font.
pub const ALL: [char; 15] = [
    PLAY,
    PAUSE,
    BACK,
    FORWARD,
    MENU,
    VOLUME_HIGH,
    VOLUME_LOW,
    VOLUME_MUTED,
    FULL_SCREEN,
    EXIT_FULL_SCREEN,
    MINIMIZE,
    MAXIMIZE,
    RESTORE,
    CLOSE,
    EMPTY,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn be16(bytes: &[u8], at: usize) -> usize {
        usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
    }

    fn be32(bytes: &[u8], at: usize) -> usize {
        u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
    }

    /// Where the `cmap` table is.
    fn cmap(font: &[u8]) -> usize {
        (0..be16(font, 4))
            .map(|i| 12 + 16 * i)
            .find(|&entry| &font[entry..entry + 4] == b"cmap")
            .map(|entry| be32(font, entry + 8))
            .expect("the font has a cmap table")
    }

    /// Whether the `cmap` (format 4, the one for the Basic Multilingual Plane)
    /// maps `code` to a glyph other than 0.
    fn has_glyph(font: &[u8], code: usize) -> bool {
        let table = cmap(font);
        let subtable = (0..be16(font, table + 2))
            .map(|i| table + be32(font, table + 4 + 8 * i + 4))
            .find(|&at| be16(font, at) == 4)
            .expect("a format 4 subtable");
        let segments = be16(font, subtable + 6) / 2;
        let ends = subtable + 14;
        let starts = ends + 2 * segments + 2;
        let deltas = starts + 2 * segments;
        let offsets = deltas + 2 * segments;
        (0..segments).any(|s| {
            let (end, start) = (be16(font, ends + 2 * s), be16(font, starts + 2 * s));
            if code < start || code > end {
                return false;
            }
            let (delta, offset) = (be16(font, deltas + 2 * s), be16(font, offsets + 2 * s));
            let glyph = if offset == 0 {
                (code + delta) & 0xFFFF
            } else {
                let at = offsets + 2 * s + offset + 2 * (code - start);
                match be16(font, at) {
                    0 => 0,
                    g => (g + delta) & 0xFFFF,
                }
            };
            glyph != 0
        })
    }

    #[test]
    fn every_icon_has_a_glyph_in_the_cut_font() {
        for icon in ALL {
            assert!(
                has_glyph(crate::LUCIDE_FONT, icon as usize),
                "U+{:04X} is not in the cut font: run tools/subset_fonts.py",
                icon as u32
            );
        }
    }

    #[test]
    fn the_test_notices_a_glyph_that_is_missing() {
        assert!(!has_glyph(crate::LUCIDE_FONT, 0xE000));
    }

    #[test]
    fn no_icon_is_listed_twice() {
        let mut all = ALL.to_vec();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), ALL.len());
    }
}
