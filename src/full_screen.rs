//! Keeping a window out of full screen, which GPUI has no option for. Without full screen, macOS gives the window no
//! full-screen button, so its green button zooms, and a tiling window manager floats it.

use gpui_kit::Window;

/// Keeps `window` out of full screen. A tiling window manager decides once, when the window is first shown, so this
/// comes before that.
pub(crate) fn disallow(window: &Window) {
    use objc2_app_kit::NSWindowCollectionBehavior as Behavior;

    if let Some(native) = native::window(window) {
        let behavior = native.collectionBehavior()
            & !(Behavior::FullScreenPrimary | Behavior::FullScreenAuxiliary);
        native.setCollectionBehavior(behavior | Behavior::FullScreenNone);
    }
}

/// Shows `window` without giving it the keyboard, which GPUI can do only as it opens one. Better shown with the
/// keyboard than left hidden, so it's given it if AppKit's window isn't found.
pub(crate) fn show_behind_focus(window: &Window) {
    match native::window(window) {
        Some(native) => native.orderFront(None),
        None => window.activate_window(),
    }
}

mod native {
    use gpui_kit::Window;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSView, NSWindow};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// The window AppKit has for `window`, or none for a test's. GPUI gives the address of its view, which only
    /// unsafe code can follow, so this looks for the window of the app's holding a view at that address.
    pub(super) fn window(window: &Window) -> Option<Retained<NSWindow>> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        let view = handle.ns_view.as_ptr().cast_const().cast::<NSView>();
        let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
        app.windows().iter().find(|native| {
            native.contentView().is_some_and(|content| {
                content
                    .subviews()
                    .iter()
                    .any(|child| std::ptr::eq(Retained::as_ptr(&child), view))
            })
        })
    }
}
