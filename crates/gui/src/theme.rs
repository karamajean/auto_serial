//! Catppuccin Mocha, same values as crates/cli/src/theme.rs.

use auto_serial_core::highlight::StyleKind;

pub const BASE: u32 = 0x1e1e2e;
pub const MANTLE: u32 = 0x181825;
pub const TEXT: u32 = 0xcdd6f4;
pub const BORDER: u32 = 0x585b70;
pub const AVAILABLE: u32 = 0xa6e3a1; // Green
pub const BUSY: u32 = 0xf38ba8; // Red
pub const PROMPT: u32 = 0x89b4fa; // Blue
pub const WARN: u32 = 0xf9e2af; // Yellow
pub const DIM: u32 = 0x6c7086; // Overlay1

pub fn color(kind: StyleKind) -> u32 {
    match kind {
        StyleKind::Border => BORDER,
        StyleKind::Title => 0xb4befe,        // Lavender
        StyleKind::TagLink => 0x74c7ec,      // Sapphire
        StyleKind::TagBoot => 0xa6e3a1,      // Green
        StyleKind::TagGeneral => 0xcba6f7,   // Mauve
        StyleKind::DirRx => 0x94e2d5,        // Teal
        StyleKind::DirTx => 0xf5c2e7,        // Pink
        StyleKind::HwPin => 0x89dceb,        // Sky
        StyleKind::ProtoKeyword => 0xcba6f7, // Mauve
        StyleKind::HexHeader => 0xf9e2af,    // Yellow/Gold
        StyleKind::HexByte => 0xfab387,      // Peach
        StyleKind::MetricLabel => 0x9399b2,  // Overlay0
        StyleKind::MetricOk => 0xa6e3a1,     // Green
        StyleKind::MetricWarn => 0xf9e2af,   // Yellow
        StyleKind::MetricErr => 0xf38ba8,    // Red
        StyleKind::TextDim => DIM,
    }
}
