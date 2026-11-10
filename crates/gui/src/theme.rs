//! Catppuccin Mocha, same values as crates/cli/src/theme.rs.
//!
//! Colors are always named by their Mocha (dark) value; `c()` swaps them for
//! the Catppuccin Latte counterpart while the light theme is on.

use auto_serial_core::highlight::StyleKind;
use gpui_kit::{rgb, Rgba};
use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

/// A Mocha color as it should be painted in the current theme
pub fn c(mocha: u32) -> Rgba {
    rgb(if is_light() { latte(mocha) } else { mocha })
}

/// Mocha -> Latte, matched by palette role
fn latte(mocha: u32) -> u32 {
    match mocha {
        0x1e1e2e => 0xffffff, // Base: pure white instead of Latte's #eff1f5
        0x181825 => 0xe6e9ef, // Mantle
        0xcdd6f4 => 0x000000, // Text: pure black instead of Latte's #4c4f69
        0x313244 => 0xccd0da, // Surface0
        0x45475a => 0xbcc0cc, // Surface1
        0x585b70 => 0xacb0be, // Surface2
        0x6c7086 => 0x8c8fa1, // Overlay0 -> Overlay1 for readable dim text
        0x9399b2 => 0x7c7f93, // Overlay2
        0xb4befe => 0x7287fd, // Lavender
        0x74c7ec => 0x209fb5, // Sapphire
        0xa6e3a1 => 0x40a02b, // Green
        0xcba6f7 => 0x8839ef, // Mauve
        0x94e2d5 => 0x179299, // Teal
        0xf5c2e7 => 0xea76cb, // Pink
        0x89dceb => 0x04a5e5, // Sky
        0x89b4fa => 0x1e66f5, // Blue
        0xf9e2af => 0xdf8e1d, // Yellow
        0xfab387 => 0xfe640b, // Peach
        0xf38ba8 => 0xd20f39, // Red
        other => other,
    }
}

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
