use crate::theme::Theme;
use crossterm::style::Stylize;

// Highlight a single line of log based on domain-specific patterns
pub fn highlight_line(line: &str, theme: &Theme) -> String {
    // Pass-through existing ANSI escape sequences to prevent double-coloring
    if line.contains("\x1b[") {
        return line.to_string();
    }

    let mut result = String::with_capacity(line.len() * 3);
    let mut remaining = line;

    // Scan for tags like [LINK], [BOOT], etc.
    while let Some(open_idx) = remaining.find('[') {
        let prefix = &remaining[..open_idx];
        result.push_str(&highlight_segment(prefix, theme));

        if let Some(close_offset) = remaining[open_idx..].find(']') {
            let close_idx = open_idx + close_offset;
            let tag_content = &remaining[open_idx + 1..close_idx];
            let tag_color = match tag_content {
                "LINK" => theme.tag_link,
                "BOOT" => theme.tag_boot,
                "ERROR" | "ERR" | "FAIL" => theme.metric_err,
                "WARN" => theme.metric_warn,
                _ => theme.tag_general,
            };

            // Format [TAG] with dimmed bracket frame and bold content
            result.push_str(&format!(
                "{}{}{}",
                "[".with(theme.border),
                tag_content.with(tag_color).bold(),
                "]".with(theme.border)
            ));

            remaining = &remaining[close_idx + 1..];
        } else {
            // Unmatched '['
            result.push('[');
            remaining = &remaining[open_idx + 1..];
        }
    }

    // Process remaining segment
    if !remaining.is_empty() {
        result.push_str(&highlight_segment(remaining, theme));
    }

    result
}

// Check if token is a standard 2-digit hex byte (e.g. A5, 06, C0)
#[inline]
fn is_hex_byte(s: &str) -> bool {
    s.len() == 2 && s.chars().all(|c| c.is_ascii_hexdigit())
}

// Check if token is a pin identifier like PB.15, PA.0, etc.
#[inline]
fn is_pin_identifier(s: &str) -> bool {
    s.starts_with("P")
        && s.len() >= 4
        && s.chars().nth(2) == Some('.')
        && s[3..].chars().all(|c| c.is_ascii_digit())
}

// Highlight non-tag text segments with token-aware contextual styling
fn highlight_segment(segment: &str, theme: &Theme) -> String {
    let mut out = String::with_capacity(segment.len() * 2);
    let mut prev_keyword = "";

    for token in segment.split_inclusive(|c: char| c.is_whitespace() || c == ':' || c == '(' || c == ')' || c == ',') {
        let trimmed = token.trim_matches(|c: char| c.is_whitespace() || c == ':' || c == '(' || c == ')' || c == ',');
        if trimmed.is_empty() {
            out.push_str(token);
            continue;
        }

        let styled = match trimmed {
            // Direction indicators
            "RX" | "<-" => trimmed.with(theme.dir_rx).bold().to_string(),
            "TX" | "->" => trimmed.with(theme.dir_tx).bold().to_string(),

            // Protocol commands & modes
            "HELLO" | "HELLO_ACK" | "STATE" => trimmed.with(theme.proto_keyword).bold().to_string(),
            "DEV" | "mode" => trimmed.with(theme.title).to_string(),
            "proto" | "fw" => trimmed.with(theme.metric_label).to_string(),

            // Hardware, Bus & MCU names
            "UART3" | "M253" | "HMI" => trimmed.with(theme.hw_pin).bold().to_string(),
            _ if is_pin_identifier(trimmed) => trimmed.with(theme.hw_pin).bold().to_string(),

            // Frame header / sync byte (A5)
            "A5" => trimmed.with(theme.hex_header).bold().to_string(),

            // Repetitive status phrasing dimming
            "waiting" | "for" | "the" => trimmed.with(theme.text_dim).to_string(),

            // Hex byte in data stream
            _ if is_hex_byte(trimmed) => trimmed.with(theme.hex_byte).to_string(),

            // Hex notation with prefix 0x (e.g. 0x01)
            _ if trimmed.starts_with("0x") || trimmed.starts_with("0X") => {
                trimmed.with(theme.hex_header).bold().to_string()
            }

            // Metrics / Status counter labels
            "errors" => trimmed.with(theme.metric_err).bold().to_string(),
            "lost" => trimmed.with(theme.metric_warn).bold().to_string(),
            "valid" => trimmed.with(theme.metric_ok).to_string(),
            "bytes" | "frames" => trimmed.with(theme.metric_label).to_string(),

            // Numbers: contextual coloring based on preceding label
            _ if trimmed.chars().all(|c| c.is_ascii_digit()) => {
                let val: u64 = trimmed.parse().unwrap_or(0);
                match prev_keyword {
                    "errors" => {
                        if val > 0 {
                            trimmed.with(theme.metric_err).bold().to_string()
                        } else {
                            trimmed.with(theme.metric_ok).to_string()
                        }
                    }
                    "lost" => {
                        if val > 0 {
                            trimmed.with(theme.metric_warn).bold().to_string()
                        } else {
                            trimmed.with(theme.text_dim).to_string()
                        }
                    }
                    "valid" => {
                        if val > 0 {
                            trimmed.with(theme.metric_ok).bold().to_string()
                        } else {
                            trimmed.with(theme.text_dim).to_string()
                        }
                    }
                    _ => {
                        if val > 0 {
                            trimmed.with(theme.hex_byte).to_string()
                        } else {
                            trimmed.with(theme.text_dim).to_string()
                        }
                    }
                }
            }

            _ => trimmed.to_string(),
        };

        // Update context tracking
        if !trimmed.is_empty() {
            prev_keyword = trimmed;
        }

        out.push_str(&token.replace(trimmed, &styled));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEME_CATPPUCCIN;

    #[test]
    fn test_highlight_sample_lines() {
        let lines = [
            "[LINK] RX HELLO    : A5 04 10 20 30 40 50 60 7F",
            "[LINK] HMI is ready (demo frame: type 0x7E): PA.2 now drives UART3 TX",
            "[LINK] <- HELLO: proto 9, HMI fw 0.1, DEV mode",
            "[LINK] TX HELLO_ACK: A5 03 11 22 33 44 55 66",
            "[LINK] -> HELLO_ACK (proto 9, M253 fw 0.1) + STATE",
            "[LINK] TX STATE    : A5 02 AA BB CC DD EE F0    [BOOT] Demo output off",
            "[LINK] waiting for the HMI: rx bytes 128, valid frames 0, uart errors 3, lost 1",
        ];

        for line in lines {
            let out = highlight_line(line, &THEME_CATPPUCCIN);
            assert!(out.contains("\x1b["));
        }
    }
}
