//! A place over the window for a part that holds the keyboard while it's open: the command palette, the help
//! sheet, a date or repeat prompt, the quick-add line, the theme picker. It's gpui-kit's [`Dialog`], set up so the
//! part keeps its own keys.
//!
//! The app shows it while the part is open and leaves it out when it isn't, so it's never open or closed by
//! itself. A click outside the part says so through [`Overlay::on_dismiss`]. Escape and Return are the part's: the
//! dialog's own bindings for them are off, so Return runs the palette's command and doesn't close anything, and
//! Escape says the part's own `Dismissed`. Have that and `on_dismiss` do the same thing.
//!
//! Tab and Shift-Tab stay inside the part while it's open. Each part takes focus as it's made, and when the app drops
//! it, focus goes back to what had it before, unless the app has put focus somewhere else by then.
//!
//! ```ignore
//! .when_some(self.palette.clone(), |this, palette| {
//!     this.child(overlay(palette).on_dismiss(cx.listener(|this, _, window, cx| this.close_palette(window, cx))))
//! })
//! ```

use std::rc::Rc;

use gpui_kit::base::Dialog;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Focuses `focus`, a part's own, and gives focus back to what had it before once the part is dropped, if focus is
/// still on the part or nowhere then. The part keeps the subscription for as long as it lives.
pub(crate) fn hold_focus<T: 'static>(
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Subscription {
    let before = window.focused(cx).filter(|before| before != focus);
    focus.focus(window, cx);
    let own = focus.clone();
    cx.on_release_in(window, move |_, window, cx| {
        let Some(before) = before else { return };
        let still_here = match window.focused(cx) {
            None => true,
            Some(focused) => focused == own || own.contains_focused(window, cx),
        };
        if still_here {
            before.focus(window, cx);
        }
    })
}

/// How far down the window a part sits unless the app says otherwise, as a ⌘K card does: about 80px at the apps'
/// 13px text, further at a larger one.
const TOP: Rems = rems(6.);

/// The room left on each side of a part in a window too narrow for it.
const MARGIN: Rems = rems(0.75);

/// `width`, or what the window has room for if that's less, for a part that sits over it. It's measured from the
/// window, so it holds wherever the app puts the part, and what's in the part can't widen it.
pub(crate) fn fitting(width: Rems, window: &Window) -> Pixels {
    let rem = window.rem_size();
    let room = window.viewport_size().width - MARGIN.to_pixels(rem) * 2.;
    width.to_pixels(rem).min(room).max(px(0.))
}

type Dismiss = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Where the part sits in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Top(DefiniteLength),
    Center,
}

/// `content` over the window, near the top. See the [module](self).
pub fn overlay(content: impl IntoElement) -> Overlay {
    Overlay {
        content: content.into_any_element(),
        place: Place::Top(TOP.into()),
        on_dismiss: None,
    }
}

/// A part over the window, made by [`overlay`].
#[derive(IntoElement)]
pub struct Overlay {
    content: AnyElement,
    place: Place,
    on_dismiss: Option<Dismiss>,
}

impl Overlay {
    /// Sits `offset` from the top of the window, centred across it: `rems(6.)` unless this says otherwise. Give it in
    /// rems, so it follows the app's text size.
    pub fn top(mut self, offset: impl Into<DefiniteLength>) -> Self {
        self.place = Place::Top(offset.into());
        self
    }

    /// Sits in the middle of the window, as a dialog does.
    pub fn center(mut self) -> Self {
        self.place = Place::Center;
        self
    }

    /// What to do when there's a click outside the part. Without it, such a click does nothing, though it still
    /// doesn't reach what's under the overlay.
    pub fn on_dismiss(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Overlay {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_dismiss = self.on_dismiss;
        Dialog::new(cx)
            // Off, the dialog has no key context, so its Escape and Return bindings never take the part's keys.
            .close_on_escape(false)
            .backdrop(div().size_full())
            .on_close(move |event, window, cx| {
                if let Some(on_dismiss) = &on_dismiss {
                    on_dismiss(event, window, cx);
                }
            })
            .map(|dialog| match self.place {
                Place::Top(offset) => dialog.items_start().pt(offset),
                Place::Center => dialog,
            })
            // A click on the part is the part's, not the backdrop's behind it.
            .child(div().occlude().child(self.content))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, Modifiers, ParentElement as _, Render,
        Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
    };

    use super::overlay;
    use crate::palette::{Command, CommandPalette, PaletteEvent};

    /// An app with a palette open in an overlay, counting the clicks outside it.
    struct Host {
        palette: Entity<CommandPalette>,
        dismissed: Rc<Cell<usize>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let dismissed = self.dismissed.clone();
            div().size_full().child("the editor").child(
                overlay(self.palette.clone())
                    .on_dismiss(move |_, _, _| dismissed.set(dismissed.get() + 1)),
            )
        }
    }

    type Said = Rc<RefCell<Vec<PaletteEvent>>>;

    fn commands() -> Vec<Command> {
        vec![
            Command::new("save", "file.save"),
            Command::new("open", "file.open"),
            Command::new("quit", "app.quit"),
            Command::new("headings", "headings"),
            Command::new("Introduction", "heading.intro").depth(1),
        ]
    }

    /// A window with an open palette over it, what the palette says, and how many clicks outside it there were.
    fn open(cx: &mut TestAppContext) -> (Said, Rc<Cell<usize>>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said: Said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let dismissed = Rc::new(Cell::new(0));
        let counted = dismissed.clone();
        let (_, cx) = cx.add_window_view(move |window, cx: &mut Context<Root>| {
            let palette = cx.new(|cx| CommandPalette::new("run", commands(), window, cx));
            cx.subscribe(&palette, move |_, _, event: &PaletteEvent, _| {
                if !matches!(event, PaletteEvent::Moved(_)) {
                    heard.borrow_mut().push(event.clone());
                }
            })
            .detach();
            let host = cx.new(|_| Host {
                palette,
                dismissed: counted,
            });
            Root::new(host, window, cx)
        });
        cx.run_until_parked();
        (said, dismissed, cx)
    }

    #[gpui_kit::test]
    fn return_runs_the_command_and_closes_nothing(cx: &mut TestAppContext) {
        let (said, dismissed, cx) = open(cx);
        cx.simulate_keystrokes("o p e n enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run("file.open".into())]);
        assert_eq!(dismissed.get(), 0);
    }

    #[gpui_kit::test]
    fn escape_is_the_parts_own(cx: &mut TestAppContext) {
        let (said, dismissed, cx) = open(cx);
        cx.simulate_keystrokes("escape");
        assert_eq!(*said.borrow(), [PaletteEvent::Dismissed]);
        assert_eq!(dismissed.get(), 0);
    }

    #[gpui_kit::test]
    fn tab_still_goes_into_nested_commands(cx: &mut TestAppContext) {
        let (said, _, cx) = open(cx);
        cx.simulate_keystrokes("h e a d tab enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run("heading.intro".into())]);
    }

    #[gpui_kit::test]
    fn a_click_outside_dismisses(cx: &mut TestAppContext) {
        let (said, dismissed, cx) = open(cx);
        cx.simulate_click(point(px(5.), px(5.)), Modifiers::none());
        assert_eq!(dismissed.get(), 1);
        assert!(said.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn a_click_on_the_part_is_the_parts(cx: &mut TestAppContext) {
        let (said, dismissed, cx) = open(cx);
        let row = cx.debug_bounds("palette-row-2").expect("quit is shown");
        assert!(row.top() >= px(80.), "near the top, not at it");
        cx.simulate_click(row.center(), Modifiers::none());
        assert_eq!(*said.borrow(), [PaletteEvent::Run("app.quit".into())]);
        assert_eq!(dismissed.get(), 0);
    }

    /// An app with its editor focused, which opens a palette and drops it when it's dismissed, focusing `other` then
    /// if `move_focus` says to.
    struct Editor {
        editor: gpui_kit::FocusHandle,
        other: gpui_kit::FocusHandle,
        palette: Option<Entity<CommandPalette>>,
        move_focus: bool,
    }

    impl Editor {
        fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let palette = cx.new(|cx| CommandPalette::new("run", commands(), window, cx));
            cx.subscribe_in(
                &palette,
                window,
                |this, _, event: &PaletteEvent, window, cx| {
                    if matches!(event, PaletteEvent::Dismissed) {
                        this.palette = None;
                        if this.move_focus {
                            this.other.focus(window, cx);
                        }
                        cx.notify();
                    }
                },
            )
            .detach();
            self.palette = Some(palette);
            cx.notify();
        }
    }

    impl Render for Editor {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::InteractiveElement as _;
            use gpui_kit::prelude::FluentBuilder as _;
            div()
                .size_full()
                .child(div().track_focus(&self.editor).child("the editor"))
                .child(div().track_focus(&self.other).child("the list"))
                .when_some(self.palette.clone(), |this, palette| {
                    this.child(overlay(palette))
                })
        }
    }

    /// The editor focused with a palette open over it, after `escape`.
    fn dismissed(
        move_focus: bool,
        cx: &mut TestAppContext,
    ) -> (Entity<Editor>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let made = Rc::new(RefCell::new(None));
        let kept = made.clone();
        let (_, cx) = cx.add_window_view(move |window, cx: &mut Context<Root>| {
            let editor = cx.new(|cx| Editor {
                editor: cx.focus_handle(),
                other: cx.focus_handle(),
                palette: None,
                move_focus,
            });
            *kept.borrow_mut() = Some(editor.clone());
            Root::new(editor, window, cx)
        });
        let editor = made.borrow_mut().take().unwrap();
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.editor.focus(window, cx);
                editor.open_palette(window, cx);
            });
        });
        cx.run_until_parked();
        let palette_focused = cx.update(|window, cx| {
            !editor.read(cx).editor.is_focused(window) && editor.read(cx).palette.is_some()
        });
        assert!(palette_focused, "the palette took focus");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        (editor, cx)
    }

    #[gpui_kit::test]
    fn a_dropped_part_gives_focus_back(cx: &mut TestAppContext) {
        let (editor, cx) = dismissed(false, cx);
        let back = cx.update(|window, cx| editor.read(cx).editor.is_focused(window));
        assert!(back, "the editor has focus again");
    }

    #[gpui_kit::test]
    fn a_dropped_part_leaves_focus_where_the_app_put_it(cx: &mut TestAppContext) {
        let (editor, cx) = dismissed(true, cx);
        let other = cx.update(|window, cx| editor.read(cx).other.is_focused(window));
        assert!(other, "the app's choice stands");
    }
}
