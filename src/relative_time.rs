//! A time said from now, as `3 min ago` or `in 2 days`, said again as time passes.
//!
//! Saying it is [`Moment::relative_to`], from `typecase-dates`; this view only reads the clock about once a
//! minute and shows what it says.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use typecase_dates::Moment;

/// How often the time is said again. A [`Moment`] is to the minute, so it can't change sooner.
pub const EVERY: Duration = Duration::from_secs(60);

/// A time, shown as how long ago it was or how long until it is.
pub struct RelativeTime {
    at: Moment,
    clock: Rc<dyn Fn() -> Moment>,
    _ticking: Task<()>,
}

impl RelativeTime {
    /// `clock` gives the time now: `Moment::now`, with typecase-dates' `clock` feature on, or the app's own.
    pub fn new(at: Moment, clock: impl Fn() -> Moment + 'static, cx: &mut Context<Self>) -> Self {
        let ticking = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        Self {
            at,
            clock: Rc::new(clock),
            _ticking: ticking,
        }
    }

    pub fn at(&self) -> Moment {
        self.at
    }

    pub fn set(&mut self, at: Moment, cx: &mut Context<Self>) {
        self.at = at;
        cx.notify();
    }

    /// What it says now: `3 min ago`.
    pub fn text(&self) -> String {
        self.at.relative_to((self.clock)())
    }
}

impl Render for RelativeTime {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.text())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, TestAppContext};
    use typecase_dates::Moment;

    use super::{EVERY, RelativeTime};

    fn moment(value: &str) -> Moment {
        Moment::parse(value).unwrap()
    }

    #[gpui_kit::test]
    fn it_is_said_again_as_the_minutes_pass(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let now = Rc::new(Cell::new(moment("2026-10-31T14:05")));
        let clock = now.clone();
        let shown = Rc::new(RefCell::new(None));
        let kept = shown.clone();
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let time =
                cx.new(|cx| RelativeTime::new(moment("2026-10-31T14:05"), move || clock.get(), cx));
            *kept.borrow_mut() = Some(time.clone());
            Root::new(time, window, cx)
        });
        let time = shown.borrow().clone().unwrap();
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        cx.update(|_, cx| {
            cx.observe(&time, move |time, cx| {
                heard.borrow_mut().push(time.read(cx).text());
            })
            .detach();
        });
        assert_eq!(time.read_with(cx, |time, _| time.text()), "just now");

        now.set(moment("2026-10-31T14:06"));
        cx.executor().advance_clock(EVERY);
        cx.run_until_parked();
        now.set(moment("2026-10-31T14:07"));
        cx.executor().advance_clock(EVERY);
        cx.run_until_parked();
        assert_eq!(*said.borrow(), ["1 min ago", "2 min ago"]);
    }
}
