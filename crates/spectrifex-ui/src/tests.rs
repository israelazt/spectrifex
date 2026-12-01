//! The card, the states and the clicks, as the plan asks for them.

use spectrifex_domain::action::{Action, SeekTarget};
use spectrifex_domain::draw::{Draw, DrawList};
use spectrifex_domain::layout::{PixelSize, Rect};
use spectrifex_domain::model::{Model, View};
use spectrifex_domain::speed::Speed;

use crate::frame::draw;
use crate::input::{drag, press, wheel};
use crate::layout::Layout;
use crate::pointer::Pointer;
use crate::{icons, theme};

fn playing() -> Model {
    Model {
        title: "film.mp4".into(),
        position: "00:12:45".into(),
        duration: "00:32:10".into(),
        progress: 0.4,
        duration_secs: 1930.0,
        playing: true,
        volume: 70,
        speed: Speed::NORMAL,
        controls_visible: true,
        view: View::Video,
        revision: 1,
        ..Model::default()
    }
}

fn layout(width: u32) -> Layout {
    Layout::new(
        PixelSize {
            width,
            height: 1024,
        },
        1.0,
        false,
    )
}

fn middle(area: Rect) -> (i32, i32) {
    (
        area.x + area.width as i32 / 2,
        area.y + area.height as i32 / 2,
    )
}

fn nothing() -> Pointer {
    Pointer::default()
}

fn icons_of(list: &DrawList) -> Vec<char> {
    list.iter()
        .filter_map(|d| match d {
            Draw::Icon { glyph, .. } => Some(*glyph),
            _ => None,
        })
        .collect()
}

fn texts_of(list: &DrawList) -> Vec<String> {
    list.iter()
        .filter_map(|d| match d {
            Draw::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_thumb_is_where_the_progress_says() {
    let layout = layout(1280);
    let list = draw(&playing(), &layout, &nothing(), false);
    let expected = layout.bar.x + (f64::from(layout.bar.width) * 0.4).round() as i32;
    let thumb = list
        .iter()
        .find_map(|d| match d {
            Draw::Circle { area, color } if *color == theme::THUMB => Some(*area),
            _ => None,
        })
        .expect("a thumb");
    assert_eq!(thumb.x + thumb.width as i32 / 2, expected);
    assert_eq!(thumb.width, 14);
}

#[test]
fn a_click_on_the_bar_seeks_to_that_fraction() {
    let layout = layout(1280);
    let model = playing();
    let y = layout.bar.y + 4;
    let at = |x| press(&model, &layout, (x, y));
    assert_eq!(
        at(layout.bar.x),
        Some(Action::Seek(SeekTarget::Fraction(0.0)))
    );
    let half = layout.bar.x + layout.bar.width as i32 / 2;
    assert_eq!(at(half), Some(Action::Seek(SeekTarget::Fraction(0.5))));
    assert_eq!(
        drag(&model, &layout, (layout.bar.x + 100000, y)),
        None,
        "off the card is not on the bar"
    );
    let far = layout.bar.x + layout.bar.width as i32 - 1;
    let Some(Action::Seek(SeekTarget::Fraction(f))) = at(far) else {
        panic!("a seek")
    };
    assert!(f > 0.99 && f <= 1.0);
}

#[test]
fn the_bar_answers_a_little_above_and_below_what_is_drawn() {
    let layout = layout(1280);
    let model = playing();
    let x = layout.bar.x + 50;
    assert!(press(&model, &layout, (x, layout.bar.y - 8)).is_some());
    assert!(press(&model, &layout, (x, layout.bar.y + 8 + 8)).is_some());
}

#[test]
fn each_button_asks_for_its_own_action() {
    let layout = layout(1280);
    let model = playing();
    let click = |area| press(&model, &layout, middle(area));
    assert_eq!(click(layout.play), Some(Action::TogglePlay));
    assert_eq!(click(layout.back), Some(Action::SeekRelative(-5000)));
    assert_eq!(click(layout.forward), Some(Action::SeekRelative(5000)));
    assert_eq!(click(layout.volume_icon), Some(Action::ToggleMute));
    assert_eq!(click(layout.full_screen), Some(Action::ToggleFullScreen));
    assert_eq!(
        click(layout.speed.expect("speed")),
        Some(Action::SpeedStep(1))
    );
}

#[test]
fn the_volume_bar_sets_the_volume_by_how_far_the_change_is() {
    let layout = layout(1280);
    let model = playing();
    let bar = layout.volume_bar.expect("volume");
    let y = bar.y + 2;
    let half = press(&model, &layout, (bar.x + bar.width as i32 / 2, y));
    assert_eq!(half, Some(Action::VolumeDelta(50 - 70)));
    assert_eq!(
        press(&model, &layout, (bar.x + bar.width as i32, y)),
        Some(Action::VolumeDelta(100 - 70))
    );
    assert_eq!(
        drag(&model, &layout, (bar.x, y)),
        Some(Action::VolumeDelta(-70))
    );
}

#[test]
fn the_wheel_moves_the_volume_five_points_a_notch() {
    assert_eq!(wheel(1), Action::VolumeDelta(5));
    assert_eq!(wheel(-3), Action::VolumeDelta(-5));
}

#[test]
fn nothing_on_the_card_answers_when_it_is_hidden() {
    let layout = layout(1280);
    let model = Model {
        controls_visible: false,
        ..playing()
    };
    assert_eq!(press(&model, &layout, middle(layout.play)), None);
    assert!(icons_of(&draw(&model, &layout, &nothing(), false)).contains(&icons::CLOSE));
    assert!(!icons_of(&draw(&model, &layout, &nothing(), false)).contains(&icons::PLAY));
}

#[test]
fn the_play_button_shows_pause_while_playing_and_play_when_paused() {
    let layout = layout(1280);
    let shown = |model: &Model| icons_of(&draw(model, &layout, &nothing(), false));
    assert!(shown(&playing()).contains(&icons::PAUSE));
    let paused = Model {
        playing: false,
        ..playing()
    };
    assert!(shown(&paused).contains(&icons::PLAY));
    assert!(!shown(&paused).contains(&icons::PAUSE));
}

#[test]
fn the_volume_icon_follows_how_loud_it_is() {
    let layout = layout(1280);
    let shown = |volume, muted| {
        let model = Model {
            volume,
            muted,
            ..playing()
        };
        icons_of(&draw(&model, &layout, &nothing(), false))
    };
    assert!(shown(80, false).contains(&icons::VOLUME_HIGH));
    assert!(shown(50, false).contains(&icons::VOLUME_LOW));
    assert!(shown(0, false).contains(&icons::VOLUME_MUTED));
    assert!(shown(80, true).contains(&icons::VOLUME_MUTED));
}

#[test]
fn the_card_shows_the_position_the_duration_and_the_speed() {
    let layout = layout(1280);
    let texts = texts_of(&draw(&playing(), &layout, &nothing(), false));
    for wanted in ["00:12:45", "/ 00:32:10", "1.0x", "SPECTRIFEX"] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
    }
}

#[test]
fn a_narrow_window_has_no_speed_to_click_and_no_volume_bar_to_draw() {
    let layout = layout(480);
    let model = playing();
    assert!(!texts_of(&draw(&model, &layout, &nothing(), false)).contains(&"1.0x".to_string()));
    let (x, y) = middle(layout.volume_icon);
    assert_eq!(
        press(&model, &layout, (x + 24, y)),
        None,
        "no volume bar there"
    );
    assert_eq!(
        press(&model, &layout, middle(layout.volume_icon)),
        Some(Action::ToggleMute)
    );
}

#[test]
fn without_a_file_the_window_says_how_to_open_one() {
    let layout = layout(1280);
    let model = Model::default();
    let list = draw(&model, &layout, &nothing(), false);
    assert!(texts_of(&list).contains(&"Arrastra un vídeo aquí o pulsa Ctrl+O".to_string()));
    assert!(!icons_of(&list).contains(&icons::PLAY), "no card");
    assert_eq!(press(&model, &layout, middle(layout.play)), None);
}

#[test]
fn a_file_dragged_over_gets_a_frame_in_the_accent_colour() {
    let layout = layout(1280);
    let model = Model::default();
    let framed = |file_over| {
        let pointer = Pointer {
            file_over,
            ..Pointer::default()
        };
        draw(&model, &layout, &pointer, false)
            .iter()
            .any(|d| matches!(d, Draw::RoundedRect { color, .. } if *color == theme::ACCENT))
    };
    assert!(framed(true));
    assert!(!framed(false));
}

#[test]
fn a_file_that_cannot_be_opened_shows_what_and_why() {
    let layout = layout(1280);
    let model = Model {
        view: View::Error {
            title: "No se puede abrir x.mkv".into(),
            reason: "El archivo está dañado".into(),
        },
        ..Model::default()
    };
    let texts = texts_of(&draw(&model, &layout, &nothing(), false));
    assert!(texts.contains(&"No se puede abrir x.mkv".to_string()));
    assert!(texts.contains(&"El archivo está dañado".to_string()));
}

#[test]
fn over_the_bar_a_label_says_the_time_of_that_point() {
    let layout = layout(1280);
    let half = layout.bar.x + layout.bar.width as i32 / 2;
    let pointer = Pointer::at(half, layout.bar.y + 4);
    let texts = texts_of(&draw(&playing(), &layout, &pointer, false));
    assert!(texts.iter().any(|t| t.starts_with("00:16:05")), "{texts:?}");
    let away = Pointer::at(half, layout.bar.y - 200);
    let texts = texts_of(&draw(&playing(), &layout, &away, false));
    assert!(!texts.iter().any(|t| t.starts_with("00:16")));
}

#[test]
fn the_title_bar_is_not_drawn_in_full_screen() {
    let full = Layout::new(
        PixelSize {
            width: 1280,
            height: 1024,
        },
        1.0,
        true,
    );
    let list = draw(&playing(), &full, &nothing(), false);
    assert!(!texts_of(&list).contains(&"SPECTRIFEX".to_string()));
    assert!(!icons_of(&list).contains(&icons::CLOSE));
}

#[test]
fn the_close_button_turns_red_under_the_pointer_and_a_maximized_window_offers_restore() {
    let layout = layout(1280);
    let pointer = Pointer::at(1270, 20);
    let list = draw(&playing(), &layout, &pointer, true);
    assert!(list
        .iter()
        .any(|d| matches!(d, Draw::RoundedRect { color, .. } if *color == theme::CLOSE_HOVER)));
    assert!(icons_of(&list).contains(&icons::RESTORE));
    assert!(!icons_of(&list).contains(&icons::MAXIMIZE));
}

#[test]
fn the_same_model_and_pointer_give_the_same_list() {
    let layout = layout(1280);
    let a = draw(&playing(), &layout, &Pointer::at(300, 900), false);
    let b = draw(&playing(), &layout, &Pointer::at(300, 900), false);
    assert_eq!(a, b);
}
