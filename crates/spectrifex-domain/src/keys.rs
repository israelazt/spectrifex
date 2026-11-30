//! The keyboard shortcuts, in one table. The program translates the keys of
//! the window to [`Key`].

use crate::action::Action;
use crate::speed::Speed;

/// The keys the player listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Space,
    K,
    M,
    F,
    O,
    Left,
    Right,
    Up,
    Down,
    Escape,
    Comma,
    Period,
    BracketLeft,
    BracketRight,
    Backspace,
}

/// The modifier keys held down. A shortcut needs exactly these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

const NONE: Mods = Mods {
    ctrl: false,
    shift: false,
    alt: false,
};

const CTRL: Mods = Mods {
    ctrl: true,
    shift: false,
    alt: false,
};

const SHORT_JUMP_MS: i64 = 5_000;
const LONG_JUMP_MS: i64 = 60_000;
const VOLUME_STEP: i32 = 5;

/// Every shortcut: the key, its modifiers and what it asks for.
pub const KEYS: &[(Key, Mods, Action)] = &[
    (Key::Space, NONE, Action::TogglePlay),
    (Key::K, NONE, Action::TogglePlay),
    (Key::Left, NONE, Action::SeekRelative(-SHORT_JUMP_MS)),
    (Key::Right, NONE, Action::SeekRelative(SHORT_JUMP_MS)),
    (Key::Left, CTRL, Action::SeekRelative(-LONG_JUMP_MS)),
    (Key::Right, CTRL, Action::SeekRelative(LONG_JUMP_MS)),
    (Key::Up, NONE, Action::VolumeDelta(VOLUME_STEP)),
    (Key::Down, NONE, Action::VolumeDelta(-VOLUME_STEP)),
    (Key::M, NONE, Action::ToggleMute),
    (Key::F, NONE, Action::ToggleFullScreen),
    (Key::Escape, NONE, Action::ExitFullScreen),
    // Frame by frame works only while paused: the player decides that.
    (Key::Comma, NONE, Action::StepFrame(false)),
    (Key::Period, NONE, Action::StepFrame(true)),
    (Key::BracketLeft, NONE, Action::SpeedStep(-1)),
    (Key::BracketRight, NONE, Action::SpeedStep(1)),
    (Key::Backspace, NONE, Action::SetSpeed(Speed::NORMAL)),
    (Key::O, CTRL, Action::PickFile),
];

/// What a key press asks for, if anything.
pub fn action_for(key: Key, mods: Mods) -> Option<Action> {
    KEYS.iter()
        .find(|(k, m, _)| *k == key && *m == mods)
        .map(|(_, _, action)| action.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_shortcut_is_in_the_table_twice() {
        for (i, (key, mods, _)) in KEYS.iter().enumerate() {
            let again = KEYS[i + 1..].iter().any(|(k, m, _)| k == key && m == mods);
            assert!(!again, "{key:?} with {mods:?} is twice in the table");
        }
    }

    #[test]
    fn space_and_k_play_and_pause() {
        for key in [Key::Space, Key::K] {
            assert_eq!(action_for(key, NONE), Some(Action::TogglePlay));
        }
    }

    #[test]
    fn control_makes_the_arrows_jump_a_minute() {
        let right = |mods| action_for(Key::Right, mods);
        assert_eq!(right(NONE), Some(Action::SeekRelative(5_000)));
        assert_eq!(right(CTRL), Some(Action::SeekRelative(60_000)));
    }

    #[test]
    fn a_shortcut_needs_exactly_its_modifiers() {
        assert_eq!(action_for(Key::O, NONE), None);
        assert_eq!(action_for(Key::O, CTRL), Some(Action::PickFile));
        assert_eq!(action_for(Key::Space, CTRL), None);
    }

    #[test]
    fn backspace_goes_back_to_normal_speed() {
        assert_eq!(
            action_for(Key::Backspace, NONE),
            Some(Action::SetSpeed(Speed::NORMAL))
        );
    }
}
