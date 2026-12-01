//! The card of controls (F7): the bar, the times, the buttons and the volume.

use spectrifex_domain::draw::{Align, Draw, DrawList, Font, Rgba};
use spectrifex_domain::layout::Rect;
use spectrifex_domain::model::Model;

use crate::icons;
use crate::layout::{contains, scaled, Layout};
use crate::pointer::Pointer;
use crate::theme;

const CARD_RADIUS: f32 = 14.0;
const THUMB: f32 = 14.0;
const THUMB_CENTRE: f32 = 6.0;
const FILL_GLOW: f32 = 6.0;
const PLAY_HALO: f32 = 26.0;
/// How wide a letter of the monospaced font is, in em.
const MONO_ADVANCE: f32 = 0.6;
const POSITION_SIZE: f32 = 15.0;
const DURATION_SIZE: f32 = 12.0;

/// Adds everything the card shows.
pub fn draw(model: &Model, layout: &Layout, pointer: &Pointer, out: &mut DrawList) {
    let scale = layout.scale;
    out.push(Draw::RoundedRect {
        area: layout.card,
        radius: CARD_RADIUS * scale,
        color: theme::CARD_BG,
    });
    progress(model, layout, out);
    times(model, layout, out);
    buttons(model, layout, pointer, out);
    volume(model, layout, pointer, out);
    hover_label(model, layout, pointer, out);
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width: width.max(0) as u32,
        height: height.max(0) as u32,
    }
}

fn centre(area: Rect) -> (i32, i32) {
    (
        area.x + area.width as i32 / 2,
        area.y + area.height as i32 / 2,
    )
}

fn progress(model: &Model, layout: &Layout, out: &mut DrawList) {
    let (bar, scale) = (layout.bar, layout.scale);
    let radius = bar.height as f32 / 2.0;
    out.push(Draw::RoundedRect {
        area: bar,
        radius,
        color: theme::TRACK,
    });
    let reached = (f64::from(bar.width) * model.progress.clamp(0.0, 1.0)).round() as i32;
    let filled = Rect {
        width: reached as u32,
        ..bar
    };
    if reached > 0 {
        out.push(Draw::Glow {
            area: filled,
            radius,
            spread: FILL_GLOW * scale,
            color: theme::GLOW,
        });
        out.push(Draw::Gradient {
            area: filled,
            radius,
            stops: theme::fill_stops(),
        });
    }
    let thumb = scaled(THUMB, scale);
    let inner = scaled(THUMB_CENTRE, scale);
    let (x, y) = (bar.x + reached, bar.y + bar.height as i32 / 2);
    out.push(Draw::Circle {
        area: rect(x - thumb / 2, y - thumb / 2, thumb, thumb),
        color: theme::THUMB,
    });
    out.push(Draw::Circle {
        area: rect(x - inner / 2, y - inner / 2, inner, inner),
        color: theme::ACCENT,
    });
}

/// A line of text that starts at `x`, with its vertical middle at `middle`.
fn text(x: i32, middle: i32, text: String, font: Font, size: f32, color: Rgba) -> Draw {
    let width = (text.chars().count() as f32 * size).ceil() as i32;
    let height = (size * 1.6).ceil() as i32;
    Draw::Text {
        area: rect(x, middle - height / 2, width, height),
        align: Align::Left,
        text,
        font,
        size,
        color,
    }
}

fn times(model: &Model, layout: &Layout, out: &mut DrawList) {
    let scale = layout.scale;
    let (x, middle) = layout.time;
    out.push(text(
        x,
        middle,
        model.position.clone(),
        Font::MonoBold,
        POSITION_SIZE * scale,
        theme::ACCENT,
    ));
    let advance = model.position.chars().count() as f32 * POSITION_SIZE * MONO_ADVANCE * scale;
    out.push(text(
        x + advance.round() as i32 + scaled(6.0, scale),
        middle,
        format!("/ {}", model.duration),
        Font::Mono,
        DURATION_SIZE * scale,
        theme::TEXT_DIM,
    ));
}

fn icon(area: Rect, glyph: char, size: f32, color: Rgba) -> Draw {
    Draw::Icon {
        area,
        glyph,
        size,
        color,
    }
}

fn buttons(model: &Model, layout: &Layout, pointer: &Pointer, out: &mut DrawList) {
    let scale = layout.scale;
    let over = |area: Rect| pointer.position.is_some_and(|p| contains(area, p));
    for (area, glyph) in [(layout.back, icons::BACK), (layout.forward, icons::FORWARD)] {
        let color = if over(area) {
            theme::TITLE_TEXT
        } else {
            theme::TEXT_DIM
        };
        out.push(icon(area, glyph, 20.0 * scale, color));
        let (cx, cy) = centre(area);
        out.push(text(
            cx - scaled(3.0, scale),
            cy,
            "5".into(),
            Font::MonoBold,
            9.0 * scale,
            color,
        ));
    }
    out.push(Draw::Glow {
        area: layout.play,
        radius: layout.play.width as f32 / 2.0,
        spread: PLAY_HALO * scale,
        color: theme::GLOW,
    });
    out.push(Draw::Circle {
        area: layout.play,
        color: theme::ACCENT,
    });
    let glyph = if model.playing {
        icons::PAUSE
    } else {
        icons::PLAY
    };
    out.push(icon(layout.play, glyph, 24.0 * scale, theme::VIDEO_BG));
    if let Some(area) = layout.speed {
        speed(model, area, over(area), scale, out);
    }
    let glyph = if model.full_screen {
        icons::EXIT_FULL_SCREEN
    } else {
        icons::FULL_SCREEN
    };
    control(
        layout.full_screen,
        glyph,
        over(layout.full_screen),
        scale,
        out,
    );
}

/// A small button: its background shows only under the pointer.
fn control(area: Rect, glyph: char, hovered: bool, scale: f32, out: &mut DrawList) {
    if hovered {
        out.push(Draw::RoundedRect {
            area,
            radius: 8.0 * scale,
            color: theme::CONTROL_BG,
        });
    }
    let color = if hovered {
        theme::TITLE_TEXT
    } else {
        theme::TEXT_DIM
    };
    out.push(icon(area, glyph, 20.0 * scale, color));
}

fn speed(model: &Model, area: Rect, hovered: bool, scale: f32, out: &mut DrawList) {
    if hovered {
        out.push(Draw::RoundedRect {
            area,
            radius: 8.0 * scale,
            color: theme::CONTROL_BG,
        });
    }
    let size = 12.0 * scale;
    let label = model.speed.label();
    let width = label.chars().count() as f32 * size * MONO_ADVANCE;
    let (cx, cy) = centre(area);
    let arrow = scaled(14.0, scale);
    let start = cx - ((width + arrow as f32) / 2.0).round() as i32;
    out.push(text(start, cy, label, Font::Mono, size, theme::TITLE_TEXT));
    let at = rect(start + width.round() as i32, cy - arrow / 2, arrow, arrow);
    out.push(icon(at, icons::MENU, 14.0 * scale, theme::TEXT_DIM));
}

/// The icon that shows how loud it is.
pub fn volume_icon(model: &Model) -> char {
    match (model.muted, model.volume) {
        (true, _) | (_, 0) => icons::VOLUME_MUTED,
        (false, v) if v > 50 => icons::VOLUME_HIGH,
        _ => icons::VOLUME_LOW,
    }
}

fn volume(model: &Model, layout: &Layout, pointer: &Pointer, out: &mut DrawList) {
    let scale = layout.scale;
    let hovered = pointer
        .position
        .is_some_and(|p| contains(layout.volume_icon, p));
    control(layout.volume_icon, volume_icon(model), hovered, scale, out);
    let Some(bar) = layout.volume_bar else { return };
    let radius = bar.height as f32 / 2.0;
    out.push(Draw::RoundedRect {
        area: bar,
        radius,
        color: theme::TRACK,
    });
    let level = if model.muted {
        0
    } else {
        model.volume.clamp(0, 100)
    };
    let width = bar.width as i32 * level / 100;
    if width > 0 {
        out.push(Draw::RoundedRect {
            area: Rect {
                width: width as u32,
                ..bar
            },
            radius,
            color: theme::VOLUME,
        });
    }
}

/// The time of the point of the bar under the pointer.
fn hover_label(model: &Model, layout: &Layout, pointer: &Pointer, out: &mut DrawList) {
    let Some(point) = pointer.position.filter(|&p| contains(layout.bar_reach, p)) else {
        return;
    };
    if model.duration_secs <= 0.0 {
        return;
    }
    let fraction = fraction_at(layout, point.0);
    let label = spectrifex_domain::timecode::format_position(
        spectrifex_domain::media::MediaTime::from_secs_f64(fraction * model.duration_secs),
        None,
        false,
    );
    let scale = layout.scale;
    let size = 12.0 * scale;
    let width = (label.chars().count() as f32 * size * MONO_ADVANCE).round() as i32;
    let pad = scaled(8.0, scale);
    let height = scaled(22.0, scale);
    let area = rect(
        point.0 - width / 2 - pad,
        layout.bar.y - height - scaled(10.0, scale),
        width + 2 * pad,
        height,
    );
    out.push(Draw::RoundedRect {
        area,
        radius: 6.0 * scale,
        color: theme::CARD_BG,
    });
    let (_, middle) = centre(area);
    out.push(text(
        area.x + pad,
        middle,
        label,
        Font::Mono,
        size,
        theme::TITLE_TEXT,
    ));
}

/// How far along the bar a horizontal position is, from 0.0 to 1.0.
pub fn fraction_at(layout: &Layout, x: i32) -> f64 {
    let bar = layout.bar;
    if bar.width == 0 {
        return 0.0;
    }
    (f64::from(x - bar.x) / f64::from(bar.width)).clamp(0.0, 1.0)
}
