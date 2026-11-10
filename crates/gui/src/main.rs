// No console window for release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod input;
mod runner;
mod selection;
mod text;
mod theme;

use gpui_kit::*;

fn main() {
    // Same as the CLI: `auto_serial_gui COMx` locks a specific port
    let locked_port = std::env::args().nth(1);

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        app::bind_keys(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(800.), px(500.)),
                cx,
            ))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let view = cx.new(|cx| {
                // Redraw on move / resize so the toolbar's window size stays current
                // (moving to a monitor with another scale also changes it)
                cx.observe_window_bounds(window, |_, _, cx| cx.notify()).detach();
                app::SerialApp::new(locked_port, cx)
            });
            // Keys go to the board right away, without clicking the window first
            window.focus(&view.read(cx).focus_handle(), cx);
            view
        })
        .expect("failed to open window");
    });
}
