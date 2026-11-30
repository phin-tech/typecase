//! Choosing how often something repeats, from the common choices or by typing an interval such as `2w` or
//! `every 3 months`, with the keyboard held here until it's done.
//!
//! The prompt is the card alone, as the Date prompt is: the app puts it where it wants and hears what was chosen as
//! a [`RepeatEvent`]. An interval is what `typecase-dates` reads with `is_interval` and moves a date on by with
//! `Moment::after`: `1d`, `2w`, `1m`, `1y`.
//!
//! Keys: ↑ and ↓ move through the choices, Return chooses what's typed or highlighted, Escape or `ctrl-g`
//! dismisses, and `ctrl-x` clears when there's a Repeat to clear.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_dates::{Moment, interval_name, read_interval};

/// The intervals offered, in order.
pub const CHOICES: [&str; 6] = ["1d", "1w", "2w", "1m", "3m", "1y"];

/// How many of the dates it would land on are shown.
const LANDINGS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepeatEvent {
    /// An interval, written as `is_interval` reads it: `2w`.
    Chosen(String),
    /// `ctrl-x`, on something that repeats.
    Cleared,
    Dismissed,
}

/// A list of intervals with a line to type one into, and the dates it would land on.
pub struct RepeatPrompt {
    title: String,
    start: Moment,
    input: String,
    highlighted: usize,
    clearable: bool,
    focus: FocusHandle,
    /// Gives focus back once it's dropped.
    _held: Subscription,
}

impl EventEmitter<RepeatEvent> for RepeatPrompt {}

impl RepeatPrompt {
    /// Focuses the prompt. `start` is the date the Repeat counts from, such as a Task's due date; `current` is its
    /// Repeat now, if it has one, which is highlighted and can be cleared with `ctrl-x`.
    pub fn new(
        title: &str,
        start: Moment,
        current: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let held = crate::overlay::hold_focus(&focus, window, cx);
        let listed = current.and_then(|current| CHOICES.iter().position(|c| *c == current));
        Self {
            title: title.to_string(),
            start,
            input: match (current, listed) {
                (Some(current), None) => current.to_string(),
                _ => String::new(),
            },
            highlighted: listed.unwrap_or(0),
            clearable: current.is_some(),
            focus,
            _held: held,
        }
    }

    /// The interval as things stand: what's typed, or with nothing typed, the highlighted choice. `None` while
    /// what's typed isn't one.
    pub fn interval(&self) -> Option<String> {
        if self.input.trim().is_empty() {
            Some(CHOICES[self.highlighted].to_string())
        } else {
            read_interval(&self.input)
        }
    }

    /// Moves the highlight, and puts aside what's typed so the highlight is what's chosen.
    fn travel(&mut self, by: isize) {
        let from = match self.interval() {
            Some(interval) if !self.input.is_empty() => CHOICES
                .iter()
                .position(|c| *c == interval)
                .unwrap_or(self.highlighted),
            _ => self.highlighted,
        };
        self.highlighted = from.saturating_add_signed(by).min(CHOICES.len() - 1);
        self.input.clear();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let control = keystroke.modifiers.control;
        match keystroke.key.as_str() {
            "escape" => cx.emit(RepeatEvent::Dismissed),
            "g" if control => cx.emit(RepeatEvent::Dismissed),
            "enter" => {
                if let Some(interval) = self.interval() {
                    cx.emit(RepeatEvent::Chosen(interval));
                }
            }
            "x" if control && self.clearable => cx.emit(RepeatEvent::Cleared),
            "up" => self.travel(-1),
            "down" => self.travel(1),
            "backspace" => {
                self.input.pop();
            }
            _ => {
                if let Some(text) = &keystroke.key_char
                    && !control
                    && !keystroke.modifiers.platform
                {
                    self.input.push_str(text);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for RepeatPrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let interval = self.interval();
        let theme = cx.theme();
        let (selection, muted, border, danger) = (
            theme.selection,
            theme.muted_foreground,
            theme.border,
            theme.danger,
        );
        let rows = CHOICES.into_iter().enumerate().map(|(index, choice)| {
            let chosen = interval.as_deref() == Some(choice);
            div()
                .id(("repeat", index))
                .flex()
                .justify_between()
                .px_3()
                .py_0p5()
                .cursor_pointer()
                .when(chosen, |this| this.bg(selection))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(RepeatEvent::Chosen(choice.to_string()));
                }))
                .child(interval_name(choice).unwrap_or_default())
                .child(div().text_color(muted).child(choice))
        });
        let landings = match &interval {
            Some(interval) => {
                let dates: Vec<String> = self
                    .start
                    .repeats(interval)
                    .take(LANDINGS)
                    .map(Moment::short)
                    .collect();
                format!(
                    "{}: {}",
                    interval_name(interval).unwrap_or_default(),
                    dates.join(", ")
                )
            }
            None => "not a repeat yet".to_string(),
        };
        let hint = if self.clearable {
            "arrows move  enter set  ctrl-x clear"
        } else {
            "arrows move  enter set"
        };

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .w(crate::overlay::fitting(rems(350. / 13.), window))
            .flex()
            .flex_col()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(border)
            .rounded_md()
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(border)
                    .child(div().text_color(muted).child(self.title.clone()))
                    .child(self.input.clone()),
            )
            .child(div().flex().flex_col().py_1().children(rows))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(border)
                    .when(interval.is_none(), |this| this.text_color(danger))
                    .child(landings),
            )
            .child(div().px_3().pb_2().text_color(muted).child(hint))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, TestAppContext, VisualTestContext};
    use typecase_dates::Moment;

    use super::{RepeatEvent, RepeatPrompt};

    /// A focused prompt counting from a Saturday, and everything it says.
    fn prompt<'a>(
        cx: &'a mut TestAppContext,
        current: Option<&'static str>,
    ) -> (Rc<RefCell<Vec<RepeatEvent>>>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let start = Moment::parse("2026-10-31").unwrap();
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let prompt = cx.new(|cx| RepeatPrompt::new("repeat", start, current, window, cx));
            cx.subscribe(&prompt, move |_, _, event: &RepeatEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
            Root::new(prompt, window, cx)
        });
        (said, cx)
    }

    fn chosen(interval: &str) -> RepeatEvent {
        RepeatEvent::Chosen(interval.to_string())
    }

    #[gpui_kit::test]
    fn return_chooses_the_highlighted_choice(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, None);
        cx.simulate_keystrokes("enter down down enter up up up enter");
        assert_eq!(*said.borrow(), [chosen("1d"), chosen("2w"), chosen("1d")]);
    }

    #[gpui_kit::test]
    fn a_typed_interval_is_read_however_its_written(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, None);
        cx.simulate_keystrokes("1 0 d enter");
        cx.simulate_keystrokes(
            "backspace backspace backspace e v e r y space o t h e r space w e e k enter",
        );
        assert_eq!(*said.borrow(), [chosen("10d"), chosen("2w")]);
    }

    #[gpui_kit::test]
    fn what_isnt_an_interval_yet_is_held_until_it_is(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, None);
        cx.simulate_keystrokes("2 enter");
        assert!(said.borrow().is_empty());
        cx.simulate_keystrokes("m enter");
        assert_eq!(*said.borrow(), [chosen("2m")]);
    }

    #[gpui_kit::test]
    fn arrows_go_on_from_what_was_typed(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, None);
        cx.simulate_keystrokes("m o n t h l y down enter");
        assert_eq!(*said.borrow(), [chosen("3m")]);
    }

    #[gpui_kit::test]
    fn the_current_repeat_is_highlighted_and_can_be_cleared(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, Some("1m"));
        cx.simulate_keystrokes("enter ctrl-x");
        assert_eq!(*said.borrow(), [chosen("1m"), RepeatEvent::Cleared]);
    }

    #[gpui_kit::test]
    fn a_current_repeat_not_on_the_list_is_typed_out(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, Some("5d"));
        cx.simulate_keystrokes("enter");
        assert_eq!(*said.borrow(), [chosen("5d")]);
    }

    #[gpui_kit::test]
    fn without_a_repeat_to_clear_ctrl_x_does_nothing(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, None);
        cx.simulate_keystrokes("ctrl-x ctrl-g");
        assert_eq!(*said.borrow(), [RepeatEvent::Dismissed]);
    }
}
