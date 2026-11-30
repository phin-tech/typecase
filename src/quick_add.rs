//! A line to add something by typing it all at once, as `Pay rent fri 3pm +home due:+2w`, showing under it what
//! it understood as it's typed: the date, the dates under keys, and the filters, such as tags.
//!
//! Reading the line is `typecase_query::capture`, which has no UI dependency, so a command line or an app's own
//! box can read text the same way. The line is the card alone: the app places it and hears a [`QuickAddEvent`].
//!
//! Keys: Return adds what's typed, if it has a title, and empties the line; Escape or `ctrl-g` dismisses. The line is
//! gpui-kit's `Input`, so it has a caret, selection, paste, undo and composed characters.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_dates::Moment;

pub use typecase_query::capture::Capture;
use typecase_query::{Filter, Kind};

/// The key context around the line, whose bindings win over the input's own.
const CONTEXT: &str = "QuickAdd";

actions!(quick_add, [Dismiss]);

/// Whether the line's keys are bound, since they're bound once for the app.
struct Bound;

impl Global for Bound {}

/// Binds Escape and `ctrl-g` over the input's, which takes Escape itself.
fn bind_keys(cx: &mut App) {
    if !cx.has_global::<Bound>() {
        cx.set_global(Bound);
        let within = format!("{CONTEXT} > Input");
        cx.bind_keys([
            KeyBinding::new("escape", Dismiss, Some(&within)),
            KeyBinding::new("ctrl-g", Dismiss, Some(&within)),
        ]);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickAddEvent {
    /// Return, with what the line says.
    Added(Capture),
    Dismissed,
}

/// A line to type something to add into.
pub struct QuickAdd {
    kinds: Vec<Kind>,
    date_keys: Vec<String>,
    now: Moment,
    input: Entity<InputState>,
    /// Draws the reading again as it's typed, and adds on Return.
    _typed: Subscription,
    /// Gives focus back once it's dropped.
    _held: Subscription,
}

impl EventEmitter<QuickAddEvent> for QuickAdd {}

impl QuickAdd {
    /// Focuses the line. `kinds` are the filters it reads, as a filter bar's are, and those whose keys are in
    /// `date_keys` take dates. `now` is what dates count from.
    pub fn new<S: Into<String>>(
        kinds: Vec<Kind>,
        date_keys: impl IntoIterator<Item = S>,
        now: Moment,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let placeholder = placeholder.to_string();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typed =
            cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => this.add(window, cx),
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            );
        let focus = input.read(cx).focus_handle(cx);
        let held = crate::overlay::hold_focus(&focus, window, cx);
        Self {
            kinds,
            date_keys: date_keys.into_iter().map(Into::into).collect(),
            now,
            input,
            _typed: typed,
            _held: held,
        }
    }

    /// Moves on the time dates count from, for a line left open a while.
    pub fn set_now(&mut self, now: Moment, cx: &mut Context<Self>) {
        self.now = now;
        cx.notify();
    }

    /// What's typed.
    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Puts `text` in the line, as a draft to go on with.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.to_string();
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    /// What the line says now.
    pub fn reading(&self, cx: &App) -> Capture {
        let keys: Vec<&str> = self.date_keys.iter().map(String::as_str).collect();
        Capture::read(&self.text(cx), &self.kinds, &keys, self.now)
    }

    /// A filter as it would be typed: `+home` for a kind with a sigil, `area:ops` otherwise.
    fn written(&self, filter: &Filter) -> String {
        let sigil = self
            .kinds
            .iter()
            .find(|kind| kind.key == filter.key)
            .and_then(|kind| kind.sigil);
        let value = typecase_query::quoted(&filter.value);
        match sigil {
            Some(sigil) => format!("{sigil}{value}"),
            None => format!("{}:{value}", filter.key),
        }
    }

    /// Adds what the line says, if it has a title, and empties the line.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let capture = self.reading(cx);
        if capture.title.is_empty() {
            return;
        }
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.emit(QuickAddEvent::Added(capture));
        cx.notify();
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(QuickAddEvent::Dismissed);
    }
}

impl Render for QuickAdd {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let capture = self.reading(cx);
        let theme = cx.theme();
        let (border, chip_bg, background, foreground) = (
            theme.border,
            theme.selection,
            theme.popover,
            theme.popover_foreground,
        );
        let chip = |text: String| {
            div()
                .px_1p5()
                .rounded_sm()
                .bg(chip_bg)
                .text_sm()
                .child(text)
        };
        let when = |date: Moment| format!("{} ({})", date.short(), date.relative_to(self.now));
        let mut chips: Vec<Div> = vec![];
        chips.extend(capture.date.map(|date| chip(when(date))));
        chips.extend(
            capture
                .dates
                .iter()
                .map(|(key, date)| chip(format!("{key} {}", when(*date)))),
        );
        chips.extend(
            capture
                .filters
                .iter()
                .map(|filter| chip(self.written(filter))),
        );
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::dismiss))
            // 480pt at the apps' 13px text.
            .w(crate::overlay::fitting(rems(37.), window))
            .flex()
            .flex_col()
            .bg(background)
            .text_color(foreground)
            .border_1()
            .border_color(border)
            .rounded_md()
            .shadow_lg()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .child(Input::new(&self.input).appearance(false)),
            )
            .when(!chips.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(border)
                        .children(chips),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, TestAppContext, VisualTestContext};
    use typecase_dates::Moment;
    use typecase_query::{Filter, Kind};

    use super::{QuickAdd, QuickAddEvent};

    fn moment(value: &str) -> Moment {
        Moment::parse(value).unwrap()
    }

    /// A focused line on a Saturday afternoon, and everything it says.
    fn line(cx: &mut TestAppContext) -> (Rc<RefCell<Vec<QuickAddEvent>>>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let kinds = vec![
            Kind::new("tag", "Tag").sigil('+').open(),
            Kind::new("due", "Due").open(),
        ];
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let line = cx.new(|cx| {
                QuickAdd::new(
                    kinds,
                    ["due"],
                    moment("2026-10-31T14:05"),
                    "Add a task",
                    window,
                    cx,
                )
            });
            cx.subscribe(&line, move |_, _, event: &QuickAddEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
            Root::new(line, window, cx)
        });
        (said, cx)
    }

    /// `text` as keystrokes, one a character.
    fn typed(text: &str) -> String {
        let keys: Vec<String> = text
            .chars()
            .map(|c| match c {
                ' ' => "space".to_string(),
                c => c.to_string(),
            })
            .collect();
        keys.join(" ")
    }

    #[gpui_kit::test]
    fn return_adds_what_the_line_says(cx: &mut TestAppContext) {
        let (said, cx) = line(cx);
        cx.simulate_keystrokes(&typed("pay rent fri 3pm +home due:+2w"));
        cx.simulate_keystrokes("enter");
        let said = said.borrow();
        let [QuickAddEvent::Added(capture)] = &said[..] else {
            panic!("{said:?}");
        };
        assert_eq!(capture.title, "pay rent");
        assert_eq!(capture.date, Some(moment("2026-11-06T15:00")));
        assert_eq!(capture.date_for("due"), Some(moment("2026-11-14")));
        assert_eq!(capture.filters, [Filter::new("tag", "home")]);
    }

    #[gpui_kit::test]
    fn the_caret_moves_back_to_change_what_was_typed(cx: &mut TestAppContext) {
        let (said, cx) = line(cx);
        cx.simulate_input("pay rent");
        cx.simulate_keystrokes("left left left left");
        cx.simulate_input("the ");
        cx.simulate_keystrokes("enter");
        let said = said.borrow();
        let [QuickAddEvent::Added(capture)] = &said[..] else {
            panic!("{said:?}");
        };
        assert_eq!(capture.title, "pay the rent");
    }

    #[gpui_kit::test]
    fn adding_empties_the_line_for_the_next(cx: &mut TestAppContext) {
        let (said, cx) = line(cx);
        cx.simulate_input("pay rent");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("feed cat");
        cx.simulate_keystrokes("enter");
        let titles: Vec<String> = said
            .borrow()
            .iter()
            .filter_map(|event| match event {
                QuickAddEvent::Added(capture) => Some(capture.title.clone()),
                QuickAddEvent::Dismissed => None,
            })
            .collect();
        assert_eq!(titles, ["pay rent", "feed cat"]);
    }

    #[gpui_kit::test]
    fn control_g_dismisses_as_escape_does(cx: &mut TestAppContext) {
        let (said, cx) = line(cx);
        cx.simulate_input("pay rent");
        cx.simulate_keystrokes("ctrl-g");
        assert_eq!(*said.borrow(), [QuickAddEvent::Dismissed]);
    }

    #[gpui_kit::test]
    fn without_a_title_there_is_nothing_to_add(cx: &mut TestAppContext) {
        let (said, cx) = line(cx);
        cx.simulate_keystrokes(&typed("fri +home"));
        cx.simulate_keystrokes("enter escape");
        assert_eq!(*said.borrow(), [QuickAddEvent::Dismissed]);
    }
}
