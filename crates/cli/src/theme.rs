use auto_serial_core::highlight::StyleKind;
use crossterm::style::Color;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: &'static str,
    // UI components
    pub border: Color,
    pub title: Color,
    pub available: Color,
    pub busy: Color,
    pub prompt: Color,

    // Log tags & direction
    pub tag_link: Color,
    pub tag_boot: Color,
    pub tag_general: Color,
    pub dir_rx: Color,
    pub dir_tx: Color,

    // Hardware & protocol
    pub hw_pin: Color,
    pub proto_keyword: Color,

    // Hex payload
    pub hex_header: Color,
    pub hex_byte: Color,

    // Metrics & alert levels
    pub metric_label: Color,
    pub metric_ok: Color,
    pub metric_warn: Color,
    pub metric_err: Color,

    // Text & subtle
    pub text_dim: Color,
}

impl Theme {
    // Map a semantic highlight role to this theme's terminal color
    pub fn color(&self, kind: StyleKind) -> Color {
        match kind {
            StyleKind::Border => self.border,
            StyleKind::Title => self.title,
            StyleKind::TagLink => self.tag_link,
            StyleKind::TagBoot => self.tag_boot,
            StyleKind::TagGeneral => self.tag_general,
            StyleKind::DirRx => self.dir_rx,
            StyleKind::DirTx => self.dir_tx,
            StyleKind::HwPin => self.hw_pin,
            StyleKind::ProtoKeyword => self.proto_keyword,
            StyleKind::HexHeader => self.hex_header,
            StyleKind::HexByte => self.hex_byte,
            StyleKind::MetricLabel => self.metric_label,
            StyleKind::MetricOk => self.metric_ok,
            StyleKind::MetricWarn => self.metric_warn,
            StyleKind::MetricErr => self.metric_err,
            StyleKind::TextDim => self.text_dim,
        }
    }
}

// Catppuccin Mocha palette
pub const THEME_CATPPUCCIN: Theme = Theme {
    name: "Catppuccin Mocha",
    border: Color::Rgb { r: 88, g: 91, b: 112 },
    title: Color::Rgb { r: 180, g: 190, b: 254 },      // Lavender
    available: Color::Rgb { r: 166, g: 227, b: 161 },  // Green
    busy: Color::Rgb { r: 243, g: 139, b: 168 },       // Red
    prompt: Color::Rgb { r: 137, g: 180, b: 250 },     // Blue

    tag_link: Color::Rgb { r: 116, g: 199, b: 236 },   // Sapphire
    tag_boot: Color::Rgb { r: 166, g: 227, b: 161 },   // Green
    tag_general: Color::Rgb { r: 203, g: 166, b: 247 },// Mauve
    dir_rx: Color::Rgb { r: 148, g: 226, b: 213 },     // Teal
    dir_tx: Color::Rgb { r: 245, g: 194, b: 231 },     // Pink

    hw_pin: Color::Rgb { r: 137, g: 220, b: 235 },     // Sky
    proto_keyword: Color::Rgb { r: 203, g: 166, b: 247 },// Mauve

    hex_header: Color::Rgb { r: 249, g: 226, b: 175 }, // Yellow/Gold
    hex_byte: Color::Rgb { r: 250, g: 179, b: 135 },   // Peach

    metric_label: Color::Rgb { r: 147, g: 153, b: 178 }, // Overlay0
    metric_ok: Color::Rgb { r: 166, g: 227, b: 161 },    // Green
    metric_warn: Color::Rgb { r: 249, g: 226, b: 175 },  // Yellow
    metric_err: Color::Rgb { r: 243, g: 139, b: 168 },   // Red

    text_dim: Color::Rgb { r: 108, g: 112, b: 134 },   // Overlay1
};
