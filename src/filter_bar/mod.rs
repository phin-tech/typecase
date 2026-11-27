//! A filter bar: a text box whose filters are pills. Type `key:value` and pick from what's suggested, or choose from
//! `+ Filter`; Return turns what's left into filters and text to search for. Click a pill to change it.
//!
//! The app says what kinds of filter there are ([`Kind`]) and what each can be ([`Choice`]), and hears of every
//! change as a [`FilterBarEvent::Changed`] carrying the [`Filters`]. What they mean is the app's business.
//!
//! Keys: Return takes the highlighted suggestion or, with none, reads what's typed; Tab takes a suggestion; ↑ and ↓
//! move through them; Escape closes them, and with none open, says [`FilterBarEvent::Dismissed`] so the app can put
//! focus back where it was.

pub use typecase_query as query;

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{
    Enter, Escape, IndentInline, InlineToken, Input, InputContent, InputEvent, InputState,
    MoveDown, MoveUp, Position,
};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Theme,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub use query::{Choice, Filter, Filters, Kind, Op, Search};
use query::{Part, TEXT, Typing};

/// The most suggestions shown at once.
const SUGGESTIONS: usize = 7;

/// What a kind of filter can be, as the app says now: called with a kind's key.
pub type Choices = Rc<dyn Fn(&str, &App) -> Vec<Choice>>;

pub enum FilterBarEvent {
    /// The filters changed, from typing, a pill, the menu or Clear.
    Changed(Filters),
    /// Escape, with nothing to close: the app can put focus back where it was.
    Dismissed,
}

/// One row under the box: a pill to make, or else the rest of the word.
#[derive(Clone, Debug, PartialEq)]
struct Suggestion {
    label: String,
    token: Option<String>,
    rest: String,
}

pub struct FilterBar {
    input: Entity<InputState>,
    kinds: Vec<Kind>,
    choices: Choices,
    filters: Filters,
    /// Suggestions closed with Escape, until the next change.
    closed: bool,
    /// Whether the arrows have moved through the suggestions since the last change, so Return takes the one chosen.
    moved: bool,
    pick: usize,
    /// Why what was typed couldn't be read, until it's changed.
    error: Option<String>,
    /// The kind whose choices `+ Filter` shows, by its key, or none while it lists the kinds.
    adding: Option<String>,
    _input: Vec<Subscription>,
}

impl EventEmitter<FilterBarEvent> for FilterBar {}

impl FilterBar {
    pub fn new(
        kinds: Vec<Kind>,
        choices: impl Fn(&str, &App) -> Vec<Choice> + 'static,
        placeholder: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FilterBar {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            match event {
                InputEvent::Change => this.typed(cx),
                InputEvent::Focus | InputEvent::Blur | InputEvent::PressEnter { .. } => {}
            }
            cx.notify();
        });
        FilterBar {
            input,
            kinds,
            choices: Rc::new(choices),
            filters: Filters::default(),
            closed: false,
            moved: false,
            pick: 0,
            error: None,
            adding: None,
            _input: vec![subscription],
        }
    }

    pub fn filters(&self) -> &Filters {
        &self.filters
    }

    /// Shows `filters`, as when the app restores them; says nothing back.
    pub fn set_filters(&mut self, filters: Filters, window: &mut Window, cx: &mut Context<Self>) {
        self.filters = filters;
        self.rebuild("", window, cx);
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.focus_handle(cx).focus(window, cx);
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    fn choices(&self, key: &str, cx: &App) -> Vec<Choice> {
        (self.choices)(key, cx)
    }

    fn kind(&self, key: &str) -> Option<&Kind> {
        self.kinds.iter().find(|kind| kind.key == key)
    }

    /// What a pill says: `repo:Red Pen`, `+bug`, or text in quotes.
    fn label(&self, filter: &Filter, cx: &App) -> String {
        if filter.key == TEXT {
            return format!("\u{201c}{}\u{201d}", filter.value);
        }
        let title = self
            .choices(&filter.key, cx)
            .into_iter()
            .find(|choice| choice.value == filter.value)
            .map_or_else(|| filter.value.clone(), |choice| choice.title);
        let not = if filter.negated { "not " } else { "" };
        let kind = self.kind(&filter.key);
        if kind.is_some_and(|kind| kind.words.contains(&filter.value)) {
            return format!("{not}{title}");
        }
        let sign = filter.op.sign();
        match kind.and_then(|kind| kind.sigil) {
            Some(sigil) if filter.op == Op::Is => format!("{not}{sigil}{title}"),
            _ => format!("{not}{}:{sign}{title}", filter.key),
        }
    }

    fn change(&mut self, filters: Filters, cx: &mut Context<Self>) {
        if filters != self.filters {
            self.filters = filters;
            cx.emit(FilterBarEvent::Changed(self.filters.clone()));
        }
        cx.notify();
    }

    /// Follows what changed in the box: pills are filters as soon as they're there, and the rest waits for Return.
    fn typed(&mut self, cx: &mut Context<Self>) {
        self.pick = 0;
        self.moved = false;
        self.closed = false;
        self.error = None;
        let ids: Vec<String> = self
            .input
            .read(cx)
            .tokens()
            .iter()
            .map(|span| span.token().id().to_string())
            .collect();
        let filters = Filters::from_token_ids(ids.iter().map(String::as_str));
        self.change(filters, cx);
    }

    /// What's in the box outside its pills.
    fn plain_text(&self, cx: &App) -> String {
        let state = self.input.read(cx);
        let value = state.value().to_string();
        let mut plain = String::new();
        let mut at = 0;
        for span in state.tokens() {
            plain.push_str(&value[at..span.range().start]);
            at = span.range().end;
        }
        plain.push_str(&value[at..]);
        plain.trim().to_string()
    }

    /// Whether the word at the cursor is a bare word that could begin a kind's key, `pr` for `priority:`, rather than
    /// a value being typed after one. Return reads such a word as words to search for, unless the arrows chose a
    /// suggestion for it: someone typing `printer` means `printer`.
    fn typing_a_key(&self, cx: &App) -> bool {
        let state = self.input.read(cx);
        let value = state.value().to_string();
        let cursor = state.cursor().min(value.len());
        let tokens_end = state
            .tokens()
            .iter()
            .map(|span| span.range().end)
            .filter(|end| *end <= cursor)
            .max()
            .unwrap_or(0);
        let start = query::word_start(&value[..cursor], tokens_end);
        let word = &value[start..cursor];
        !word.is_empty() && matches!(query::typing(word, &self.kinds), Typing::Key(_))
    }

    /// Where the word at the cursor starts, and what could finish it.
    fn suggestions(&self, cx: &App) -> Option<(usize, Vec<Suggestion>)> {
        if self.closed {
            return None;
        }
        let state = self.input.read(cx);
        let value = state.value().to_string();
        let cursor = state.cursor().min(value.len());
        let tokens_end = state
            .tokens()
            .iter()
            .map(|span| span.range().end)
            .filter(|end| *end <= cursor)
            .max()
            .unwrap_or(0);
        let start = query::word_start(&value[..cursor], tokens_end);
        let word = &value[start..cursor];
        if word.is_empty() {
            return None;
        }
        let mut found: Vec<Suggestion> = match query::typing(word, &self.kinds) {
            Typing::Key(typed) => {
                let typed = typed.to_lowercase();
                // `typing` has taken off any `-`, which a word on its own keeps.
                let negated = query::negation(word).0;
                let bare = typed.as_str();
                let not = if negated { "not " } else { "" };
                let alone = self.kinds.iter().flat_map(|kind| {
                    kind.words
                        .iter()
                        .filter(|word| word.starts_with(bare))
                        .map(move |word| Suggestion {
                            label: format!("{not}{word}"),
                            token: Some(query::token_id(
                                &Filter::new(&kind.key, word).negated(negated),
                            )),
                            rest: String::new(),
                        })
                });
                let keys = self
                    .kinds
                    .iter()
                    .filter(|kind| !kind.any && kind.key.starts_with(&typed))
                    .map(|kind| Suggestion {
                        label: format!("{}:  {}", kind.key, kind.label),
                        token: None,
                        rest: format!("{}:", &kind.key[typed.len().min(kind.key.len())..]),
                    });
                alone.chain(keys).collect()
            }
            Typing::Value(kind, key, typed, negated) => {
                let choices = self.choices(&key, cx);
                let (op, typed) = if kind.ordered {
                    Op::split(typed)
                } else {
                    (Op::Is, typed)
                };
                let make = |value: &str| Filter::new(&key, value).negated(negated).op(op);
                let not = if negated { "not " } else { "" };
                let mut found: Vec<Suggestion> = query::matching(typed, &choices)
                    .into_iter()
                    .map(|choice| Suggestion {
                        label: format!("{not}{}", choice.title),
                        token: Some(query::token_id(&make(&choice.value))),
                        rest: String::new(),
                    })
                    .collect();
                let exact = choices
                    .iter()
                    .any(|choice| choice.value.eq_ignore_ascii_case(typed));
                if kind.open && !typed.is_empty() && !exact {
                    found.insert(
                        0,
                        Suggestion {
                            label: format!("{not}{key}:{}{typed}", op.sign()),
                            token: Some(query::token_id(&make(typed))),
                            rest: String::new(),
                        },
                    );
                }
                found
            }
        };
        found.truncate(SUGGESTIONS);
        (!found.is_empty()).then_some((start, found))
    }

    /// Finishes the word at the cursor, as a pill if it names something. False if nothing was suggested.
    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((start, found)) = self.suggestions(cx) else {
            return false;
        };
        let choice = found[self.pick.min(found.len() - 1)].clone();
        let cursor = self.input.read(cx).cursor();
        let label = choice
            .token
            .as_deref()
            .and_then(query::from_token_id)
            .map(|filter| self.label(&filter, cx));
        self.input
            .update(cx, |input, cx| match (choice.token, label) {
                (Some(id), Some(label)) => {
                    let _ = input.replace_range_with_token(
                        start..cursor,
                        InlineToken::new(id, label),
                        window,
                        cx,
                    );
                    input.insert(" ", window, cx);
                }
                _ => input.insert(choice.rest, window, cx),
            });
        true
    }

    /// Turns everything typed into filters, or says what it couldn't read and leaves it to be changed.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let plain = self.plain_text(cx);
        let mut filters = self.filters.clone();
        let mut unread = vec![];
        for part in query::parts(&plain, &self.kinds) {
            match part {
                Part::Filter {
                    kind,
                    key,
                    value: typed,
                    op,
                    negated,
                } => {
                    let choices = self.choices(&key, cx);
                    // A word that stands alone is its own value.
                    let resolved = if kind
                        .words
                        .iter()
                        .any(|word| word.eq_ignore_ascii_case(typed))
                    {
                        Ok(typed.to_lowercase())
                    } else {
                        query::resolve(kind, typed, &choices)
                    };
                    match resolved {
                        Ok(value) => {
                            let filter = Filter::new(&key, value).negated(negated).op(op);
                            if !filters.has(&filter) {
                                filters.pills.push(filter);
                            }
                        }
                        Err(why) => {
                            self.error = Some(why);
                            let not = if negated { "-" } else { "" };
                            unread.push(format!(
                                "{not}{key}:{}{}",
                                op.sign(),
                                query::quoted(typed)
                            ));
                        }
                    }
                }
                Part::Text(text) => filters.text = text,
            }
        }
        self.change(filters, cx);
        self.rebuild(&unread.join(" "), window, cx);
    }

    /// Makes the box show the filters as pills, then `rest` to go on typing.
    fn rebuild(&mut self, rest: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = String::new();
        let mut spans = vec![];
        for id in self.filters.token_ids() {
            let Some(filter) = query::from_token_id(&id) else {
                continue;
            };
            let label = self.label(&filter, cx);
            let start = text.len();
            text.push_str(&label);
            spans.push((start..text.len(), InlineToken::new(id, label)));
            text.push(' ');
        }
        text.push_str(rest);
        let content = spans.into_iter().try_fold(
            InputContent::new(text.clone()),
            |content, (range, token)| content.with_token(range, token),
        );
        let Ok(content) = content else {
            return;
        };
        if content == self.input.read(cx).content() {
            return;
        }
        let character = text.encode_utf16().count() as u32;
        self.input.update(cx, |input, cx| {
            input.set_value(content, window, cx);
            input.set_cursor_position(Position { line: 0, character }, window, cx);
        });
    }

    /// Clicking a pill turns it back into words to change.
    fn edit(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filter) = query::from_token_id(id) else {
            return;
        };
        let typed = if filter.key == TEXT {
            filter.value.clone()
        } else {
            let title = self
                .choices(&filter.key, cx)
                .into_iter()
                .find(|choice| choice.value == filter.value)
                .map_or_else(|| filter.value.clone(), |choice| choice.title);
            // A title with a space wouldn't read back as one word.
            let shown = if title.contains(char::is_whitespace) {
                filter.value.clone()
            } else {
                title
            };
            let not = if filter.negated { "-" } else { "" };
            match self.kind(&filter.key) {
                Some(kind) if kind.words.contains(&filter.value) => format!("{not}{shown}"),
                _ => format!("{not}{}:{}{shown}", filter.key, filter.op.sign()),
            }
        };
        let mut filters = self.filters.clone();
        if filter.key == TEXT {
            filters.text.clear();
        } else {
            filters.pills.retain(|pill| *pill != filter);
        }
        self.change(filters, cx);
        self.rebuild(&typed, window, cx);
        self.focus(window, cx);
    }

    /// Adds or takes away a filter, as the `+ Filter` menu does.
    pub fn toggle(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        let mut filters = self.filters.clone();
        filters.toggle(filter);
        self.change(filters, cx);
        self.rebuild("", window, cx);
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.change(Filters::default(), cx);
        self.rebuild("", window, cx);
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some((_, found)) = self.suggestions(cx) else {
            return;
        };
        let last = found.len() - 1;
        self.pick = self.pick.min(last).saturating_add_signed(by).min(last);
        self.moved = true;
        cx.stop_propagation();
        cx.notify();
    }

    fn render_suggestions(
        &self,
        found: Vec<Suggestion>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let picked = self.pick.min(found.len().saturating_sub(1));
        let theme = cx.theme();
        let hover = theme.accent.opacity(0.6);
        let (picked_fill, picked_text) = picked_colours(theme);
        let rows: Vec<_> = found
            .into_iter()
            .enumerate()
            .map(|(index, suggestion)| {
                h_flex()
                    .id((
                        ElementId::from("filter-suggestion"),
                        suggestion.label.clone(),
                    ))
                    .debug_selector(move || format!("filter-suggestion-{index}"))
                    .h_7()
                    .px_2()
                    .rounded(theme.radius)
                    .when(index == picked, |row| {
                        row.bg(picked_fill).text_color(picked_text)
                    })
                    // The row the keys picked keeps its fill under the pointer, so it stays marked.
                    .hover(move |row| row.bg(if index == picked { picked_fill } else { hover }))
                    .child(suggestion.label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick = index;
                        this.accept(window, cx);
                    }))
            })
            .collect();
        deferred(
            v_flex()
                .id("filter-suggestions")
                .absolute()
                .top_full()
                .mt_1()
                .left_0()
                .w(rems(24.5))
                .p_1()
                .gap_px()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .text_sm()
                .children(rows),
        )
        .with_priority(1)
    }

    /// `+ Filter`: the kinds, and each one's choices, checked when chosen. Choosing one puts it on or takes it off
    /// and leaves the list open, so several are chosen in one go; a click outside it or Escape closes it.
    fn add_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        Popover::new("add-filter")
            .anchor(Anchor::TopRight)
            .trigger(
                Button::new("add-filter-button")
                    .debug_selector(|| "add-filter-button".into())
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .label("Filter"),
            )
            .on_open_change({
                let view = view.clone();
                move |open, _, cx| {
                    if !*open {
                        view.update(cx, |this, cx| this.set_adding(None, cx));
                    }
                }
            })
            .content(move |_, _, cx| {
                let bar = view.read(cx);
                let rows = match &bar.adding {
                    Some(key) => bar.choice_rows(key, &view, cx),
                    None => bar.kind_rows(&view, cx),
                };
                v_flex()
                    .id("add-filter-list")
                    .min_w(rems(14.))
                    .max_h(rems(24.))
                    .overflow_y_scroll()
                    .gap_px()
                    .text_sm()
                    .children(rows)
            })
    }

    /// Shows the choices of the kind `key` in `+ Filter`, or with none, the kinds.
    fn set_adding(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        if self.adding != key {
            self.adding = key;
            cx.notify();
        }
    }

    /// `+ Filter`'s first list: each kind that has choices, which shows them.
    fn kind_rows(&self, view: &Entity<Self>, cx: &App) -> Vec<AnyElement> {
        self.kinds
            .iter()
            .filter(|kind| !(self.choices)(&kind.key, cx).is_empty())
            .map(|kind| {
                let (key, view) = (kind.key.clone(), view.clone());
                menu_row(
                    SharedString::from(format!("add-filter-kind-{}", kind.key)),
                    cx,
                )
                .on_click(move |_, _, cx| {
                    let key = key.clone();
                    view.update(cx, |this, cx| this.set_adding(Some(key), cx));
                })
                .child(div().flex_1().child(kind.label.clone()))
                .child(Icon::new(IconName::ChevronRight).small())
                .into_any_element()
            })
            .collect()
    }

    /// `+ Filter`'s list for the kind `key`: back to the kinds, then each choice, checked when chosen.
    fn choice_rows(&self, key: &str, view: &Entity<Self>, cx: &App) -> Vec<AnyElement> {
        let label = self
            .kinds
            .iter()
            .find(|kind| kind.key == key)
            .map(|kind| kind.label.clone())
            .unwrap_or_default();
        let back = {
            let view = view.clone();
            menu_row("add-filter-back".into(), cx)
                .on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_adding(None, cx)))
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(IconName::ChevronLeft).small())
                .child(label)
                .into_any_element()
        };
        let choices = (self.choices)(key, cx).into_iter().map(|choice| {
            let filter = Filter::new(key, &choice.value);
            let checked = self.filters.has(&filter);
            let view = view.clone();
            menu_row(
                SharedString::from(format!("add-filter-choice-{key}-{}", choice.value)),
                cx,
            )
            .on_click(move |_, window, cx| {
                let filter = filter.clone();
                view.update(cx, |this, cx| this.toggle(filter, window, cx));
            })
            .child(div().w(rems(1.)).flex_none().when(checked, |mark| {
                mark.child(Icon::new(IconName::Check).small())
            }))
            .child(choice.title)
            .into_any_element()
        });
        std::iter::once(back).chain(choices).collect()
    }
}

/// A row of `+ Filter`'s list, lit under the pointer, as a menu's items are.
fn menu_row(id: SharedString, cx: &App) -> Stateful<Div> {
    let hover = cx.theme().accent;
    h_flex()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .hover(move |row| row.bg(hover))
}

impl Render for FilterBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Asked of the window, not followed from focus events, which a window that isn't key doesn't send.
        let focused = self.input.focus_handle(cx).is_focused(window);
        let found = focused
            .then(|| self.suggestions(cx))
            .flatten()
            .map(|(_, found)| self.render_suggestions(found, cx));
        let view = cx.entity().downgrade();
        let empty = self.filters.is_empty() && self.plain_text(cx).is_empty();
        let error = self.error.clone();
        let danger = cx.theme().danger;
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            // These run before the box sees the key, so only open suggestions take the arrows.
                            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                                cx.stop_propagation();
                                // A bare word that could start a key is searched for, unless a suggestion was chosen
                                // for it with the arrows; Tab still takes the first.
                                let searched = this.typing_a_key(cx) && !this.moved;
                                if searched || !this.accept(window, cx) {
                                    this.commit(window, cx);
                                }
                            }))
                            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                                if this.accept(window, cx) {
                                    cx.stop_propagation();
                                }
                            }))
                            .capture_action(
                                cx.listener(|this, _: &MoveUp, _, cx| this.step(-1, cx)),
                            )
                            .capture_action(
                                cx.listener(|this, _: &MoveDown, _, cx| this.step(1, cx)),
                            )
                            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                                cx.stop_propagation();
                                if this.suggestions(cx).is_some() {
                                    this.closed = true;
                                    cx.notify();
                                } else {
                                    cx.emit(FilterBarEvent::Dismissed);
                                }
                            }))
                            .child(
                                Input::new(&self.input)
                                    .small()
                                    .prefix(Icon::new(IconName::Search).small())
                                    .on_token_click(move |event, window, cx| {
                                        let id = event.token().id().to_string();
                                        let _ =
                                            view.update(cx, |this, cx| this.edit(&id, window, cx));
                                    }),
                            )
                            .children(found),
                    )
                    .child(self.add_button(cx))
                    .when(!empty, |row| {
                        row.child(
                            Button::new("clear-filters")
                                .ghost()
                                .small()
                                .label("Clear")
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.clear(window, cx)),
                                ),
                        )
                    }),
            )
            .when_some(error, |this, error| {
                this.child(div().text_xs().text_color(danger).child(error))
            })
    }
}

/// The suggestion the keys have picked: filled as a menu's chosen item is, since the accent the pointer's row takes
/// is too near the popover in some themes to tell which one Return will take.
fn picked_colours(theme: &Theme) -> (Hsla, Hsla) {
    (theme.primary, theme.primary_foreground)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, Entity, Focusable as _, TestAppContext, VisualTestContext,
    };

    use super::query::Op;
    use super::{Choice, Filter, FilterBar, FilterBarEvent, Filters, Kind, picked_colours};

    fn kinds() -> Vec<Kind> {
        vec![
            Kind::new("repo", "Repository"),
            Kind::new("author", "Author").open(),
            Kind::new("label", "Label").sigil('+'),
            Kind::new("due", "Due").ordered().open(),
            Kind::new("is", "State").words(["open", "overdue"]),
            Kind::any("Field"),
        ]
    }

    fn choices(key: &str, _: &gpui_kit::App) -> Vec<Choice> {
        match key {
            "repo" => vec![
                Choice::new("phin-tech/redpen", "redpen"),
                Choice::new("acme/api", "api"),
            ],
            "label" => vec![Choice::plain("bug")],
            _ => vec![],
        }
    }

    /// A focused bar, and every change it says.
    fn bar(
        cx: &mut TestAppContext,
    ) -> (
        Entity<FilterBar>,
        Rc<RefCell<Vec<Filters>>>,
        &mut VisualTestContext,
    ) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let bar = Rc::new(RefCell::new(None));
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let filter_bar = cx.new(|cx| FilterBar::new(kinds(), choices, "Filter", window, cx));
            let heard = said.clone();
            cx.subscribe(&filter_bar, move |_, _, event: &FilterBarEvent, _| {
                if let FilterBarEvent::Changed(filters) = event {
                    heard.borrow_mut().push(filters.clone());
                }
            })
            .detach();
            *bar.borrow_mut() = Some(filter_bar.clone());
            Root::new(filter_bar, window, cx)
        });
        let bar = bar.borrow_mut().take().unwrap();
        cx.update(|window, cx| {
            let input = bar.read(cx).input.clone();
            input.focus_handle(cx).focus(window, cx);
        });
        (bar, said, cx)
    }

    fn filters(bar: &Entity<FilterBar>, cx: &mut VisualTestContext) -> Filters {
        bar.read_with(cx, |bar, _| bar.filters().clone())
    }

    #[gpui_kit::test]
    fn the_picked_suggestion_stands_out_from_the_list_in_every_theme(cx: &mut TestAppContext) {
        use crate::theme::{self, Appearance, ThemeSettings, contrast};
        use gpui_kit::component::{ActiveTheme as _, ThemeMode};

        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
            for (mode, appearance) in [
                (ThemeMode::Light, Appearance::Light),
                (ThemeMode::Dark, Appearance::Dark),
            ] {
                for name in theme::themes(mode, cx) {
                    let shown = ThemeSettings::new(appearance, name.to_string(), name.to_string());
                    theme::apply(shown, cx);
                    let theme = cx.theme();
                    let (fill, text) = picked_colours(theme);
                    let apart = contrast(fill, theme.popover);
                    assert!(
                        apart >= 3.,
                        "{name}: the picked row is {apart:.2}:1 from the list"
                    );
                    let read = contrast(text, fill);
                    assert!(read >= 4.5, "{name}: its words are {read:.2}:1");
                }
            }
        });
    }

    #[gpui_kit::test]
    fn picking_a_suggestion_makes_a_pill_at_once(cx: &mut TestAppContext) {
        let (bar, said, cx) = bar(cx);
        cx.simulate_input("repo:red");
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert_eq!(
            filters(&bar, cx).pills,
            [Filter::new("repo", "phin-tech/redpen")]
        );
        assert_eq!(said.borrow().len(), 1);
    }

    #[gpui_kit::test]
    fn comparisons_words_on_their_own_and_any_key_become_pills(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("due:<fri overdue area:ops rent");
        cx.simulate_keystrokes("escape enter");
        cx.run_until_parked();
        let filters = filters(&bar, cx);
        assert_eq!(
            filters.pills,
            [
                Filter::compared("due", Op::Before, "fri"),
                Filter::new("is", "overdue"),
                Filter::new("area", "ops"),
            ]
        );
        assert_eq!(filters.text, "rent");
        assert_eq!(filters.query(), "due:<fri is:overdue area:ops rent");
    }

    #[gpui_kit::test]
    fn a_word_on_its_own_is_suggested_and_keeps_its_minus(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("-over");
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert_eq!(filters(&bar, cx).pills, [Filter::not("is", "overdue")]);
    }

    #[gpui_kit::test]
    fn suggestions_show_under_the_box_while_typing(cx: &mut TestAppContext) {
        let (_, _, cx) = bar(cx);
        cx.simulate_input("repo:");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("filter-suggestion-0").is_some(),
            "suggestions are drawn"
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("filter-suggestion-0").is_none(),
            "escape closes them"
        );
    }

    #[gpui_kit::test]
    fn return_searches_a_word_that_could_start_a_key(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        // `rep` could begin `repo:`, and is suggested, but Return means the word.
        cx.simulate_input("rep");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("filter-suggestion-0").is_some(),
            "repo: is offered"
        );
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let filters = filters(&bar, cx);
        assert!(filters.pills.is_empty());
        assert_eq!(filters.text, "rep");
    }

    #[gpui_kit::test]
    fn return_takes_a_suggestion_the_arrows_chose_and_tab_the_first(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("aut");
        cx.simulate_keystrokes("down up enter");
        cx.simulate_input("ana");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(filters(&bar, cx).pills, [Filter::new("author", "ana")]);
    }

    #[gpui_kit::test]
    fn a_key_is_finished_then_its_value_offered(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("aut");
        cx.simulate_keystrokes("tab");
        cx.simulate_input("ana");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(filters(&bar, cx).pills, [Filter::new("author", "ana")]);
    }

    #[gpui_kit::test]
    fn return_reads_filters_and_the_rest_as_text(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("flaky +bug leases");
        cx.simulate_keystrokes("escape enter");
        cx.run_until_parked();
        let filters = filters(&bar, cx);
        assert_eq!(filters.pills, [Filter::new("label", "bug")]);
        assert_eq!(filters.text, "flaky leases");
    }

    #[gpui_kit::test]
    fn a_dash_makes_a_pill_that_leaves_things_out(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("-repo:red");
        cx.simulate_keystrokes("tab");
        cx.simulate_input("NOT +bug");
        cx.simulate_keystrokes("escape enter");
        cx.run_until_parked();
        assert_eq!(
            filters(&bar, cx).pills,
            [
                Filter::not("repo", "phin-tech/redpen"),
                Filter::not("label", "bug")
            ]
        );
    }

    #[gpui_kit::test]
    fn something_that_isnt_a_choice_is_left_to_change(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        cx.simulate_input("repo:nope");
        cx.simulate_keystrokes("escape enter");
        cx.run_until_parked();
        bar.read_with(cx, |bar, cx| {
            assert!(bar.filters().is_empty());
            assert_eq!(bar.error.as_deref(), Some("No repository called nope"));
            assert_eq!(bar.plain_text(cx), "repo:nope");
        });
    }

    #[gpui_kit::test]
    fn the_menu_toggles_and_clear_empties(cx: &mut TestAppContext) {
        let (bar, said, cx) = bar(cx);
        cx.update(|window, cx| {
            bar.update(cx, |bar, cx| {
                bar.toggle(Filter::new("label", "bug"), window, cx);
                bar.toggle(Filter::new("repo", "acme/api"), window, cx);
                bar.toggle(Filter::new("label", "bug"), window, cx);
            });
        });
        assert_eq!(filters(&bar, cx).pills, [Filter::new("repo", "acme/api")]);
        cx.update(|window, cx| bar.update(cx, |bar, cx| bar.clear(window, cx)));
        assert!(filters(&bar, cx).is_empty());
        assert_eq!(said.borrow().len(), 4);
    }

    #[gpui_kit::test]
    fn plus_filter_stays_open_while_several_of_a_kinds_choices_are_checked(
        cx: &mut TestAppContext,
    ) {
        let (bar, _, cx) = bar(cx);
        let click = |name: &'static str, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let at = cx
                .debug_bounds(name)
                .unwrap_or_else(|| panic!("{name} is drawn"));
            cx.simulate_click(at.center(), gpui_kit::Modifiers::none());
            cx.run_until_parked();
        };
        click("add-filter-button", cx);
        click("add-filter-kind-repo", cx);
        click("add-filter-choice-repo-phin-tech/redpen", cx);
        click("add-filter-choice-repo-acme/api", cx);
        assert_eq!(
            filters(&bar, cx).pills,
            [
                Filter::new("repo", "phin-tech/redpen"),
                Filter::new("repo", "acme/api")
            ],
            "both chosen in one go"
        );
        assert!(
            cx.debug_bounds("add-filter-choice-repo-acme/api").is_some(),
            "still open"
        );
        click("add-filter-choice-repo-acme/api", cx);
        assert_eq!(
            filters(&bar, cx).pills,
            [Filter::new("repo", "phin-tech/redpen")],
            "a checked one comes off again"
        );
        click("add-filter-back", cx);
        assert!(
            cx.debug_bounds("add-filter-kind-label").is_some(),
            "back to the kinds"
        );
    }

    #[gpui_kit::test]
    fn escape_with_nothing_open_says_dismissed(cx: &mut TestAppContext) {
        let (bar, _, cx) = bar(cx);
        let dismissed = Rc::new(RefCell::new(false));
        let heard = dismissed.clone();
        cx.update(|_, cx| {
            cx.subscribe(&bar, move |_, event: &FilterBarEvent, _| {
                if matches!(event, FilterBarEvent::Dismissed) {
                    *heard.borrow_mut() = true;
                }
            })
            .detach();
        });
        cx.simulate_keystrokes("escape");
        assert!(*dismissed.borrow());
    }
}
