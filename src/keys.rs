//! The names CS2 uses for keys.

use eframe::egui::{Key, PointerButton};

/// USB scancode, the name in CS2's files, and a label.
#[rustfmt::skip]
const NAMED: &[(u16, &str, &str)] = &[
    (0, "MOUSE1", "Mouse left"), (0, "MOUSE2", "Mouse right"), (0, "MOUSE3", "Mouse middle"),
    (0, "MOUSE4", "Mouse 4"), (0, "MOUSE5", "Mouse 5"), (0, "MWHEELUP", "Wheel up"), (0, "MWHEELDOWN", "Wheel down"),
    (44, "SPACE", "Space"), (225, "SHIFT", "Shift"), (224, "CTRL", "Ctrl"), (226, "ALT", "Alt"),
    (229, "RSHIFT", "Right Shift"), (228, "RCTRL", "Right Ctrl"), (230, "RALT", "Right Alt"),
    (43, "TAB", "Tab"), (57, "CAPSLOCK", "Caps Lock"), (40, "ENTER", "Enter"), (42, "BACKSPACE", "Backspace"),
    (45, "-", "-"), (46, "=", "="), (47, "[", "["), (48, "]", "]"), (49, "\\", "\\"), (51, "SEMICOLON", ";"),
    (52, "'", "'"), (53, "`", "`"), (54, ",", ","), (55, ".", "."), (56, "/", "/"), (100, "NONUSBACKSLASH", "\\ (beside left Shift)"),
    (73, "INS", "Insert"), (76, "DEL", "Delete"), (74, "HOME", "Home"), (77, "END", "End"),
    (75, "PGUP", "Page Up"), (78, "PGDN", "Page Down"), (82, "UPARROW", "Up arrow"), (81, "DOWNARROW", "Down arrow"),
    (80, "LEFTARROW", "Left arrow"), (79, "RIGHTARROW", "Right arrow"),
    (71, "SCROLLLOCK", "Scroll Lock"), (72, "PAUSE", "Pause"), (83, "NUMLOCK", "Num Lock"),
    (98, "KP_INS", "Numpad 0"), (89, "KP_END", "Numpad 1"), (90, "KP_DOWNARROW", "Numpad 2"), (91, "KP_PGDN", "Numpad 3"),
    (92, "KP_LEFTARROW", "Numpad 4"), (93, "KP_5", "Numpad 5"), (94, "KP_RIGHTARROW", "Numpad 6"), (95, "KP_HOME", "Numpad 7"),
    (96, "KP_UPARROW", "Numpad 8"), (97, "KP_PGUP", "Numpad 9"), (99, "KP_DEL", "Numpad ."), (84, "KP_DIVIDE", "Numpad /"),
    (85, "KP_MULTIPLY", "Numpad *"), (86, "KP_MINUS", "Numpad -"), (87, "KP_PLUS", "Numpad +"), (88, "KP_ENTER", "Numpad Enter"),
];

/// One spelling for each key, so `j` and `J`, or `;` and `SEMICOLON`, count as the same.
pub fn id(key: &str) -> String {
    let key = key.trim().to_uppercase();
    let by_name = |name: &str| name.to_owned();
    if let Some(code) = key.strip_prefix("SCANCODE").and_then(|n| n.parse::<u16>().ok()) {
        return match code {
            4..=29 => char::from(b'A' + (code - 4) as u8).to_string(),
            30..=39 => ((code - 29) % 10).to_string(),
            58..=69 => format!("F{}", code - 57),
            _ => NAMED.iter().find(|k| k.0 == code && code != 0).map_or(key, |k| by_name(k.1)),
        };
    }
    match key.as_str() {
        ";" => by_name("SEMICOLON"),
        _ => match key.strip_prefix("KP_").and_then(|n| n.parse::<u16>().ok()) {
            Some(n @ 0..=9) => {
                let label = format!("Numpad {n}");
                NAMED.iter().find(|k| k.2 == label).map_or(key, |k| by_name(k.1))
            }
            _ => key,
        },
    }
}

pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || id(a) == id(b)
}

/// How CS2 writes a key: letters are lowercase and everything else is uppercase.
pub fn file_name(key: &str) -> String {
    let id = id(key);
    if id.chars().count() == 1 { id.to_lowercase() } else { id }
}

pub fn label(key: &str) -> String {
    let id = id(key);
    NAMED.iter().find(|k| k.1 == id).map_or(id, |k| k.2.to_owned())
}

/// Every key that can be bound, for the picker.
pub fn all() -> impl Iterator<Item = String> {
    let named = NAMED.iter().map(|k| k.1.to_owned());
    let letters = ('A'..='Z').chain('0'..='9').map(String::from);
    named.chain(letters).chain((1..=12).map(|n| format!("F{n}")))
}

pub fn from_mouse(button: PointerButton) -> &'static str {
    match button {
        PointerButton::Primary => "MOUSE1",
        PointerButton::Secondary => "MOUSE2",
        PointerButton::Middle => "MOUSE3",
        PointerButton::Extra1 => "MOUSE4",
        PointerButton::Extra2 => "MOUSE5",
    }
}

pub fn from_key(key: Key) -> Option<String> {
    let name = match key {
        Key::Space => "SPACE",
        Key::Tab => "TAB",
        Key::Enter => "ENTER",
        Key::Backspace => "BACKSPACE",
        Key::Insert => "INS",
        Key::Delete => "DEL",
        Key::Home => "HOME",
        Key::End => "END",
        Key::PageUp => "PGUP",
        Key::PageDown => "PGDN",
        Key::ArrowUp => "UPARROW",
        Key::ArrowDown => "DOWNARROW",
        Key::ArrowLeft => "LEFTARROW",
        Key::ArrowRight => "RIGHTARROW",
        Key::Minus => "-",
        Key::Equals | Key::Plus => "=",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backslash | Key::Pipe => "\\",
        Key::Semicolon | Key::Colon => "SEMICOLON",
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Slash | Key::Questionmark => "/",
        other => {
            // Letters, digits and function keys already share CS2's names.
            let name = other.name().to_uppercase();
            return all().find(|key| *key == name);
        }
    };
    Some(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_match() {
        assert!(same("j", "J") && same(";", "semicolon") && same("kp_1", "KP_END"));
        assert!(same("scancode13", "j") && same("scancode39", "0") && same("scancode62", "F5"));
        assert!(!same("1", "KP_END") && !same("scancode0", "MOUSE1"));
        assert_eq!((file_name("J"), file_name("space")), ("j".into(), "SPACE".into()));
        assert_eq!(from_key(Key::F5).as_deref(), Some("F5"));
        assert_eq!(from_key(Key::Num3).as_deref(), Some("3"));
        assert_eq!(from_key(Key::Q).as_deref(), Some("Q"));
        assert_eq!(from_key(Key::Escape), None);
    }
}
