//! The geometry of the picture, in whole pixels.

use serde::Serialize;

/// A size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

/// A rectangle in pixels; `x` and `y` are its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// How much the picture has to be turned to be seen upright, clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    #[default]
    None,
    Clockwise90,
    Half,
    Clockwise270,
}

/// The largest rectangle with the shape of the picture that fits in `area`,
/// centred in it: bars go above and below or at the sides. `sample_aspect` is
/// the shape of one stored pixel; one with a zero in it counts as square. A
/// picture without a size gets an empty rectangle.
pub fn fit(video: PixelSize, sample_aspect: (u32, u32), rotation: Rotation, area: Rect) -> Rect {
    let (across, down) = match sample_aspect {
        (0, _) | (_, 0) => (1, 1),
        shape => shape,
    };
    // The shape on screen, as two lengths in the same unit.
    let wide = u128::from(video.width) * u128::from(across);
    let tall = u128::from(video.height) * u128::from(down);
    let (wide, tall) = match rotation {
        Rotation::None | Rotation::Half => (wide, tall),
        Rotation::Clockwise90 | Rotation::Clockwise270 => (tall, wide),
    };
    if wide == 0 || tall == 0 || area.width == 0 || area.height == 0 {
        return centred(PixelSize::default(), area);
    }
    let full_height = scaled(area.width, tall, wide);
    let size = if full_height <= area.height {
        PixelSize {
            width: area.width,
            height: full_height,
        }
    } else {
        PixelSize {
            width: scaled(area.height, wide, tall),
            height: area.height,
        }
    };
    centred(size, area)
}

/// `length * to / from` to the nearest pixel, never less than one.
fn scaled(length: u32, to: u128, from: u128) -> u32 {
    let pixels = (u128::from(length) * to + from / 2) / from;
    u32::try_from(pixels).unwrap_or(u32::MAX).max(1)
}

/// A rectangle of `size` (never larger than `area`) in the middle of `area`.
fn centred(size: PixelSize, area: Rect) -> Rect {
    let margin = |outer: u32, inner: u32| i32::try_from((outer - inner) / 2).unwrap_or(0);
    Rect {
        x: area.x + margin(area.width, size.width),
        y: area.y + margin(area.height, size.height),
        width: size.width,
        height: size.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: (u32, u32) = (1, 1);

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn picture(width: u32, height: u32) -> PixelSize {
        PixelSize { width, height }
    }

    fn upright(video: PixelSize, area: Rect) -> Rect {
        fit(video, SQUARE, Rotation::None, area)
    }

    #[test]
    fn a_16_by_9_video_fills_a_16_by_9_area() {
        let area = rect(0, 56, 1280, 720);
        assert_eq!(upright(picture(1920, 1080), area), area);
    }

    #[test]
    fn a_4_by_3_video_in_a_16_by_9_area_gets_bars_at_the_sides() {
        let got = upright(picture(640, 480), rect(0, 0, 1920, 1080));
        assert_eq!(got, rect(240, 0, 1440, 1080));
    }

    #[test]
    fn a_wide_cinema_video_gets_bars_above_and_below() {
        let got = upright(picture(1920, 804), rect(0, 0, 1920, 1080));
        assert_eq!(got, rect(0, 138, 1920, 804));
    }

    #[test]
    fn an_anamorphic_video_takes_the_shape_of_its_pixels() {
        let got = fit(
            picture(720, 576),
            (16, 15),
            Rotation::None,
            rect(0, 0, 1000, 576),
        );
        assert_eq!(got, rect(116, 0, 768, 576));
    }

    #[test]
    fn a_video_turned_a_quarter_swaps_its_sides() {
        let area = rect(0, 0, 1920, 1080);
        for quarter in [Rotation::Clockwise90, Rotation::Clockwise270] {
            let got = fit(picture(1920, 1080), SQUARE, quarter, area);
            assert_eq!(got, rect(656, 0, 608, 1080));
        }
        let half = fit(picture(1920, 1080), SQUARE, Rotation::Half, area);
        assert_eq!(half, area);
    }

    #[test]
    fn tiny_empty_and_broken_sizes_do_not_panic() {
        let dot = rect(3, 4, 1, 1);
        assert_eq!(upright(picture(1920, 1080), dot), dot);
        assert_eq!(upright(picture(1, u32::MAX), dot), dot);
        let nothing = upright(picture(0, 0), rect(0, 0, 100, 100));
        assert_eq!(nothing, rect(50, 50, 0, 0));
        assert_eq!(upright(picture(16, 9), Rect::default()), Rect::default());
        let unknown = fit(picture(100, 100), (0, 0), Rotation::None, dot);
        assert_eq!(unknown, dot);
    }
}
