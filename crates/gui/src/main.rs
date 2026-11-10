// No console window for release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod input;
mod runner;
mod selection;
mod text;
mod theme;

use gpui_kit::*;

/// Initial window size in physical pixels, the same on every monitor scale
const WINDOW_PX: (f32, f32) = (800., 500.);

/// Scale factor of the primary monitor (where `Bounds::centered(None, ..)`
/// opens the window). GPUI only knows the scale after a window exists.
#[cfg(windows)]
fn primary_scale() -> f32 {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32", kind = "raw-dylib")]
    extern "system" {
        fn MonitorFromPoint(pt: Point, flags: u32) -> isize;
    }
    #[link(name = "shcore", kind = "raw-dylib")]
    extern "system" {
        fn GetDpiForMonitor(monitor: isize, dpi_type: i32, x: *mut u32, y: *mut u32) -> i32;
    }
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    const MDT_EFFECTIVE_DPI: i32 = 0;

    // SAFETY: plain Win32 calls with valid out-pointers
    unsafe {
        let monitor = MonitorFromPoint(Point { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut x, mut y) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) == 0 && x > 0 {
            x as f32 / 96.
        } else {
            1.
        }
    }
}

#[cfg(not(windows))]
fn primary_scale() -> f32 {
    1.
}

fn main() {
    // Same as the CLI: `auto_serial_gui COMx` locks a specific port
    let locked_port = std::env::args().nth(1);

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        app::bind_keys(cx);
        let scale = primary_scale();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(WINDOW_PX.0 / scale), px(WINDOW_PX.1 / scale)),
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
