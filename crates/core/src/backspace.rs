//! Byte sent for the Backspace key.
//! Linux ttys erase with DEL (0x7f); some RTOS shells expect BS (0x08).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Backspace {
    /// 0x7f, the Linux tty default (also what PuTTY / xterm send)
    #[default]
    Del,
    /// 0x08
    Bs,
}

impl Backspace {
    pub const ALL: [Backspace; 2] = [Backspace::Del, Backspace::Bs];

    pub fn byte(self) -> u8 {
        match self {
            Backspace::Del => 0x7f,
            Backspace::Bs => 0x08,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Backspace::Del => "DEL 0x7F",
            Backspace::Bs => "BS 0x08",
        }
    }

    /// Parse a command-line value: `127` / `0x7f` / `del`, or `8` / `0x08` / `bs`
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "127" | "0x7f" | "del" => Some(Backspace::Del),
            "8" | "0x08" | "0x8" | "bs" => Some(Backspace::Bs),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_del() {
        assert_eq!(Backspace::default().byte(), 0x7f);
        assert_eq!(Backspace::Bs.byte(), 0x08);
    }

    #[test]
    fn parse_values() {
        assert_eq!(Backspace::parse("127"), Some(Backspace::Del));
        assert_eq!(Backspace::parse("0x7F"), Some(Backspace::Del));
        assert_eq!(Backspace::parse("8"), Some(Backspace::Bs));
        assert_eq!(Backspace::parse("BS"), Some(Backspace::Bs));
        assert_eq!(Backspace::parse("x"), None);
    }
}
