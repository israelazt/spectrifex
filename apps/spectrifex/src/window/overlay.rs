//! What the interface draws over the video, handed to the screen when it is
//! not what it was.

use spectrifex_domain::draw::DrawList;
use spectrifex_domain::layout::Rect;
use spectrifex_ui::frame;
use spectrifex_ui::layout::Layout;

use super::{pixels, Player};

/// What was last handed to the screen.
#[derive(Default)]
pub struct Shown {
    list: DrawList,
    video: Rect,
    revision: u64,
}

impl Player {
    pub fn layout(&self) -> Layout {
        let size = pixels(self.window.inner_size());
        let scale = self.window.scale_factor() as f32;
        Layout::new(size, scale, self.core.model().full_screen)
    }

    /// Draws the interface for what the model and the mouse are now, and hands
    /// it to the screen if that changed.
    pub fn refresh_overlay(&mut self) {
        let layout = self.layout();
        if layout.video != self.shown.video {
            self.shown.video = layout.video;
            self.core.set_video_area(layout.video);
        }
        let maximized = self.window.is_maximized();
        let list = frame::draw(self.core.model(), &layout, &self.pointer, maximized);
        if list != self.shown.list {
            self.shown.revision += 1;
            self.shown.list.clone_from(&list);
            self.core.set_overlay(list, self.shown.revision);
        }
    }
}
