// No console window for release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod runner;
mod text;
mod theme;

use gpui_kit::*;

fn main() {
    // Same as the CLI: `auto_serial_gui COMx` locks a specific port
    let locked_port = std::env::args().nth(1);

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.), px(700.)),
                cx,
            ))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |_, cx| {
            cx.new(|cx| app::SerialApp::new(locked_port, cx))
        })
        .expect("failed to open window");
    });
}
