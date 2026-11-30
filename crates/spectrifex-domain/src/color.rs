//! Which colour space a picture is in, said in a neutral way: the platform
//! translates it to what the system calls it.

use crate::media::{ColorMatrix, Colorimetry, Transfer};

/// Pictures at least this tall are taken as BT.709 when the file does not say.
const HD_HEIGHT: u32 = 720;

/// A colour space of a decoded picture. "Limited" uses 16 to 235.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpaceId {
    Bt601Limited,
    Bt601Full,
    Bt709Limited,
    Bt709Full,
    Bt2020Limited,
    Bt2020Full,
    Bt2020PqLimited,
    Bt2020PqFull,
}

/// One row of the table: matrix, curve, full range and what they are.
type Row = (ColorMatrix, Transfer, bool, ColorSpaceId);

const SPACES: [Row; 8] = {
    use ColorMatrix::{Bt2020, Bt601, Bt709};
    use ColorSpaceId as Id;
    use Transfer::{Pq, Sdr};
    [
        (Bt601, Sdr, false, Id::Bt601Limited),
        (Bt601, Sdr, true, Id::Bt601Full),
        (Bt709, Sdr, false, Id::Bt709Limited),
        (Bt709, Sdr, true, Id::Bt709Full),
        (Bt2020, Sdr, false, Id::Bt2020Limited),
        (Bt2020, Sdr, true, Id::Bt2020Full),
        (Bt2020, Pq, false, Id::Bt2020PqLimited),
        (Bt2020, Pq, true, Id::Bt2020PqFull),
    ]
};

/// The colour space of a picture `height` pixels tall. A PQ picture is always
/// BT.2020; without a matrix, HD is BT.709 and the rest BT.601.
pub fn color_space(color: &Colorimetry, height: u32) -> ColorSpaceId {
    let matrix = match (color.transfer, color.matrix) {
        (Transfer::Pq, _) => ColorMatrix::Bt2020,
        (Transfer::Sdr, Some(matrix)) => matrix,
        (Transfer::Sdr, None) if height >= HD_HEIGHT => ColorMatrix::Bt709,
        (Transfer::Sdr, None) => ColorMatrix::Bt601,
    };
    SPACES
        .iter()
        .find(|row| (row.0, row.1, row.2) == (matrix, color.transfer, color.full_range))
        .map_or(ColorSpaceId::Bt709Limited, |row| row.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(matrix: Option<ColorMatrix>, transfer: Transfer, full_range: bool) -> ColorSpaceId {
        let color = Colorimetry {
            matrix,
            transfer,
            full_range,
        };
        color_space(&color, 1080)
    }

    #[test]
    fn every_row_of_the_table_is_found_by_what_it_says() {
        for (matrix, transfer, full_range, expected) in SPACES {
            assert_eq!(space(Some(matrix), transfer, full_range), expected);
        }
    }

    #[test]
    fn without_a_matrix_hd_is_709_and_smaller_is_601() {
        let silent = Colorimetry::default();
        assert_eq!(color_space(&silent, 2160), ColorSpaceId::Bt709Limited);
        assert_eq!(color_space(&silent, 720), ColorSpaceId::Bt709Limited);
        assert_eq!(color_space(&silent, 719), ColorSpaceId::Bt601Limited);
        assert_eq!(color_space(&silent, 480), ColorSpaceId::Bt601Limited);
    }

    #[test]
    fn a_pq_picture_is_bt_2020_whatever_its_matrix_says() {
        let expected = ColorSpaceId::Bt2020PqLimited;
        assert_eq!(space(None, Transfer::Pq, false), expected);
        assert_eq!(
            space(Some(ColorMatrix::Bt709), Transfer::Pq, false),
            expected
        );
    }
}
