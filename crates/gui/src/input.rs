//! Keystroke -> bytes sent to the board, matching the CLI's raw-mode mapping
//! (crates/cli/src/main.rs): Enter -> \r, Backspace -> 0x7f or 0x08 (selectable,
//! default 0x7f), Esc -> 0x1b, Tab -> \t (bound as an action, see app.rs),
//! printable chars as UTF-8.
//! Other keys (arrows, F-keys, ...) are ignored, as in the CLI.

use auto_serial_core::backspace::Backspace;

pub const CTRL_C: &[u8] = b"\x03";
pub const TAB: &[u8] = b"\t";

/// `key` / `key_char` are GPUI's `Keystroke` fields.
pub fn key_bytes(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
    platform: bool,
    backspace: Backspace,
) -> Option<Vec<u8>> {
    match key {
        "enter" => return Some(b"\r".to_vec()),
        "backspace" => return Some(vec![backspace.byte()]),
        "escape" => return Some(b"\x1b".to_vec()),
        _ => {}
    }
    // Shortcut combinations are not text
    if ctrl || alt || platform {
        return None;
    }
    let text = key_char?;
    if text.is_empty() || text.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(text.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_keys() {
        assert_eq!(key_bytes("enter", None, false, false, false, Backspace::Del), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("backspace", None, false, false, false, Backspace::Del), Some(b"\x7f".to_vec()));
        assert_eq!(key_bytes("backspace", None, false, false, false, Backspace::Bs), Some(b"\x08".to_vec()));
        assert_eq!(key_bytes("escape", None, false, false, false, Backspace::Del), Some(b"\x1b".to_vec()));
    }

    #[test]
    fn printable() {
        assert_eq!(key_bytes("a", Some("a"), false, false, false, Backspace::Del), Some(b"a".to_vec()));
        assert_eq!(key_bytes("a", Some("A"), false, false, false, Backspace::Del), Some(b"A".to_vec()));
        assert_eq!(key_bytes("space", Some(" "), false, false, false, Backspace::Del), Some(b" ".to_vec()));
        assert_eq!(key_bytes("1", Some("!"), false, false, false, Backspace::Del), Some(b"!".to_vec()));
    }

    #[test]
    fn ignored() {
        assert_eq!(key_bytes("up", None, false, false, false, Backspace::Del), None);
        assert_eq!(key_bytes("f5", None, false, false, false, Backspace::Del), None);
        assert_eq!(key_bytes("a", Some("a"), true, false, false, Backspace::Del), None);
        assert_eq!(key_bytes("a", Some("a"), false, true, false, Backspace::Del), None);
    }
}
