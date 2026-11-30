//! The player as a whole, through its public surface and what the fakes saw.

use spectrifex_domain::events::AppEvent;
use spectrifex_domain::keys::{Key, Mods};
use spectrifex_domain::model::View;
use spectrifex_domain::ports::SessionEvent;

use super::*;
use crate::rig::{secs, Rig};
use crate::testing::{HostCall, Order};

#[test]
fn it_starts_empty_with_the_controls_in_view_and_nothing_to_wake_for() {
    let mut rig = Rig::new();
    assert_eq!(rig.tick(), None);
    let model = rig.core.model();
    assert_eq!(model.view, View::Empty);
    assert!(model.controls_visible);
}

#[test]
fn an_opened_file_plays_and_shows_its_name_and_times() {
    let rig = Rig::playing();
    let model = rig.core.model();
    assert_eq!(model.title, "movie.mkv");
    assert_eq!(model.view, View::Video);
    assert!(model.playing);
    assert_eq!(
        (model.position.as_str(), model.duration.as_str()),
        ("00:00:00", "00:01:40")
    );
}

#[test]
fn the_card_and_the_cursor_hide_two_seconds_after_the_last_movement() {
    let mut rig = Rig::playing();
    rig.core.apply(Action::PointerMoved);
    rig.advance(MediaTime::from_micros(1_999_000));
    assert!(rig.core.model().controls_visible);
    rig.advance(MediaTime::from_micros(1_000));
    assert!(!rig.core.model().controls_visible);
    assert_eq!(
        rig.host.calls.borrow().last(),
        Some(&HostCall::Cursor(false))
    );
    rig.core.apply(Action::PointerMoved);
    assert!(rig.core.model().controls_visible);
    assert_eq!(
        rig.host.calls.borrow().last(),
        Some(&HostCall::Cursor(true))
    );
}

#[test]
fn while_paused_the_card_does_not_hide() {
    let mut rig = Rig::playing();
    rig.core.on_key(Key::Space, Mods::default());
    rig.advance(secs(60));
    assert!(rig.core.model().controls_visible);
}

#[test]
fn the_revision_stays_when_nothing_changes() {
    let mut rig = Rig::playing();
    rig.tick();
    let before = rig.core.model().revision;
    rig.tick();
    rig.tick();
    assert_eq!(rig.core.model().revision, before);
}

#[test]
fn a_playing_video_changes_the_card_once_a_second() {
    let mut rig = Rig::playing();
    rig.core.apply(Action::PointerMoved);
    let before = rig.core.model().revision;
    for _ in 0..10 {
        rig.advance(MediaTime::from_micros(100_000));
    }
    assert_eq!(rig.core.model().revision, before + 1);
    assert_eq!(rig.core.model().position, "00:00:01");
}

#[test]
fn paused_with_nothing_waiting_there_is_nothing_to_wake_for() {
    let mut rig = Rig::playing();
    rig.core.apply(Action::TogglePlay);
    assert_eq!(rig.tick(), None);
}

#[test]
fn with_the_card_hidden_a_playing_video_does_not_wake_the_window() {
    let mut rig = Rig::playing();
    rig.advance(secs(3));
    assert!(!rig.core.model().controls_visible);
    assert_eq!(rig.tick(), None);
}

#[test]
fn a_playing_video_wakes_for_the_next_second_or_to_hide_the_card() {
    let mut rig = Rig::playing();
    rig.core.apply(Action::PointerMoved);
    let now = rig.now();
    let wake = rig.tick().unwrap();
    assert!(wake > now && wake <= now + secs(1), "{wake:?}");
}

#[test]
fn a_volume_change_wakes_once_to_be_saved() {
    let mut rig = Rig::playing();
    rig.core.apply(Action::TogglePlay);
    rig.core.apply(Action::VolumeDelta(-5));
    let wake = rig.tick().unwrap();
    rig.advance(wake - rig.now());
    assert_eq!(rig.settings.saves.borrow().len(), 1);
    assert_eq!(rig.tick(), None);
}

#[test]
fn full_screen_is_asked_of_the_window_only_when_it_changes() {
    let mut rig = Rig::new();
    rig.core.apply(Action::ExitFullScreen);
    rig.core.apply(Action::ToggleFullScreen);
    assert!(rig.core.model().full_screen);
    rig.core.apply(Action::ExitFullScreen);
    assert_eq!(
        *rig.host.calls.borrow(),
        [HostCall::FullScreen(true), HostCall::FullScreen(false)]
    );
}

#[test]
fn picking_a_file_opens_the_one_chosen_and_cancelling_opens_nothing() {
    let mut rig = Rig::new();
    rig.core.apply(Action::PickFile);
    assert!(rig.opener.orders.borrow().is_empty());
    *rig.host.choice.borrow_mut() = Some("a.mp4".into());
    rig.core.apply(Action::PickFile);
    assert_eq!(rig.opener.orders.borrow()[0], Order::Open("a.mp4".into()));
}

#[test]
fn a_broken_file_is_shown_and_told() {
    let mut rig = Rig::new();
    *rig.opener.failure.borrow_mut() = Some("El archivo está dañado".into());
    rig.core.apply(Action::Open("bad.mp4".into()));
    assert_eq!(
        rig.core.model().view,
        View::Error {
            title: "No se puede abrir bad.mp4".into(),
            reason: "El archivo está dañado".into(),
        }
    );
    let events = rig.core.take_events();
    assert!(matches!(events[..], [AppEvent::OpenFailed { .. }]));
    assert!(rig.core.take_events().is_empty());
}

#[test]
fn the_end_of_the_file_shows_the_card_again() {
    let mut rig = Rig::playing();
    rig.advance(secs(3));
    rig.news(SessionEvent::Ended);
    assert!(rig.core.model().controls_visible);
    assert!(!rig.core.model().playing);
}
