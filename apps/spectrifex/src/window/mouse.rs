//! The mouse in the window: what winit says goes to the interface, which says
//! what it means (`spectrifex-ui`). The window only carries it out.

use std::time::{Duration, Instant};

use spectrifex_domain::action::Action;
use spectrifex_ui::input;
use spectrifex_ui::titlebar::{hit, Button, Edge, Hit};
use winit::dpi::PhysicalPosition;
use winit::event::{MouseButton, MouseScrollDelta};
use winit::window::{CursorIcon, ResizeDirection};

use super::Player;

/// Two presses on the bar this close make a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
/// How many pixels of a precise wheel are a notch.
const PIXELS_PER_NOTCH: f64 = 40.0;

fn direction(edge: Edge) -> ResizeDirection {
    match edge {
        Edge::North => ResizeDirection::North,
        Edge::South => ResizeDirection::South,
        Edge::East => ResizeDirection::East,
        Edge::West => ResizeDirection::West,
        Edge::NorthEast => ResizeDirection::NorthEast,
        Edge::NorthWest => ResizeDirection::NorthWest,
        Edge::SouthEast => ResizeDirection::SouthEast,
        Edge::SouthWest => ResizeDirection::SouthWest,
    }
}

impl Player {
    fn point(&self) -> Option<(i32, i32)> {
        self.pointer.position
    }

    fn hit(&self, point: (i32, i32)) -> Hit {
        let full_screen = self.core.model().full_screen;
        hit(
            &self.layout(),
            point,
            self.window.is_maximized(),
            full_screen,
        )
    }

    /// Windows also says the mouse moved when it did not.
    pub fn pointer_moved(&mut self, to: PhysicalPosition<f64>) {
        let point = (to.x.round() as i32, to.y.round() as i32);
        if self.pointer.position.replace(point) == Some(point) {
            return;
        }
        self.apply(Action::PointerMoved);
        if self.dragging {
            if let Some(action) = input::drag(self.core.model(), &self.layout(), point) {
                self.apply(action);
            }
            return;
        }
        let icon = match self.hit(point) {
            Hit::Edge(edge) => CursorIcon::from(direction(edge)),
            _ => CursorIcon::Default,
        };
        self.window.set_cursor(icon);
    }

    pub fn pointer_left(&mut self) {
        self.pointer.position = None;
    }

    pub fn file_over(&mut self, over: bool) {
        self.pointer.file_over = over;
    }

    /// Whether the window has to close.
    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool) -> bool {
        let Some(point) = self.point() else {
            return false;
        };
        match (button, pressed) {
            (MouseButton::Left, true) => self.press(point),
            (MouseButton::Left, false) => {
                self.dragging = false;
                false
            }
            (MouseButton::Right, true) => {
                if matches!(self.hit(point), Hit::Caption | Hit::Button(_)) {
                    self.window
                        .show_window_menu(PhysicalPosition::new(point.0, point.1));
                }
                false
            }
            _ => false,
        }
    }

    fn press(&mut self, point: (i32, i32)) -> bool {
        match self.hit(point) {
            Hit::Edge(edge) => {
                // It can only fail when the window is not in a state to resize.
                let _ = self.window.drag_resize_window(direction(edge));
            }
            Hit::Caption => self.press_bar(),
            Hit::Button(Button::Minimize) => self.window.set_minimized(true),
            Hit::Button(Button::Maximize) => self.toggle_maximized(),
            Hit::Button(Button::Close) => {
                self.apply(Action::Close);
                return true;
            }
            Hit::Client => self.press_client(point),
        }
        false
    }

    fn press_client(&mut self, point: (i32, i32)) {
        let Some(action) = input::press(self.core.model(), &self.layout(), point) else {
            return;
        };
        // The two bars follow the pointer while the button is down.
        self.dragging = input::drag(self.core.model(), &self.layout(), point).is_some();
        self.apply(action);
    }

    /// A press on the bar drags the window; two in a row maximize it.
    fn press_bar(&mut self) {
        let now = Instant::now();
        let double = self
            .last_bar_press
            .is_some_and(|before| now - before <= DOUBLE_CLICK);
        self.last_bar_press = (!double).then_some(now);
        if double {
            self.toggle_maximized();
        } else {
            // It can only fail when the window is not in a state to move.
            let _ = self.window.drag_window();
        }
    }

    fn toggle_maximized(&self) {
        self.window.set_maximized(!self.window.is_maximized());
    }

    pub fn wheel(&mut self, delta: MouseScrollDelta) {
        let notches = match delta {
            MouseScrollDelta::LineDelta(_, y) => f64::from(y),
            MouseScrollDelta::PixelDelta(moved) => moved.y / PIXELS_PER_NOTCH,
        };
        let notches = notches.round() as i32;
        if notches != 0 {
            self.apply(input::wheel(notches));
        }
    }
}
