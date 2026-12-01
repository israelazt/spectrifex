//! What a click on the card means. The title bar is the window's, so the
//! program answers for it (`titlebar::hit`).

use spectrifex_domain::action::{Action, SeekTarget};
use spectrifex_domain::model::{Model, View};

use crate::card::fraction_at;
use crate::layout::{contains, Layout};

/// How far each of the seek buttons goes, in milliseconds.
pub const SKIP_MS: i64 = 5_000;
/// How much one notch of the wheel changes the volume.
pub const WHEEL_STEP: i32 = 5;

/// Whether the card is there to be clicked.
pub fn card_shown(model: &Model) -> bool {
    model.view == View::Video && model.controls_visible
}

/// What pressing the left button at `point` asks for.
pub fn press(model: &Model, layout: &Layout, point: (i32, i32)) -> Option<Action> {
    if !card_shown(model) || !contains(layout.card, point) {
        return None;
    }
    if let Some(action) = drag(model, layout, point) {
        return Some(action);
    }
    let at = |area| contains(area, point);
    if at(layout.play) {
        Some(Action::TogglePlay)
    } else if at(layout.back) {
        Some(Action::SeekRelative(-SKIP_MS))
    } else if at(layout.forward) {
        Some(Action::SeekRelative(SKIP_MS))
    } else if layout.speed.is_some_and(at) {
        Some(Action::SpeedStep(1))
    } else if at(layout.volume_icon) {
        Some(Action::ToggleMute)
    } else if at(layout.full_screen) {
        Some(Action::ToggleFullScreen)
    } else {
        None
    }
}

/// What holding the button down and moving to `point` asks for: only the two
/// bars follow the pointer.
pub fn drag(model: &Model, layout: &Layout, point: (i32, i32)) -> Option<Action> {
    if !card_shown(model) {
        return None;
    }
    if contains(layout.bar_reach, point) {
        return Some(Action::Seek(SeekTarget::Fraction(fraction_at(
            layout, point.0,
        ))));
    }
    let bar = layout.volume_bar?;
    let reach = spectrifex_domain::layout::Rect {
        x: bar.x - bar.height as i32,
        y: bar.y - bar.height as i32 * 2,
        width: bar.width + 2 * bar.height,
        height: bar.height * 5,
    };
    contains(reach, point).then(|| {
        let level = (f64::from(point.0 - bar.x) / f64::from(bar.width) * 100.0).round() as i32;
        Action::VolumeDelta(level.clamp(0, 100) - model.volume)
    })
}

/// One notch of the wheel: up is louder.
pub fn wheel(notches: i32) -> Action {
    Action::VolumeDelta(notches.signum() * WHEEL_STEP)
}
