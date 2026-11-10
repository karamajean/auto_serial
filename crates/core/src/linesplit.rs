/// Incremental byte-stream to line splitter.
///
/// - Keeps an incomplete UTF-8 sequence at the end of a chunk until the next chunk arrives.
/// - Drops invalid UTF-8 bytes.
/// - Emits each complete line without its trailing `\n` / `\r`.
/// - Text without a newline (e.g. a shell prompt) stays buffered until the caller
///   takes it with [`LineSplitter::take_partial`] or [`LineSplitter::finish`].
#[derive(Default)]
pub struct LineSplitter {
    leftover: Vec<u8>,
    line_buffer: String,
}

impl LineSplitter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed raw bytes; `on_line` is called once per complete line.
    pub fn push(&mut self, bytes: &[u8], mut on_line: impl FnMut(&str)) {
        self.leftover.extend_from_slice(bytes);

        // Decode everything that is available now. Invalid bytes are skipped;
        // only an incomplete sequence at the very end waits for the next chunk.
        let mut start = 0;
        loop {
            match std::str::from_utf8(&self.leftover[start..]) {
                Ok(valid_str) => {
                    self.line_buffer.push_str(valid_str);
                    start = self.leftover.len();
                    break;
                }
                Err(e) => {
                    let valid_end = start + e.valid_up_to();
                    if let Ok(valid_str) = std::str::from_utf8(&self.leftover[start..valid_end]) {
                        self.line_buffer.push_str(valid_str);
                    }
                    match e.error_len() {
                        Some(err_len) => start = valid_end + err_len,
                        None => {
                            start = valid_end;
                            break;
                        }
                    }
                }
            }
        }
        self.leftover.drain(..start);
        Self::drain_lines(&mut self.line_buffer, &mut on_line);
    }

    /// Take buffered text that has no newline yet (called on read timeout).
    pub fn take_partial(&mut self) -> Option<String> {
        if !self.line_buffer.is_empty() && !self.line_buffer.ends_with('\n') {
            let raw = self.line_buffer.trim_end_matches('\r').to_string();
            self.line_buffer.clear();
            Some(raw)
        } else {
            None
        }
    }

    /// Take whatever is left when the session ends.
    pub fn finish(&mut self) -> Option<String> {
        // An incomplete UTF-8 sequence can never be completed now
        self.leftover.clear();
        if self.line_buffer.is_empty() {
            return None;
        }
        let raw = self.line_buffer.trim_end_matches('\r').to_string();
        self.line_buffer.clear();
        Some(raw)
    }

    fn drain_lines(lines: &mut String, on_line: &mut impl FnMut(&str)) {
        while let Some(pos) = lines.find('\n') {
            on_line(lines[..pos].trim_end_matches('\r'));
            lines.drain(..=pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(sp: &mut LineSplitter, bytes: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        sp.push(bytes, |l| out.push(l.to_string()));
        out
    }

    #[test]
    fn splits_crlf_and_lf() {
        let mut sp = LineSplitter::new();
        assert_eq!(collect(&mut sp, b"a\r\nb\nc"), vec!["a", "b"]);
        assert_eq!(sp.take_partial().as_deref(), Some("c"));
        assert_eq!(sp.take_partial(), None);
    }

    #[test]
    fn line_across_chunks() {
        let mut sp = LineSplitter::new();
        assert!(collect(&mut sp, b"hel").is_empty());
        assert_eq!(collect(&mut sp, b"lo\r\n"), vec!["hello"]);
    }

    #[test]
    fn utf8_split_across_chunks() {
        let bytes = "測試\n".as_bytes();
        let mut sp = LineSplitter::new();
        assert!(collect(&mut sp, &bytes[..2]).is_empty());
        assert!(collect(&mut sp, &bytes[2..4]).is_empty());
        assert_eq!(collect(&mut sp, &bytes[4..]), vec!["測試"]);
    }

    #[test]
    fn invalid_utf8_is_dropped() {
        let mut sp = LineSplitter::new();
        // Text after the invalid byte is decoded in the same push
        assert_eq!(collect(&mut sp, b"a\xffb\n"), vec!["ab"]);
        assert_eq!(collect(&mut sp, b"c\n"), vec!["c"]);
    }

    #[test]
    fn burst_of_invalid_bytes_does_not_stall() {
        let mut sp = LineSplitter::new();
        assert_eq!(collect(&mut sp, b"\xff\xfe\x80ok\r\n\xffnext\n"), vec!["ok", "next"]);
        assert_eq!(sp.take_partial(), None);
    }

    #[test]
    fn incomplete_tail_after_invalid_byte_is_kept() {
        let bytes = "測\n".as_bytes();
        let mut sp = LineSplitter::new();
        let mut chunk = b"\xffa".to_vec();
        chunk.extend_from_slice(&bytes[..2]);
        assert!(collect(&mut sp, &chunk).is_empty());
        assert_eq!(collect(&mut sp, &bytes[2..]), vec!["a測"]);
    }

    #[test]
    fn prompt_without_newline() {
        let mut sp = LineSplitter::new();
        assert!(collect(&mut sp, b"nsh> ").is_empty());
        assert_eq!(sp.take_partial().as_deref(), Some("nsh> "));
        assert_eq!(collect(&mut sp, b"ls\r\n"), vec!["ls"]);
    }

    #[test]
    fn finish_trims_cr() {
        let mut sp = LineSplitter::new();
        let _ = collect(&mut sp, b"tail\r");
        assert_eq!(sp.finish().as_deref(), Some("tail"));
        assert_eq!(sp.finish(), None);
    }
}
