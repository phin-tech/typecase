//! Choosing a date, on a calendar or by typing shorthand such as `fri 3pm` or `+2w`, with
//! the keyboard held here until it's done.
//!
//! The prompt is the card alone: the app puts it where it wants, usually over what it's
//! choosing a date for, and hears what was chosen as a [`DateEvent`].
//!
//! Keys: arrows move a day or a week, Page Up and Page Down a month, Return chooses what's
//! typed or shown, Escape or `ctrl-g` dismisses, and `ctrl-x` clears when there's a date to
//! clear.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_dates::{Moment, days_in_month, month_name, resolve_date};

const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
const CELL: Rems = rems(2.5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateEvent {
    Chosen(Moment),
    /// `ctrl-x`, on something that has a date to take away.
    Cleared,
    Dismissed,
}

/// A calendar with a line to type a date into.
pub struct DatePrompt {
    title: String,
    now: Moment,
    /// Where the calendar is, which what's typed is worked out from.
    base: Moment,
    input: String,
    clearable: bool,
    focus: FocusHandle,
    /// Gives focus back once it's dropped.
    _held: Subscription,
}

impl EventEmitter<DateEvent> for DatePrompt {}

impl DatePrompt {
    /// Focuses the prompt. It starts on `start`; `now` is what typed shorthand counts
    /// from and the day it marks as today. `clearable` offers `ctrl-x`.
    pub fn new(
        title: &str,
        now: Moment,
        start: Moment,
        clearable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let held = crate::overlay::hold_focus(&focus, window, cx);
        Self {
            title: title.to_string(),
            now,
            base: start,
            input: String::new(),
            clearable,
            focus,
            _held: held,
        }
    }

    /// The date as things stand, or `None` while what's typed isn't one.
    fn resolved(&self) -> Option<Moment> {
        resolve_date(&self.input, self.now, self.base)
    }

    /// Moves around the calendar from wherever the input had got to.
    fn travel(&mut self, step: impl FnOnce(Moment) -> Moment) {
        let moved = step(self.resolved().unwrap_or(self.base));
        if (0..=9999).contains(&moved.year) {
            self.base = moved;
            self.input.clear();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let control = keystroke.modifiers.control;
        match keystroke.key.as_str() {
            "escape" => cx.emit(DateEvent::Dismissed),
            "g" if control => cx.emit(DateEvent::Dismissed),
            "enter" => {
                if let Some(date) = self.resolved() {
                    cx.emit(DateEvent::Chosen(date));
                }
            }
            "x" if control && self.clearable => cx.emit(DateEvent::Cleared),
            "left" => self.travel(|date| date.add_days(-1)),
            "right" => self.travel(|date| date.add_days(1)),
            "up" => self.travel(|date| date.add_days(-7)),
            "down" => self.travel(|date| date.add_days(7)),
            "pageup" => self.travel(|date| date.add_months(-1)),
            "pagedown" => self.travel(|date| date.add_months(1)),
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

    fn month_rows(&self, shown: Moment, cx: &mut Context<Self>) -> Vec<Div> {
        let today = self.now.date();
        let first = Moment { day: 1, ..shown }.date();
        let blanks = first.weekday();
        let days = days_in_month(first.year, first.month);
        // Blanks fill out the last week too, so every day stays under its name.
        let total = (blanks + days + 6) / 7 * 7;
        let selected = cx.theme().selection;
        let border = cx.theme().border;
        let cells = (0..total).map(|cell| {
            let day = cell - blanks + 1;
            let date = first.add_days(day - 1);
            let shown_day = (1..=days).contains(&day);
            div()
                .id(("day", cell as usize))
                .w(CELL)
                .h(rems(1.7))
                .flex()
                .items_center()
                .justify_center()
                .rounded_sm()
                .when(shown_day && date == shown.date(), |this| this.bg(selected))
                .when(shown_day && date == today, |this| {
                    this.border_1().border_color(border)
                })
                .when(shown_day, |this| {
                    this.cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DateEvent::Chosen(date));
                        }))
                        .child(day.to_string())
                })
        });
        let mut rows = Vec::new();
        let mut cells = cells.peekable();
        while cells.peek().is_some() {
            rows.push(div().flex().children(cells.by_ref().take(7)));
        }
        rows
    }
}

impl Render for DatePrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let resolved = self.resolved();
        let shown = resolved.unwrap_or(self.base);
        let answer = resolved.map_or_else(
            || "not a date yet".to_string(),
            |date| {
                let name = WEEKDAYS[date.weekday() as usize];
                format!("{name} {}", date.to_string().replace('T', " "))
            },
        );
        let hint = if self.clearable {
            "arrows move  enter set  ctrl-x clear"
        } else {
            "arrows move  enter set"
        };
        let rows = self.month_rows(shown, cx);
        let header = WEEKDAYS.iter().map(|name| {
            div()
                .w(CELL)
                .flex()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(*name)
        });

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .w(crate::overlay::fitting(rems(27.), window))
            .flex()
            .flex_col()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.title.clone()),
                    )
                    .child(self.input.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .py_2()
                    .child(format!("{} {}", month_name(shown.month), shown.year))
                    .child(div().flex().children(header))
                    .children(rows),
            )
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .when(resolved.is_none(), |this| {
                        this.text_color(cx.theme().danger)
                    })
                    .child(answer),
            )
            .child(
                div()
                    .px_3()
                    .pb_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(hint),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, TestAppContext, VisualTestContext};
    use typecase_dates::Moment;

    use super::{DateEvent, DatePrompt};

    /// A Saturday afternoon.
    const NOW: &str = "2026-10-31T14:05";

    fn moment(value: &str) -> Moment {
        Moment::parse(value).unwrap()
    }

    /// A focused prompt starting on `start`, and everything it says.
    fn prompt<'a>(
        cx: &'a mut TestAppContext,
        start: &str,
        clearable: bool,
    ) -> (Rc<RefCell<Vec<DateEvent>>>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let start = moment(start);
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let prompt =
                cx.new(|cx| DatePrompt::new("due date", moment(NOW), start, clearable, window, cx));
            cx.subscribe(&prompt, move |_, _, event: &DateEvent, _| {
                heard.borrow_mut().push(*event);
            })
            .detach();
            Root::new(prompt, window, cx)
        });
        (said, cx)
    }

    #[gpui_kit::test]
    fn typed_shorthand_is_chosen_with_return(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, "2026-10-31", false);
        cx.simulate_keystrokes("f r i space 3 p m enter");
        assert_eq!(
            *said.borrow(),
            [DateEvent::Chosen(moment("2026-11-06T15:00"))]
        );
    }

    #[gpui_kit::test]
    fn arrows_move_from_where_it_started(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, "2026-12-25", false);
        cx.simulate_keystrokes("right down pagedown enter");
        assert_eq!(*said.borrow(), [DateEvent::Chosen(moment("2027-02-02"))]);
    }

    #[gpui_kit::test]
    fn what_isnt_a_date_yet_is_held_until_it_is(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, "2026-10-31", false);
        cx.simulate_keystrokes("i n space t w o enter");
        assert!(said.borrow().is_empty());
        cx.simulate_keystrokes("space w e e k s enter");
        assert_eq!(*said.borrow(), [DateEvent::Chosen(moment("2026-11-14"))]);
    }

    #[gpui_kit::test]
    fn without_a_date_to_clear_ctrl_x_does_nothing(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, "2026-10-31", false);
        cx.simulate_keystrokes("ctrl-x escape");
        assert_eq!(*said.borrow(), [DateEvent::Dismissed]);
    }

    #[gpui_kit::test]
    fn with_a_date_to_clear_ctrl_x_clears_it(cx: &mut TestAppContext) {
        let (said, cx) = prompt(cx, "2026-10-31", true);
        cx.simulate_keystrokes("ctrl-x");
        assert_eq!(*said.borrow(), [DateEvent::Cleared]);
    }
}
