//! Where each piece of the window goes, in physical pixels. The numbers are
//! logical pixels (the plan's "Medidas") times the scale of the monitor, and
//! they live only here.

use spectrifex_domain::layout::{PixelSize, Rect};

pub const TITLE_HEIGHT: f32 = 56.0;
/// The width of a button of the title bar.
pub const TITLE_BUTTON: f32 = 46.0;
/// How far from the edge of the window a resize starts.
pub const EDGE: f32 = 8.0;
pub const MIN_WINDOW: (f32, f32) = (480.0, 270.0);

const CARD_MAX_WIDTH: f32 = 1024.0;
const CARD_HEIGHT: f32 = 102.0;
const CARD_LIFT: f32 = 24.0;
const MARGIN: f32 = 16.0;
const BAR_CENTRE: f32 = 21.0;
const BAR_HEIGHT: f32 = 8.0;
/// How tall the area that answers to a click on the bar is.
const BAR_REACH: f32 = 28.0;
const ROW_CENTRE: f32 = 64.0;
const PLAY: f32 = 44.0;
const SKIP: f32 = 32.0;
const SKIP_DISTANCE: f32 = 48.0;
const SPEED_DISTANCE: f32 = 64.0;
const SPEED_WIDTH: f32 = 72.0;
const SPEED_HEIGHT: f32 = 28.0;
const ICON_BUTTON: f32 = 32.0;
const VOLUME_BAR: (f32, f32) = (56.0, 4.0);
const VOLUME_GAP: f32 = 8.0;
const VOLUME_FROM_RIGHT: f32 = 64.0;
/// Under this width (logical) the speed and the volume bar are hidden.
const NARROW: f32 = 640.0;

/// Whole pixels from a length in logical pixels.
pub fn scaled(logical: f32, scale: f32) -> i32 {
    (logical * scale).round() as i32
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width: width.max(0) as u32,
        height: height.max(0) as u32,
    }
}

/// A square of `side` logical pixels around a centre.
fn square(cx: i32, cy: i32, side: f32, scale: f32) -> Rect {
    let side = scaled(side, scale);
    rect(cx - side / 2, cy - side / 2, side, side)
}

/// The pieces of one window.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub window: PixelSize,
    pub scale: f32,
    /// Empty in full screen.
    pub title: Rect,
    /// Everything under the title bar: where the video goes.
    pub video: Rect,
    pub card: Rect,
    /// The track of the progress bar, as drawn.
    pub bar: Rect,
    /// Where a click counts as being on the bar: taller than what is drawn.
    pub bar_reach: Rect,
    pub time: (i32, i32),
    pub play: Rect,
    pub back: Rect,
    pub forward: Rect,
    /// Nothing when the window is narrow.
    pub speed: Option<Rect>,
    pub volume_icon: Rect,
    pub volume_bar: Option<Rect>,
    pub full_screen: Rect,
}

impl Layout {
    pub fn new(window: PixelSize, scale: f32, full_screen: bool) -> Self {
        let (width, height) = (window.width as i32, window.height as i32);
        let title_height = if full_screen {
            0
        } else {
            scaled(TITLE_HEIGHT, scale)
        };
        let card = card_area(window, scale);
        let (bar, bar_reach) = bar_areas(card, scale);
        let row = Row::new(card, width as f32 / scale, scale);
        Self {
            window,
            scale,
            title: rect(0, 0, width, title_height),
            video: rect(0, title_height, width, height - title_height),
            card,
            bar,
            bar_reach,
            time: (card.x + scaled(MARGIN, scale), row.centre),
            play: row.play,
            back: row.back,
            forward: row.forward,
            speed: row.speed,
            volume_icon: row.volume_icon,
            volume_bar: row.volume_bar,
            full_screen: row.full_screen,
        }
    }
}

/// The card, centred above the bottom of the window.
fn card_area(window: PixelSize, scale: f32) -> Rect {
    let logical_width = window.width as f32 / scale;
    let width = CARD_MAX_WIDTH.min((logical_width * 0.8).max(logical_width - 2.0 * MARGIN));
    let (width, height) = (scaled(width, scale), scaled(CARD_HEIGHT, scale));
    rect(
        (window.width as i32 - width) / 2,
        window.height as i32 - scaled(CARD_LIFT, scale) - height,
        width,
        height,
    )
}

/// The progress bar as drawn, and the taller area that answers to a click.
fn bar_areas(card: Rect, scale: f32) -> (Rect, Rect) {
    let inset = scaled(MARGIN, scale);
    let (height, reach) = (scaled(BAR_HEIGHT, scale), scaled(BAR_REACH, scale));
    let centre = card.y + scaled(BAR_CENTRE, scale);
    let width = card.width as i32 - 2 * inset;
    (
        rect(card.x + inset, centre - height / 2, width, height),
        rect(card.x + inset, centre - reach / 2, width, reach),
    )
}

/// The row of buttons.
struct Row {
    centre: i32,
    play: Rect,
    back: Rect,
    forward: Rect,
    speed: Option<Rect>,
    volume_icon: Rect,
    volume_bar: Option<Rect>,
    full_screen: Rect,
}

impl Row {
    fn new(card: Rect, logical_width: f32, scale: f32) -> Self {
        let centre = card.y + scaled(ROW_CENTRE, scale);
        let middle = card.x + card.width as i32 / 2;
        let right = card.x + card.width as i32;
        let skip = scaled(SKIP_DISTANCE, scale);
        let narrow = logical_width < NARROW;

        let side = scaled(ICON_BUTTON, scale);
        let full_screen = rect(
            right - scaled(MARGIN, scale) - side,
            centre - side / 2,
            side,
            side,
        );
        let (bar_width, bar_height) = (scaled(VOLUME_BAR.0, scale), scaled(VOLUME_BAR.1, scale));
        let volume_right = right - scaled(VOLUME_FROM_RIGHT, scale);
        let volume_bar = (!narrow).then(|| {
            rect(
                volume_right - bar_width,
                centre - bar_height / 2,
                bar_width,
                bar_height,
            )
        });
        let icon_right = volume_bar.map_or(volume_right, |b| b.x - scaled(VOLUME_GAP, scale));
        let forward = square(middle + skip, centre, SKIP, scale);
        let speed = (!narrow).then(|| {
            let (w, h) = (scaled(SPEED_WIDTH, scale), scaled(SPEED_HEIGHT, scale));
            let at = forward_centre(&forward) + scaled(SPEED_DISTANCE, scale);
            rect(at - w / 2, centre - h / 2, w, h)
        });
        Self {
            centre,
            play: square(middle, centre, PLAY, scale),
            back: square(middle - skip, centre, SKIP, scale),
            forward,
            speed,
            volume_icon: rect(icon_right - side, centre - side / 2, side, side),
            volume_bar,
            full_screen,
        }
    }
}

fn forward_centre(forward: &Rect) -> i32 {
    forward.x + forward.width as i32 / 2
}

/// Whether a point is inside a rectangle.
pub fn contains(area: Rect, point: (i32, i32)) -> bool {
    point.0 >= area.x
        && point.0 < area.x + area.width as i32
        && point.1 >= area.y
        && point.1 < area.y + area.height as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(width: u32, scale: f32) -> Layout {
        Layout::new(
            PixelSize {
                width,
                height: 1024,
            },
            scale,
            false,
        )
    }

    #[test]
    fn the_card_follows_the_design_at_1280() {
        let layout = at(1280, 1.0);
        assert_eq!(layout.card, rect(128, 898, 1024, 102));
        assert_eq!(layout.bar.height, 8);
        assert_eq!(layout.bar.x, 144);
        assert_eq!(layout.bar.width, 992);
        assert_eq!(layout.play.width, 44);
        assert_eq!(layout.play.x + 22, 640);
    }

    #[test]
    fn the_card_is_as_wide_as_the_window_allows_at_other_sizes() {
        assert_eq!(at(800, 1.0).card.width, 768);
        assert_eq!(at(640, 1.0).card.width, 608);
        assert_eq!(at(480, 1.0).card.width, 448);
        assert_eq!(at(3840, 1.0).card.width, 1024);
    }

    #[test]
    fn a_larger_scale_makes_everything_larger_and_keeps_the_proportions() {
        let one = at(1280, 1.0);
        let more = Layout::new(
            PixelSize {
                width: 1920,
                height: 1536,
            },
            1.5,
            false,
        );
        assert_eq!(more.title.height, 84);
        assert_eq!(more.card.height, 153);
        assert_eq!(more.card.width, 1536);
        assert_eq!(more.bar.height, 12);
        assert_eq!(more.card.x, (1920 - 1536) / 2);
        assert_eq!(one.card.height * 3, more.card.height * 2);
    }

    #[test]
    fn a_narrow_window_loses_the_speed_and_the_volume_bar() {
        let wide = at(800, 1.0);
        assert!(wide.speed.is_some() && wide.volume_bar.is_some());
        let narrow = at(639, 1.0);
        assert!(narrow.speed.is_none() && narrow.volume_bar.is_none());
        let narrow = at(480, 1.0);
        assert!(narrow.card.x >= 0);
        assert!(contains(
            narrow.card,
            (narrow.full_screen.x, narrow.full_screen.y)
        ));
    }

    #[test]
    fn the_controls_do_not_overlap_in_the_narrowest_window() {
        let layout = at(480, 1.0);
        let left = layout.time.0 + 100;
        assert!(layout.back.x > left, "{:?} {left}", layout.back);
        assert!(layout.forward.x + 32 < layout.volume_icon.x);
        assert!(layout.volume_icon.x + 32 <= layout.full_screen.x);
    }

    #[test]
    fn full_screen_takes_the_title_bar_away_and_gives_its_room_to_the_video() {
        let layout = Layout::new(
            PixelSize {
                width: 1280,
                height: 1024,
            },
            1.0,
            true,
        );
        assert_eq!(layout.title.height, 0);
        assert_eq!(layout.video, rect(0, 0, 1280, 1024));
    }

    #[test]
    fn the_video_goes_under_the_title_bar() {
        assert_eq!(at(1280, 1.0).video, rect(0, 56, 1280, 968));
    }
}
