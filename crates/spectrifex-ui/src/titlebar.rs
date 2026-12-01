//! What each point of the window means for the title bar of our own: the
//! bar moves the window, three buttons act on it and the edges resize it.

use spectrifex_domain::layout::Rect;

use crate::layout::{contains, scaled, Layout, EDGE, TITLE_BUTTON};

/// A side or a corner of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

/// The three buttons, from the right: close, maximize, minimize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// What is under a point of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The bar: drag to move, double click to maximize.
    Caption,
    Button(Button),
    Edge(Edge),
    /// Anything else: the player's own.
    Client,
}

/// Where a button is, as drawn and as hit.
pub fn button_area(layout: &Layout, button: Button) -> Rect {
    let width = scaled(TITLE_BUTTON, layout.scale);
    let place = match button {
        Button::Close => 1,
        Button::Maximize => 2,
        Button::Minimize => 3,
    };
    Rect {
        x: layout.window.width as i32 - width * place,
        y: layout.title.y,
        width: width as u32,
        height: layout.title.height,
    }
}

const BUTTONS: [Button; 3] = [Button::Close, Button::Maximize, Button::Minimize];

/// What is at `point` (physical pixels). A maximized or full screen window has
/// no edges to resize from, and full screen has no bar.
pub fn hit(layout: &Layout, point: (i32, i32), maximized: bool, full_screen: bool) -> Hit {
    if !maximized && !full_screen {
        if let Some(edge) = edge_at(layout, point) {
            return Hit::Edge(edge);
        }
    }
    if !contains(layout.title, point) {
        return Hit::Client;
    }
    BUTTONS
        .into_iter()
        .find(|&button| contains(button_area(layout, button), point))
        .map_or(Hit::Caption, Hit::Button)
}

fn edge_at(layout: &Layout, point: (i32, i32)) -> Option<Edge> {
    let reach = scaled(EDGE, layout.scale);
    let (width, height) = (layout.window.width as i32, layout.window.height as i32);
    let (left, right) = (point.0 < reach, point.0 >= width - reach);
    let (top, bottom) = (point.1 < reach, point.1 >= height - reach);
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(Edge::NorthWest),
        (_, true, true, _) => Some(Edge::NorthEast),
        (true, _, _, true) => Some(Edge::SouthWest),
        (_, true, _, true) => Some(Edge::SouthEast),
        (true, ..) => Some(Edge::West),
        (_, true, ..) => Some(Edge::East),
        (_, _, true, _) => Some(Edge::North),
        (_, _, _, true) => Some(Edge::South),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use spectrifex_domain::layout::PixelSize;

    use super::*;

    fn layout() -> Layout {
        Layout::new(
            PixelSize {
                width: 1280,
                height: 1024,
            },
            1.0,
            false,
        )
    }

    fn at(point: (i32, i32)) -> Hit {
        hit(&layout(), point, false, false)
    }

    #[test]
    fn the_bar_moves_the_window() {
        assert_eq!(at((300, 28)), Hit::Caption);
        assert_eq!(at((20, 20)), Hit::Caption);
    }

    #[test]
    fn the_buttons_sit_at_the_right_end_of_the_bar() {
        assert_eq!(at((1270, 28)), Hit::Button(Button::Close));
        assert_eq!(at((1280 - 46 - 1, 28)), Hit::Button(Button::Maximize));
        assert_eq!(at((1280 - 92 - 1, 28)), Hit::Button(Button::Minimize));
        assert_eq!(at((1280 - 138 - 1, 28)), Hit::Caption);
    }

    #[test]
    fn the_edges_and_corners_resize() {
        assert_eq!(at((0, 500)), Hit::Edge(Edge::West));
        assert_eq!(at((1279, 500)), Hit::Edge(Edge::East));
        assert_eq!(at((600, 1023)), Hit::Edge(Edge::South));
        assert_eq!(at((600, 0)), Hit::Edge(Edge::North));
        assert_eq!(at((0, 0)), Hit::Edge(Edge::NorthWest));
        assert_eq!(at((1279, 0)), Hit::Edge(Edge::NorthEast));
        assert_eq!(at((0, 1023)), Hit::Edge(Edge::SouthWest));
        assert_eq!(at((1279, 1023)), Hit::Edge(Edge::SouthEast));
    }

    #[test]
    fn the_edge_is_eight_logical_pixels_wide() {
        assert_eq!(at((7, 500)), Hit::Edge(Edge::West));
        assert_eq!(at((8, 500)), Hit::Client);
        let scaled = Layout::new(
            PixelSize {
                width: 1920,
                height: 1536,
            },
            1.5,
            false,
        );
        assert_eq!(hit(&scaled, (11, 800), false, false), Hit::Edge(Edge::West));
        assert_eq!(hit(&scaled, (12, 800), false, false), Hit::Client);
    }

    #[test]
    fn the_top_edge_wins_over_the_bar_but_the_buttons_keep_their_corner_below_it() {
        assert_eq!(at((1275, 3)), Hit::Edge(Edge::NorthEast));
        assert_eq!(at((1275, 20)), Hit::Edge(Edge::East));
        assert_eq!(at((1200, 20)), Hit::Button(Button::Maximize));
    }

    #[test]
    fn under_the_bar_is_the_player() {
        assert_eq!(at((640, 500)), Hit::Client);
    }

    #[test]
    fn a_maximized_window_has_no_edges_to_resize() {
        assert_eq!(hit(&layout(), (0, 500), true, false), Hit::Client);
        assert_eq!(hit(&layout(), (300, 3), true, false), Hit::Caption);
    }

    #[test]
    fn full_screen_has_no_bar_and_no_edges() {
        let full = Layout::new(
            PixelSize {
                width: 1280,
                height: 1024,
            },
            1.0,
            true,
        );
        assert_eq!(hit(&full, (300, 20), false, true), Hit::Client);
        assert_eq!(hit(&full, (0, 0), false, true), Hit::Client);
    }
}
