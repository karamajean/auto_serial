//! Turn a raw serial line into displayable text.
//! The GUI is not a terminal emulator: ANSI escape sequences are removed,
//! tabs become spaces and other control characters are dropped.

/// Returns the display text and whether the line contained ANSI escapes.
pub fn sanitize(line: &str) -> (String, bool) {
    let mut out = String::with_capacity(line.len());
    let mut had_ansi = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                had_ansi = true;
                match chars.peek() {
                    // CSI: ESC [ params... final byte 0x40..=0x7E
                    Some('[') => {
                        chars.next();
                        for n in chars.by_ref() {
                            if ('\x40'..='\x7e').contains(&n) {
                                break;
                            }
                        }
                    }
                    // Other two-char escape sequences
                    Some(_) => {
                        chars.next();
                    }
                    None => {}
                }
            }
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    (out, had_ansi)
}

/// Approximate width in monospace cells (CJK / fullwidth = 2). Only used to
/// pick the widest line for horizontal scrolling, so it need not be exact.
pub fn display_width(s: &str) -> usize {
    s.chars()
        .map(|c| match c as u32 {
            0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD => 2,
            _ => 1,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_sgr() {
        assert_eq!(sanitize("\x1b[31mred\x1b[0m ok"), ("red ok".to_string(), true));
    }

    #[test]
    fn plain_line_unchanged() {
        assert_eq!(sanitize("[LINK] RX A5"), ("[LINK] RX A5".to_string(), false));
    }

    #[test]
    fn tabs_and_controls() {
        assert_eq!(sanitize("a\tb\x07c"), ("a    bc".to_string(), false));
    }

    #[test]
    fn unterminated_escape() {
        assert_eq!(sanitize("x\x1b[12"), ("x".to_string(), true));
        assert_eq!(sanitize("x\x1b"), ("x".to_string(), true));
    }

    #[test]
    fn width_counts_cjk_as_two() {
        assert_eq!(display_width("COM4"), 4);
        assert_eq!(display_width("已連線 COM4"), 11);
    }
}
