//! Keystroke -> bytes sent to the board, matching the CLI's raw-mode mapping
//! (crates/cli/src/main.rs): Enter -> \r, Backspace -> 0x08, Esc -> 0x1b,
//! Tab -> \t (bound as an action, see app.rs), printable chars as UTF-8.
//! Other keys (arrows, F-keys, ...) are ignored, as in the CLI.

pub const CTRL_C: &[u8] = b"\x03";
pub const TAB: &[u8] = b"\t";

/// `key` / `key_char` are GPUI's `Keystroke` fields.
pub fn key_bytes(key: &str, key_char: Option<&str>, ctrl: bool, alt: bool, platform: bool) -> Option<Vec<u8>> {
    match key {
        "enter" => return Some(b"\r".to_vec()),
        "backspace" => return Some(b"\x08".to_vec()),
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
        assert_eq!(key_bytes("enter", None, false, false, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("backspace", None, false, false, false), Some(b"\x08".to_vec()));
        assert_eq!(key_bytes("escape", None, false, false, false), Some(b"\x1b".to_vec()));
    }

    #[test]
    fn printable() {
        assert_eq!(key_bytes("a", Some("a"), false, false, false), Some(b"a".to_vec()));
        assert_eq!(key_bytes("a", Some("A"), false, false, false), Some(b"A".to_vec()));
        assert_eq!(key_bytes("space", Some(" "), false, false, false), Some(b" ".to_vec()));
        assert_eq!(key_bytes("1", Some("!"), false, false, false), Some(b"!".to_vec()));
    }

    #[test]
    fn ignored() {
        assert_eq!(key_bytes("up", None, false, false, false), None);
        assert_eq!(key_bytes("f5", None, false, false, false), None);
        assert_eq!(key_bytes("a", Some("a"), true, false, false), None);
        assert_eq!(key_bytes("a", Some("a"), false, true, false), None);
    }
}
