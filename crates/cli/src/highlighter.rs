use crate::theme::Theme;
use auto_serial_core::highlight::{highlight, Highlighted};
use crossterm::style::Stylize;

// Render a log line as an ANSI-colored string using the core highlighter
pub fn highlight_line(line: &str, theme: &Theme) -> String {
    let spans = match highlight(line) {
        Highlighted::Spans(spans) => spans,
        Highlighted::RawAnsi => return line.to_string(),
    };

    let mut result = String::with_capacity(line.len() * 3);
    for span in spans {
        let text = &line[span.range];
        match span.style {
            None => result.push_str(text),
            Some(style) if style.bold => {
                result.push_str(&text.with(theme.color(style.kind)).bold().to_string())
            }
            Some(style) => result.push_str(&text.with(theme.color(style.kind)).to_string()),
        }
    }
    result
}
