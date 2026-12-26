//! The keys that play the games, by the names that MAME gives to keys and to
//! the controls of a cabinet.

use eframe::egui::Key;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const PLAYERS: usize = 4;

/// What each player has: MAME's name for it, and that in the window.
const CONTROLS: [(&str, &str); 14] = [
    ("JOYSTICK_UP", "Up"),
    ("JOYSTICK_DOWN", "Down"),
    ("JOYSTICK_LEFT", "Left"),
    ("JOYSTICK_RIGHT", "Right"),
    ("BUTTON1", "Button 1"),
    ("BUTTON2", "Button 2"),
    ("BUTTON3", "Button 3"),
    ("BUTTON4", "Button 4"),
    ("BUTTON5", "Button 5"),
    ("BUTTON6", "Button 6"),
    ("BUTTON7", "Button 7"),
    ("BUTTON8", "Button 8"),
    ("START", "Start"),
    ("COIN", "Coin"),
];

/// The keys MAME uses by itself, in the order of the controls. `-` is none.
const MAME_KEYS: [&str; PLAYERS] = [
    "UP DOWN LEFT RIGHT LCONTROL LALT SPACE LSHIFT Z X C V 1 5",
    "R F D G A S Q W E T - - 2 6",
    "- - - - - - - - - - - - 3 7",
    "- - - - - - - - - - - - 4 8",
];

/// Keys whose name in MAME is not the one on the key.
const NAMED_KEYS: [(&str, &str, Option<Key>); 16] = [
    ("UP", "Arrow Up", Some(Key::ArrowUp)),
    ("DOWN", "Arrow Down", Some(Key::ArrowDown)),
    ("LEFT", "Arrow Left", Some(Key::ArrowLeft)),
    ("RIGHT", "Arrow Right", Some(Key::ArrowRight)),
    ("LCONTROL", "Left Ctrl", None),
    ("RCONTROL", "Right Ctrl", None),
    ("LALT", "Left Alt", None),
    ("RALT", "Right Alt", None),
    ("LSHIFT", "Left Shift", None),
    ("RSHIFT", "Right Shift", None),
    ("SPACE", "Space", Some(Key::Space)),
    ("ENTER", "Enter", Some(Key::Enter)),
    ("ESC", "Esc", Some(Key::Escape)),
    ("TAB", "Tab", Some(Key::Tab)),
    ("BACKSPACE", "Backspace", Some(Key::Backspace)),
    ("DEL", "Delete", Some(Key::Delete)),
];

const PREFIX: &str = "KEYCODE_";

/// A control of one player.
pub struct Control {
    /// From 1.
    pub player: usize,
    pub port: String,
    pub label: &'static str,
    /// The key MAME uses by itself; empty for none.
    pub key: String,
}

/// The controls of all players, player by player.
pub static ALL_CONTROLS: LazyLock<Vec<Control>> = LazyLock::new(|| {
    let mut all = Vec::with_capacity(PLAYERS * CONTROLS.len());
    for (player, keys) in (1..).zip(MAME_KEYS) {
        for ((name, label), key) in CONTROLS.into_iter().zip(keys.split(' ')) {
            all.push(Control {
                player,
                port: match name {
                    "START" | "COIN" => format!("{name}{player}"),
                    _ => format!("P{player}_{name}"),
                },
                label,
                key: match key {
                    "-" => String::new(),
                    key => format!("{PREFIX}{key}"),
                },
            });
        }
    }
    all
});

/// All keys that can be chosen from a list: MAME's name and that on the key.
pub static ALL_KEYS: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let named = NAMED_KEYS.iter().map(|(name, ..)| (*name).to_owned());
    let letters = ('A'..='Z').chain('0'..='9').map(String::from);
    let pad = (0..=9).map(|digit| format!("{digit}PAD"));
    let function = (1..=12).map(|number| format!("F{number}"));
    named
        .chain(letters)
        .chain(pad)
        .chain(function)
        .map(|name| {
            let key = format!("{PREFIX}{name}");
            let label = key_label(&key);
            (key, label)
        })
        .collect()
});

pub fn default_keyboard_bindings() -> BTreeMap<String, String> {
    ALL_CONTROLS
        .iter()
        .map(|control| (control.port.clone(), control.key.clone()))
        .collect()
}

/// What is printed on a key that MAME calls `key`.
pub fn key_label(key: &str) -> String {
    let name = key.strip_prefix(PREFIX).unwrap_or(key);
    if let Some((_, label, _)) = NAMED_KEYS.iter().find(|(named, ..)| *named == name) {
        return (*label).to_owned();
    }
    match name.strip_suffix("PAD") {
        Some(digit) => format!("Numpad {digit}"),
        None => name.to_owned(),
    }
}

/// MAME's name for a key that was pressed. Not all keys are offered.
pub fn mame_key(pressed: Key) -> Option<String> {
    let named = NAMED_KEYS.iter().find(|(.., key)| *key == Some(pressed));
    let name = match named {
        Some((name, ..)) => name,
        // What egui calls letters, digits and function keys, MAME does too.
        None => pressed.name(),
    };
    let key = format!("{PREFIX}{name}");
    ALL_KEYS
        .iter()
        .any(|(known, _)| *known == key)
        .then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_have_the_names_and_keys_of_mame() {
        let keys = default_keyboard_bindings();
        assert_eq!(keys.len(), 56);
        for (port, key) in [
            ("P1_JOYSTICK_UP", "KEYCODE_UP"),
            ("P1_BUTTON1", "KEYCODE_LCONTROL"),
            ("P1_BUTTON8", "KEYCODE_V"),
            ("P2_BUTTON6", "KEYCODE_T"),
            ("P2_BUTTON7", ""),
            ("P4_JOYSTICK_UP", ""),
            ("START1", "KEYCODE_1"),
            ("COIN1", "KEYCODE_5"),
            ("START3", "KEYCODE_3"),
            ("COIN4", "KEYCODE_8"),
        ] {
            assert_eq!(keys[port], key, "{port}");
        }
    }

    #[test]
    fn pressed_keys_get_the_name_that_mame_knows() {
        for (pressed, key, label) in [
            (Key::A, "KEYCODE_A", "A"),
            (Key::Num5, "KEYCODE_5", "5"),
            (Key::F12, "KEYCODE_F12", "F12"),
            (Key::ArrowUp, "KEYCODE_UP", "Arrow Up"),
            (Key::Delete, "KEYCODE_DEL", "Delete"),
        ] {
            assert_eq!(mame_key(pressed).as_deref(), Some(key));
            assert_eq!(key_label(key), label);
        }
        assert_eq!(mame_key(Key::Comma), None);
        assert_eq!(mame_key(Key::F13), None);
        assert_eq!(key_label("KEYCODE_7PAD"), "Numpad 7");
        assert_eq!(ALL_KEYS.len(), 16 + 36 + 10 + 12);
    }
}
