//! Toasts: a few words about what just happened, such as `Archived 3`, with a button to take it back.
//!
//! A toast is gpui-kit's notification, set up one way: in the bottom-right corner, stacked with
//! any others, gone after [`SHOWN_FOR`] unless the pointer is over the stack, which holds them
//! until it leaves. An action, such as Undo, runs when it's clicked and closes the toast; unlike
//! gpui-kit's own, a toast with an action still goes away by itself. An error stays until it's
//! closed, as it needs reading.
//!
//! Each toast is an alert to accessibility clients (gpui-kit's), so VoiceOver can find it, and
//! its button is labelled with what it says.
//!
//! The window must be a gpui-kit `Root`, which draws the toasts over everything else.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::{Sizable as _, WindowExt as _, button::Button};
use gpui_kit::*;

/// How long a toast stays while nothing holds it: gpui-kit's, after it has slid in.
pub const SHOWN_FOR: Duration = Duration::from_secs(5);

/// What every toast's id is made from, so a key replaces an earlier toast with the same key.
struct Keyed;

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// A short message, and maybe a button. Build it, then [`Toast::show`] it in a window.
#[must_use = "a toast does nothing until it's shown"]
pub struct Toast {
    message: SharedString,
    action: Option<(SharedString, Run)>,
    key: Option<SharedString>,
    error: bool,
    stays: bool,
    corner: Anchor,
}

impl Toast {
    /// Say what happened in a few words, as Microfiche's notices do: `Archived 3`,
    /// `Moved to Done`, `Copied the link`. No full stop.
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
            action: None,
            key: None,
            error: false,
            stays: false,
            corner: Anchor::BottomRight,
        }
    }

    /// Something that didn't work, such as `Couldn't archive: the file is read-only`. It's
    /// marked as an error and stays until it's closed.
    pub fn error(message: impl Into<SharedString>) -> Self {
        Self {
            error: true,
            stays: true,
            ..Self::new(message)
        }
    }

    /// A button after the message. Clicking it runs `run` and closes the toast.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(run)));
        self
    }

    /// An Undo button: `action("Undo", run)`.
    pub fn undo(self, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.action("Undo", run)
    }

    /// Showing another toast with the same key replaces this one, so archiving twice says
    /// `Archived 2` once rather than stacking. [`dismiss`] closes it by its key.
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Keeps it until it's closed or its button is clicked.
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    /// Another corner, or the middle of an edge; bottom-right unless told.
    pub fn corner(mut self, corner: Anchor) -> Self {
        self.corner = corner;
        self
    }

    /// gpui-kit's notification for it, for an app that wants to change more.
    pub fn notification(self) -> Notification {
        let mut note = Notification::new()
            .message(self.message)
            .placement(self.corner);
        if let Some(key) = self.key {
            note = note.id1::<Keyed>(ElementId::Name(key));
        }
        if self.error {
            note = note.with_type(NotificationType::Error);
        }
        if let Some((label, run)) = self.action {
            note = note.action(move |_, _, cx| {
                let run = run.clone();
                Button::new("toast-action")
                    .debug_selector(|| "toast-action".into())
                    .label(label.clone())
                    .accessibility_label(label.clone())
                    .outline()
                    .small()
                    .on_click(cx.listener(move |note, _, window, cx| {
                        cx.stop_propagation();
                        run(window, cx);
                        note.dismiss(window, cx);
                    }))
            });
        }
        // After `action`, which gpui-kit has turn auto-hiding off.
        note.autohide(!self.stays)
    }

    pub fn show(self, window: &mut Window, cx: &mut App) {
        window.push_notification(self.notification(), cx);
    }
}

/// Closes the toast shown with `key`, if it's still there.
pub fn dismiss(key: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.remove_notification1::<Keyed>(ElementId::Name(key.into()), cx);
}

/// Closes every toast in the window.
pub fn dismiss_all(window: &mut Window, cx: &mut App) {
    window.clear_notifications(cx);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::base::Root;
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::TestQueryExt as _;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Modifiers, Render, Role, Styled as _,
        TestAppContext, VisualTestContext, Window, div, point, px, size,
    };

    use super::{SHOWN_FOR, Toast, dismiss};

    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    fn window(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(gpui_kit::init);
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            Root::new(cx.new(|_| Blank), window, cx)
        });
        cx.simulate_resize(size(px(900.), px(600.)));
        cx.update(|window, _| window.activate_window());
        cx
    }

    fn show(toast: Toast, cx: &mut VisualTestContext) {
        cx.update(|window, cx| toast.show(window, cx));
        cx.run_until_parked();
    }

    /// Lets `time` pass, a frame at a time.
    fn wait(time: Duration, cx: &mut VisualTestContext) {
        cx.background_executor.advance_clock(time);
        cx.run_until_parked();
    }

    /// The toasts still in the window, those on their way out included.
    fn count(cx: &mut VisualTestContext) -> usize {
        cx.update(|window, cx| window.notifications(cx).len())
    }

    /// Long enough to slide in, stay, slide out and be gone.
    const LIFE: Duration = Duration::from_millis(400 + 5_000 + 200 + 200);

    #[gpui_kit::test]
    fn a_toast_goes_by_itself(cx: &mut TestAppContext) {
        let cx = window(cx);
        show(Toast::new("Archived 3"), cx);
        assert_eq!(count(cx), 1);
        wait(SHOWN_FOR / 2, cx);
        assert_eq!(count(cx), 1, "still there half way");
        wait(LIFE, cx);
        assert_eq!(count(cx), 0);
    }

    #[gpui_kit::test]
    fn undo_runs_once_and_closes_the_toast(cx: &mut TestAppContext) {
        let cx = window(cx);
        let undone = Rc::new(Cell::new(0));
        let heard = undone.clone();
        show(
            Toast::new("Archived 3").undo(move |_, _| heard.set(heard.get() + 1)),
            cx,
        );
        wait(Duration::from_millis(500), cx);
        let button = cx.debug_bounds("toast-action").expect("the Undo button");
        cx.simulate_click(button.center(), Modifiers::none());
        assert_eq!(undone.get(), 1);
        wait(Duration::from_millis(400), cx);
        assert_eq!(count(cx), 0);
    }

    #[gpui_kit::test]
    fn a_toast_with_an_action_still_goes_by_itself(cx: &mut TestAppContext) {
        let cx = window(cx);
        show(Toast::new("Archived 3").undo(|_, _| {}), cx);
        wait(LIFE, cx);
        assert_eq!(count(cx), 0);
    }

    #[gpui_kit::test]
    fn the_pointer_over_the_toasts_holds_them(cx: &mut TestAppContext) {
        let cx = window(cx);
        show(Toast::new("Archived 3").undo(|_, _| {}), cx);
        wait(Duration::from_millis(500), cx);
        let button = cx.debug_bounds("toast-action").expect("the Undo button");
        cx.simulate_mouse_move(button.center(), None, Modifiers::none());
        wait(LIFE * 2, cx);
        assert_eq!(count(cx), 1, "held while the pointer is over it");
        cx.simulate_mouse_move(point(px(10.), px(10.)), None, Modifiers::none());
        wait(LIFE, cx);
        assert_eq!(count(cx), 0, "gone once it's left");
    }

    #[gpui_kit::test]
    fn an_error_stays_until_its_closed(cx: &mut TestAppContext) {
        let cx = window(cx);
        show(Toast::error("Couldn't archive").key("archive"), cx);
        wait(LIFE * 2, cx);
        assert_eq!(count(cx), 1);
        cx.update(|window, cx| dismiss("archive", window, cx));
        wait(Duration::from_millis(400), cx);
        assert_eq!(count(cx), 0);
    }

    #[gpui_kit::test]
    fn the_same_key_replaces_the_toast(cx: &mut TestAppContext) {
        let cx = window(cx);
        show(Toast::new("Archived 1").key("archive"), cx);
        show(Toast::new("Archived 2").key("archive"), cx);
        show(Toast::new("Copied the link"), cx);
        assert_eq!(count(cx), 2);
    }

    #[gpui_kit::test]
    fn voiceover_finds_an_alert_and_a_labelled_button(cx: &mut TestAppContext) {
        let cx = window(cx);
        show(Toast::new("Archived 3").undo(|_, _| {}), cx);
        wait(Duration::from_millis(500), cx);
        cx.update(|window, _| {
            assert_eq!(window.find_all_by_role(Role::Alert).len(), 1);
            assert!(window.try_find_by_label("Undo").is_some());
        });
    }
}
