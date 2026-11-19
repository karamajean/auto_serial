//! Turn a raw serial line into displayable text.
//! The GUI is not a terminal emulator: ANSI escape sequences are removed,
//! tabs become spaces and other control characters are dropped.
//! Only the line editing a shell echo needs is applied: backspace moves the
//! cursor left, a carriage return moves it to the start of the line (later
//! text overwrites) and `ESC [ K` / `ESC [ J` erase from the cursor to the end.

/// Returns the display text and whether the line contained ANSI escapes.
pub fn sanitize(line: &str) -> (String, bool) {
    let mut out: Vec<char> = Vec::with_capacity(line.len());
    let mut col = 0; // cursor position in `out`
    let mut had_ansi = false;
    let mut chars = line.chars().peekable();

    fn put(out: &mut Vec<char>, col: &mut usize, c: char) {
        if *col < out.len() {
            out[*col] = c;
        } else {
            out.push(c);
        }
        *col += 1;
    }

    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                had_ansi = true;
                match chars.peek() {
                    // CSI: ESC [ params... final byte 0x40..=0x7E
                    Some('[') => {
                        chars.next();
                        let mut default_param = true; // no parameter, or 0
                        for n in chars.by_ref() {
                            if ('\x40'..='\x7e').contains(&n) {
                                // K: erase to end of line (bash readline); J: erase to
                                // end of screen (busybox ash). One line is all we hold,
                                // so both cut at the cursor
                                if (n == 'K' || n == 'J') && default_param {
                                    out.truncate(col);
                                }
                                break;
                            }
                            default_param &= n == '0';
                        }
                    }
                    // Other two-char escape sequences
                    Some(_) => {
                        chars.next();
                    }
                    None => {}
                }
            }
            '\x08' => col = col.saturating_sub(1),
            '\r' => col = 0,
            '\t' => (0..4).for_each(|_| put(&mut out, &mut col, ' ')),
            c if c.is_control() => {}
            c => put(&mut out, &mut col, c),
        }
    }
    (out.into_iter().collect(), had_ansi)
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
    fn backspace_echo() {
        // Shell echo of Backspace: "\b \b"
        assert_eq!(sanitize("lsx\x08 \x08"), ("ls ".to_string(), false));
        assert_eq!(sanitize("ab\x08\x08pwd"), ("pwd".to_string(), false));
        assert_eq!(sanitize("\x08\x08a"), ("a".to_string(), false));
    }

    #[test]
    fn carriage_return_overwrites() {
        assert_eq!(sanitize("10%\r20%"), ("20%".to_string(), false));
        assert_eq!(sanitize("abcdef\rxy"), ("xycdef".to_string(), false));
        assert_eq!(sanitize("abc\r"), ("abc".to_string(), false));
    }

    #[test]
    fn erase_to_end_of_line() {
        assert_eq!(sanitize("abc\x08\x1b[K"), ("ab".to_string(), true));
        assert_eq!(sanitize("abcdef\rxy\x1b[0K"), ("xy".to_string(), true));
        // Other erase modes are ignored
        assert_eq!(sanitize("abc\r\x1b[2K"), ("abc".to_string(), true));
    }

    #[test]
    fn busybox_ash_backspace_echo() {
        // Buildroot / busybox ash echoes Backspace as "\b ESC[J"
        assert_eq!(sanitize("# ls -al\x08\x1b[J"), ("# ls -a".to_string(), true));
        assert_eq!(sanitize("# ls -al\x08\x1b[J\x08\x1b[J\x08\x1b[J"), ("# ls ".to_string(), true));
        // Other erase modes are still ignored
        assert_eq!(sanitize("abc\r\x1b[2J"), ("abc".to_string(), true));
    }

    #[test]
    fn width_counts_cjk_as_two() {
        assert_eq!(display_width("COM4"), 4);
        assert_eq!(display_width("已連線 COM4"), 11);
    }
}
