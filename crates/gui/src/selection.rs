//! Line-granular selection over the log (plan R3: whole lines first).
//! Lines are identified by a monotonically increasing sequence number, so a
//! selection stays valid when old lines are dropped from the front.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineSelection {
    pub anchor: u64,
    pub head: u64,
}

impl LineSelection {
    pub fn at(seq: u64) -> Self {
        Self { anchor: seq, head: seq }
    }

    /// Inclusive range of selected sequence numbers
    pub fn bounds(&self) -> (u64, u64) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    pub fn contains(&self, seq: u64) -> bool {
        let (lo, hi) = self.bounds();
        (lo..=hi).contains(&seq)
    }
}

/// Join the selected lines with CRLF (Windows clipboard / Notepad).
/// `lines` yields `(seq, text)` in order; lines no longer present are skipped.
pub fn copy_text<'a>(sel: LineSelection, lines: impl Iterator<Item = (u64, &'a str)>) -> String {
    let (lo, hi) = sel.bounds();
    lines
        .filter(|(seq, _)| (lo..=hi).contains(seq))
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<(u64, &'static str)> {
        vec![(10, "a"), (11, "b"), (12, "c"), (13, "d")]
    }

    #[test]
    fn forward_and_backward_drag() {
        let fwd = LineSelection { anchor: 11, head: 12 };
        let back = LineSelection { anchor: 12, head: 11 };
        assert_eq!(copy_text(fwd, lines().into_iter()), "b\r\nc");
        assert_eq!(copy_text(back, lines().into_iter()), "b\r\nc");
    }

    #[test]
    fn single_line() {
        assert_eq!(copy_text(LineSelection::at(13), lines().into_iter()), "d");
    }

    #[test]
    fn dropped_lines_are_skipped() {
        // lines 5..9 were already removed by the scrollback cap
        let sel = LineSelection { anchor: 5, head: 10 };
        assert_eq!(copy_text(sel, lines().into_iter()), "a");
        assert!(sel.contains(7) && !sel.contains(11));
    }
}
