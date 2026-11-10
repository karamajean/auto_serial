//! Domain-specific log highlighting, independent of any rendering backend.
//!
//! The highlighter only decides *which* role each piece of text has
//! ([`StyleKind`]); each frontend maps the roles to its own colors.

use std::ops::Range;

/// Semantic color role. Names match the fields of the CLI `Theme`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKind {
    Border,
    Title,
    TagLink,
    TagBoot,
    TagGeneral,
    DirRx,
    DirTx,
    HwPin,
    ProtoKeyword,
    HexHeader,
    HexByte,
    MetricLabel,
    MetricOk,
    MetricWarn,
    MetricErr,
    TextDim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub kind: StyleKind,
    pub bold: bool,
}

/// A byte range of the input line. `style == None` means plain text.
/// Spans are contiguous and cover the whole line. A styled span may be empty
/// (e.g. the content of `[]`); frontends must still emit it to stay identical
/// to the original CLI output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Option<Style>,
}

pub enum Highlighted {
    Spans(Vec<Span>),
    /// The line already contains ANSI escape codes; show it unmodified.
    RawAnsi,
}

/// Highlight a single line of log based on domain-specific patterns
pub fn highlight(line: &str) -> Highlighted {
    // Pass-through existing ANSI escape sequences to prevent double-coloring
    if line.contains("\x1b[") {
        return Highlighted::RawAnsi;
    }

    let mut out = SpanBuilder::default();
    let mut pos = 0; // byte offset of `remaining` within `line`
    let mut remaining = line;

    // Scan for tags like [LINK], [BOOT], etc.
    while let Some(open_idx) = remaining.find('[') {
        segment_spans(&remaining[..open_idx], pos, &mut out);

        if let Some(close_offset) = remaining[open_idx..].find(']') {
            let close_idx = open_idx + close_offset;
            let tag_content = &remaining[open_idx + 1..close_idx];
            let tag_kind = match tag_content {
                "LINK" => StyleKind::TagLink,
                "BOOT" => StyleKind::TagBoot,
                "ERROR" | "ERR" | "FAIL" => StyleKind::MetricErr,
                "WARN" => StyleKind::MetricWarn,
                _ => StyleKind::TagGeneral,
            };

            // [TAG] with dimmed bracket frame and bold content
            let border = Style { kind: StyleKind::Border, bold: false };
            out.push(pos + open_idx..pos + open_idx + 1, Some(border));
            out.push(
                pos + open_idx + 1..pos + close_idx,
                Some(Style { kind: tag_kind, bold: true }),
            );
            out.push(pos + close_idx..pos + close_idx + 1, Some(border));

            pos += close_idx + 1;
            remaining = &remaining[close_idx + 1..];
        } else {
            // Unmatched '['
            out.push(pos + open_idx..pos + open_idx + 1, None);
            pos += open_idx + 1;
            remaining = &remaining[open_idx + 1..];
        }
    }

    // Process remaining segment
    segment_spans(remaining, pos, &mut out);

    Highlighted::Spans(out.spans)
}

#[derive(Default)]
struct SpanBuilder {
    spans: Vec<Span>,
}

impl SpanBuilder {
    fn push(&mut self, range: Range<usize>, style: Option<Style>) {
        if style.is_none() {
            if range.is_empty() {
                return;
            }
            // Merge adjacent plain text
            if let Some(last) = self.spans.last_mut() {
                if last.style.is_none() && last.range.end == range.start {
                    last.range.end = range.end;
                    return;
                }
            }
        }
        self.spans.push(Span { range, style });
    }
}

// Check if token is a standard 2-digit hex byte (e.g. A5, 06, C0)
#[inline]
fn is_hex_byte(s: &str) -> bool {
    s.len() == 2 && s.chars().all(|c| c.is_ascii_hexdigit())
}

// Check if token is a pin identifier like PB.15, PA.0, etc.
#[inline]
fn is_pin_identifier(s: &str) -> bool {
    // Compare bytes: slicing the str at a fixed offset panics when the second
    // character is multi-byte (e.g. "P中.1")
    let b = s.as_bytes();
    b.len() >= 4 && b[0] == b'P' && b[2] == b'.' && b[3..].iter().all(|c| c.is_ascii_digit())
}

#[inline]
fn is_delim(c: char) -> bool {
    c.is_whitespace() || c == ':' || c == '(' || c == ')' || c == ','
}

#[inline]
fn st(kind: StyleKind, bold: bool) -> Option<Style> {
    Some(Style { kind, bold })
}

// Highlight non-tag text segments with token-aware contextual styling.
// `base` is the byte offset of `segment` within the whole line.
fn segment_spans(segment: &str, base: usize, out: &mut SpanBuilder) {
    use StyleKind::*;

    let mut prev_keyword = "";
    let mut tok_start = 0;

    for token in segment.split_inclusive(is_delim) {
        let start = base + tok_start;
        tok_start += token.len();

        let trimmed = token.trim_matches(is_delim);
        if trimmed.is_empty() {
            out.push(start..start + token.len(), None);
            continue;
        }

        let style = match trimmed {
            // Direction indicators
            "RX" | "<-" => st(DirRx, true),
            "TX" | "->" => st(DirTx, true),

            // Protocol commands & modes
            "HELLO" | "HELLO_ACK" | "STATE" => st(ProtoKeyword, true),
            "DEV" | "mode" => st(Title, false),
            "proto" | "fw" => st(MetricLabel, false),

            // Hardware, Bus & MCU names
            "UART3" | "M253" | "HMI" => st(HwPin, true),
            _ if is_pin_identifier(trimmed) => st(HwPin, true),

            // Frame header / sync byte (A5)
            "A5" => st(HexHeader, true),

            // Repetitive status phrasing dimming
            "waiting" | "for" | "the" => st(TextDim, false),

            // Hex byte in data stream
            _ if is_hex_byte(trimmed) => st(HexByte, false),

            // Hex notation with prefix 0x (e.g. 0x01)
            _ if trimmed.starts_with("0x") || trimmed.starts_with("0X") => st(HexHeader, true),

            // Metrics / Status counter labels
            "errors" => st(MetricErr, true),
            "lost" => st(MetricWarn, true),
            "valid" => st(MetricOk, false),
            "bytes" | "frames" => st(MetricLabel, false),

            // Numbers: contextual coloring based on preceding label
            _ if trimmed.chars().all(|c| c.is_ascii_digit()) => {
                let val: u64 = trimmed.parse().unwrap_or(0);
                match prev_keyword {
                    "errors" => if val > 0 { st(MetricErr, true) } else { st(MetricOk, false) },
                    "lost" => if val > 0 { st(MetricWarn, true) } else { st(TextDim, false) },
                    "valid" => if val > 0 { st(MetricOk, true) } else { st(TextDim, false) },
                    _ => if val > 0 { st(HexByte, false) } else { st(TextDim, false) },
                }
            }

            _ => None,
        };

        prev_keyword = trimmed;

        // A token is the word followed by at most one delimiter char,
        // so the word always starts at the beginning of the token.
        out.push(start..start + trimmed.len(), style);
        out.push(start + trimmed.len()..start + token.len(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(line: &str) -> Vec<Span> {
        match highlight(line) {
            Highlighted::Spans(s) => s,
            Highlighted::RawAnsi => panic!("unexpected RawAnsi"),
        }
    }

    #[test]
    fn spans_cover_whole_line() {
        let lines = [
            "[LINK] RX HELLO    : A5 04 10 20 30 40 50 60 7F",
            "a [X] b [",
            "[]",
            "中文 [BOOT] 測試 RX → TX",
            "",
        ];
        for line in lines {
            let mut end = 0;
            for s in spans(line) {
                assert_eq!(s.range.start, end, "gap in {line:?}");
                end = s.range.end;
            }
            assert_eq!(end, line.len(), "not covered: {line:?}");
        }
    }

    #[test]
    fn pin_identifier_with_multibyte_char() {
        assert!(is_pin_identifier("PB.15"));
        assert!(is_pin_identifier("PA.0"));
        assert!(!is_pin_identifier("PB."));
        assert!(!is_pin_identifier("PB.x"));
        // Used to panic: byte 3 is inside the 3-byte character
        assert!(!is_pin_identifier("P中.1"));
        assert!(!is_pin_identifier("Pé.1"));
        let _ = spans("pin P中.1 P😀.2 ok");
    }

    #[test]
    fn ansi_line_is_raw() {
        assert!(matches!(highlight("\x1b[31mred"), Highlighted::RawAnsi));
    }
}
