//! A place over the window for a part that holds the keyboard while it's open: the command palette, the help
//! sheet, a date or repeat prompt, the quick-add line, the theme picker. It's gpui-kit's [`Dialog`], set up so the
//! part keeps its own keys.
//!
//! The app shows it while the part is open and leaves it out when it isn't, so it's never open or closed by
//! itself. A click outside the part says so through [`Overlay::on_dismiss`]. Escape and Return are the part's: the
//! dialog's own bindings for them are off, so Return runs the palette's command and doesn't close anything, and
//! Escape says the part's own `Dismissed`. Have that and `on_dismiss` do the same thing.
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

/// How far down the window a part sits unless the app says otherwise, as a ⌘K card does.
const TOP: Pixels = px(80.);

type Dismiss = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Where the part sits in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Top(Pixels),
    Center,
}

/// `content` over the window, near the top. See the [module](self).
pub fn overlay(content: impl IntoElement) -> Overlay {
    Overlay {
        content: content.into_any_element(),
        place: Place::Top(TOP),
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
    /// Sits `offset` from the top of the window, centred across it. 80px unless this says otherwise.
    pub fn top(mut self, offset: Pixels) -> Self {
        self.place = Place::Top(offset);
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
}
