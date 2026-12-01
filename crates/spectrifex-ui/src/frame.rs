//! The whole window as a list of things to draw: the title bar, what fills
//! the window when there is no picture, and the card.

use spectrifex_domain::draw::{Align, Draw, DrawList, Font, Rgba};
use spectrifex_domain::layout::Rect;
use spectrifex_domain::model::{Model, View};
use spectrifex_domain::texts;

use crate::icons;
use crate::input::card_shown;
use crate::layout::{scaled, Layout};
use crate::pointer::Pointer;
use crate::titlebar::{button_area, hit, Button, Hit};
use crate::{card, theme};

const NAME: &str = "SPECTRIFEX";

/// Everything to paint over the video (or over nothing), back to front.
pub fn draw(model: &Model, layout: &Layout, pointer: &Pointer, maximized: bool) -> DrawList {
    let mut out = DrawList::new();
    match &model.view {
        View::Empty => empty(layout, pointer, &mut out),
        View::Error { title, reason } => error(layout, title, reason, &mut out),
        View::Video => {}
    }
    if card_shown(model) {
        card::draw(model, layout, pointer, &mut out);
    }
    if layout.title.height > 0 {
        title_bar(layout, pointer, maximized, model.full_screen, &mut out);
    }
    out
}

/// A line of text centred in `area`.
fn line(area: Rect, text: &str, font: Font, size: f32, color: Rgba) -> Draw {
    Draw::Text {
        area,
        align: Align::Centre,
        text: text.to_string(),
        font,
        size,
        color,
    }
}

fn band(area: Rect, offset: i32, height: i32) -> Rect {
    Rect {
        y: area.y + area.height as i32 / 2 + offset,
        height: height.max(0) as u32,
        ..area
    }
}

fn empty(layout: &Layout, pointer: &Pointer, out: &mut DrawList) {
    drop_frame(layout, pointer, out);
    let scale = layout.scale;
    let height = scaled(24.0, scale);
    out.push(line(
        band(layout.video, -height / 2, height),
        texts::DROP_HINT,
        Font::Ui,
        15.0 * scale,
        theme::TEXT_DIM,
    ));
}

/// The frame of the accent colour while a file is dragged over the window.
fn drop_frame(layout: &Layout, pointer: &Pointer, out: &mut DrawList) {
    if !pointer.file_over {
        return;
    }
    let scale = layout.scale;
    let (gap, line) = (scaled(24.0, scale), scaled(2.0, scale));
    let shrink = |area: Rect, by: i32| Rect {
        x: area.x + by,
        y: area.y + by,
        width: area.width.saturating_sub(2 * by as u32),
        height: area.height.saturating_sub(2 * by as u32),
    };
    let outer = shrink(layout.video, gap);
    out.push(Draw::RoundedRect {
        area: outer,
        radius: 14.0 * scale,
        color: theme::ACCENT,
    });
    out.push(Draw::RoundedRect {
        area: shrink(outer, line),
        radius: 14.0 * scale - line as f32,
        color: theme::VIDEO_BG,
    });
}

fn error(layout: &Layout, title: &str, reason: &str, out: &mut DrawList) {
    let scale = layout.scale;
    let height = scaled(26.0, scale);
    out.push(line(
        band(layout.video, -height, height),
        title,
        Font::UiBold,
        15.0 * scale,
        theme::TITLE_TEXT,
    ));
    out.push(line(
        band(layout.video, scaled(2.0, scale), height),
        reason,
        Font::Ui,
        13.0 * scale,
        theme::TEXT_DIM,
    ));
}

fn title_bar(
    layout: &Layout,
    pointer: &Pointer,
    maximized: bool,
    full_screen: bool,
    out: &mut DrawList,
) {
    let scale = layout.scale;
    out.push(Draw::RoundedRect {
        area: layout.title,
        radius: 0.0,
        color: theme::TITLE_BG,
    });
    let inset = scaled(16.0, scale);
    out.push(Draw::Text {
        area: Rect {
            x: inset,
            width: layout.title.width / 2,
            ..layout.title
        },
        align: Align::Left,
        text: NAME.to_string(),
        font: Font::UiBold,
        size: 17.0 * scale,
        color: theme::TITLE_TEXT,
    });
    let under = pointer
        .position
        .map(|point| hit(layout, point, maximized, full_screen));
    let restore = if maximized {
        icons::RESTORE
    } else {
        icons::MAXIMIZE
    };
    for (button, glyph) in [
        (Button::Minimize, icons::MINIMIZE),
        (Button::Maximize, restore),
        (Button::Close, icons::CLOSE),
    ] {
        let hovered = under == Some(Hit::Button(button));
        title_button(layout, button, glyph, hovered, out);
    }
}

fn title_button(layout: &Layout, button: Button, glyph: char, hovered: bool, out: &mut DrawList) {
    let area = button_area(layout, button);
    let close = button == Button::Close;
    if hovered {
        let color = if close {
            theme::CLOSE_HOVER
        } else {
            theme::TITLE_HOVER
        };
        out.push(Draw::RoundedRect {
            area,
            radius: 0.0,
            color,
        });
    }
    out.push(Draw::Icon {
        area,
        glyph,
        size: 16.0 * layout.scale,
        color: if hovered && close {
            theme::THUMB
        } else {
            theme::TITLE_TEXT
        },
    });
}
