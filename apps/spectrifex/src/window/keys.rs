//! From winit's keys to the player's. Letters are the ones the keyboard writes;
//! the rest are taken by their place, so they do not move with the layout.

use spectrifex_domain::keys::{Key, Mods};
use winit::keyboard::{Key as Written, KeyCode, ModifiersState, PhysicalKey};

pub fn key(written: &Written, place: PhysicalKey) -> Option<Key> {
    if let Written::Character(text) = written {
        match text.to_lowercase().as_str() {
            "k" => return Some(Key::K),
            "m" => return Some(Key::M),
            "f" => return Some(Key::F),
            "o" => return Some(Key::O),
            _ => {}
        }
    }
    let PhysicalKey::Code(code) = place else {
        return None;
    };
    Some(match code {
        KeyCode::Space => Key::Space,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::Escape => Key::Escape,
        KeyCode::Comma => Key::Comma,
        KeyCode::Period => Key::Period,
        KeyCode::BracketLeft => Key::BracketLeft,
        KeyCode::BracketRight => Key::BracketRight,
        KeyCode::Backspace => Key::Backspace,
        _ => return None,
    })
}

pub fn mods(state: ModifiersState) -> Mods {
    Mods {
        ctrl: state.control_key(),
        shift: state.shift_key(),
        alt: state.alt_key(),
    }
}

/// Keys that switch something act once however long they are held; jumps,
/// volume and steps go on repeating.
pub fn acts_once(key: Key) -> bool {
    matches!(
        key,
        Key::Space | Key::K | Key::M | Key::F | Key::O | Key::Escape
    )
}
