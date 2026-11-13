//! Typecase's parts with made-up data, to show them: a dashboard of charts. `just demo` opens it.

mod dashboard;
mod fleet;

use gpui_kit::*;

pub use dashboard::Dashboard;

/// Sets up the kit and Typecase's themes and opens the dashboard.
pub fn open(cx: &mut App) {
    init(cx);
    typecase::theme::init(cx);
    let bounds = Bounds::centered(None, size(px(1000.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..WindowOptions::default()
    };
    open_window(options, cx, |_, cx| cx.new(|_| Dashboard::new()))
        .expect("the demo's window opens");
}
