//! Saved searches: a sidebar list of named searches, each kept as the text `Filters::query()`
//! writes, so it's read again each time it's chosen. A saved `due:<fri` means whichever Friday
//! is next, as a Query does in Microfiche.
//!
//! The list follows the filter bar: the app passes on what the bar shows with
//! [`SavedSearches::show_filters`], and the saved search that reads the same is marked. `+` saves
//! what's shown, named after it, and opens the name to change. Choosing one says
//! [`SavedSearchesEvent::Chosen`] with its filters for `FilterBar::set_filters`.
//!
//! Keeping the list is the app's. It gives the searches as plain data, and hears
//! [`SavedSearchesEvent::Changed`] with all of them after every change, to save.
//!
//! Each line is clicked to choose it, double-clicked to rename it, dragged to move it, and has
//! Rename, Move Up, Move Down and Remove on its context menu.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::filter_bar::{Filters, Kind};

/// A search, by name, as the text of its filters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct SavedSearch {
    pub name: String,
    /// What `Filters::query()` wrote, such as `repo:acme/api is:open flaky`.
    pub query: String,
}

impl SavedSearch {
    pub fn new(name: impl Into<String>, query: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            query: query.into(),
        }
    }

    /// Saves `filters` as they are now.
    pub fn of(name: impl Into<String>, filters: &Filters) -> Self {
        Self::new(name, filters.query())
    }

    /// Its filters, read with the bar's kinds.
    pub fn filters(&self, kinds: &[Kind]) -> Filters {
        Filters::from_query(&self.query, kinds)
    }
}

/// Whether two searches find the same things: the same pills in any order, and the same text.
fn same(a: &Filters, b: &Filters) -> bool {
    a.text.trim() == b.text.trim()
        && a.pills.len() == b.pills.len()
        && a.pills.iter().all(|pill| b.pills.contains(pill))
        && b.pills.iter().all(|pill| a.pills.contains(pill))
}

pub enum SavedSearchesEvent {
    /// A saved search was chosen: show these filters, as `FilterBar::set_filters` does.
    Chosen(Filters),
    /// The searches, all of them, after one was added, renamed, moved or removed: save them.
    Changed(Vec<SavedSearch>),
}

/// A line being dragged to a new place.
#[derive(Clone)]
struct Dragged {
    from: usize,
    name: SharedString,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(cx.theme().radius)
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .text_sm()
            .child(self.name.clone())
    }
}

struct Renaming {
    at: usize,
    input: Entity<InputState>,
    _events: Subscription,
}

pub struct SavedSearches {
    searches: Vec<SavedSearch>,
    kinds: Vec<Kind>,
    /// What the filter bar shows now.
    shown: Filters,
    renaming: Option<Renaming>,
}

impl EventEmitter<SavedSearchesEvent> for SavedSearches {}

impl SavedSearches {
    /// `kinds` are the filter bar's, to read the searches with.
    pub fn new(searches: Vec<SavedSearch>, kinds: Vec<Kind>) -> Self {
        Self {
            searches,
            kinds,
            shown: Filters::default(),
            renaming: None,
        }
    }

    pub fn searches(&self) -> &[SavedSearch] {
        &self.searches
    }

    /// Replaces the list, as when the app reloads it; says nothing back.
    pub fn set_searches(&mut self, searches: Vec<SavedSearch>, cx: &mut Context<Self>) {
        self.searches = searches;
        self.renaming = None;
        cx.notify();
    }

    /// What the filter bar shows now, from its `FilterBarEvent::Changed`. The saved search that
    /// reads the same is marked, and `+` saves it.
    pub fn show_filters(&mut self, filters: &Filters, cx: &mut Context<Self>) {
        self.shown = filters.clone();
        cx.notify();
    }

    /// The saved search that reads the same as what's shown. Searches are compared by their
    /// filters, in any order, so `+bug is:open` is the same as `is:open label:bug`.
    pub fn selected(&self) -> Option<usize> {
        if self.shown.is_empty() {
            return None;
        }
        self.searches
            .iter()
            .position(|search| same(&search.filters(&self.kinds), &self.shown))
    }

    /// Whether `+` has something to save: a search that's shown and not saved already.
    pub fn has_unsaved_search(&self) -> bool {
        !self.shown.is_empty() && self.selected().is_none()
    }

    /// Saves `search` at the end, returning where it went.
    pub fn add(&mut self, search: SavedSearch, cx: &mut Context<Self>) -> usize {
        self.searches.push(search);
        self.changed(cx);
        self.searches.len() - 1
    }

    /// Saves what's shown, named after its text, and opens the name to change. Does nothing if
    /// there's nothing to save.
    pub fn save_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_unsaved_search() {
            return;
        }
        let query = self.shown.query();
        let at = self.add(SavedSearch::new(query.clone(), query), cx);
        self.start_renaming(at, window, cx);
    }

    /// Names the search at `at`. A name of only spaces leaves it as it was.
    pub fn rename(&mut self, at: usize, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        let Some(search) = self.searches.get_mut(at) else {
            return;
        };
        if name.is_empty() || search.name == name {
            return;
        }
        search.name = name.to_string();
        self.changed(cx);
    }

    /// Moves the search at `from` to `to`, the others closing up behind it.
    pub fn move_to(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let last = self.searches.len().saturating_sub(1);
        let to = to.min(last);
        if from > last || from == to {
            return;
        }
        let search = self.searches.remove(from);
        self.searches.insert(to, search);
        self.renaming = None;
        self.changed(cx);
    }

    pub fn remove(&mut self, at: usize, cx: &mut Context<Self>) {
        if at >= self.searches.len() {
            return;
        }
        self.searches.remove(at);
        self.renaming = None;
        self.changed(cx);
    }

    /// Chooses the search at `at`, saying its filters.
    pub fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(search) = self.searches.get(at) else {
            return;
        };
        let filters = search.filters(&self.kinds);
        self.shown = filters.clone();
        cx.emit(SavedSearchesEvent::Chosen(filters));
        cx.notify();
    }

    /// Opens the name of the search at `at` to type over. Return keeps what's typed, as does
    /// clicking away; Escape leaves it as it was.
    pub fn start_renaming(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.searches.get(at) else {
            return;
        };
        let name = search.name.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events =
            cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => this.finish_renaming(cx),
                    InputEvent::Change | InputEvent::Focus => {}
                },
            );
        self.renaming = Some(Renaming {
            at,
            input,
            _events: events,
        });
        cx.notify();
    }

    /// Whether a name is open to change.
    pub fn is_renaming(&self) -> bool {
        self.renaming.is_some()
    }

    fn finish_renaming(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };
        let name = renaming.input.read(cx).value();
        self.rename(renaming.at, &name, cx);
        cx.notify();
    }

    fn cancel_renaming(&mut self, cx: &mut Context<Self>) {
        self.renaming = None;
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(SavedSearchesEvent::Changed(self.searches.clone()));
        cx.notify();
    }

    fn menu(view: WeakEntity<Self>, at: usize, count: usize, menu: PopupMenu) -> PopupMenu {
        let item = |label: &'static str,
                    run: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| run(this, at, window, cx));
            })
        };
        menu.item(item("Rename", |this, at, window, cx| {
            this.start_renaming(at, window, cx)
        }))
        .separator()
        .item(item("Move Up", |this, at, _, cx| this.move_to(at, at - 1, cx)).disabled(at == 0))
        .item(
            item("Move Down", |this, at, _, cx| this.move_to(at, at + 1, cx))
                .disabled(at + 1 >= count),
        )
        .separator()
        .item(item("Remove", |this, at, _, cx| this.remove(at, cx)))
    }

    fn line(&self, at: usize, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let search = &self.searches[at];
        let theme = cx.theme();
        let name: SharedString = search.name.clone().into();
        if let Some(renaming) = self.renaming.as_ref().filter(|renaming| renaming.at == at) {
            return div()
                .px_1()
                .debug_selector(move || format!("saved-search-rename-{at}"))
                .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                    cx.stop_propagation();
                    this.cancel_renaming(cx);
                }))
                .child(Input::new(&renaming.input).small())
                .into_any_element();
        }
        let view = cx.entity().downgrade();
        let count = self.searches.len();
        let drop_target = theme.drop_target;
        h_flex()
            .id(("saved-search", at))
            .debug_selector(move || format!("saved-search-{at}"))
            .role(Role::ListItem)
            .aria_label(name.clone())
            .aria_description(search.query.clone())
            .aria_selected(selected)
            .px_2()
            .py_1()
            .gap_2()
            .rounded(theme.radius)
            .text_sm()
            .cursor_pointer()
            .when(selected, |this| {
                this.bg(theme.sidebar_accent)
                    .text_color(theme.sidebar_accent_foreground)
            })
            .when(!selected, |this| {
                this.hover(|this| this.bg(theme.sidebar_accent.opacity(0.5)))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    this.start_renaming(at, window, cx);
                } else {
                    this.choose(at, cx);
                }
            }))
            .on_drag(
                Dragged {
                    from: at,
                    name: name.clone(),
                },
                |dragged, _, _, cx| cx.new(|_| dragged.clone()),
            )
            .drag_over::<Dragged>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
                this.move_to(dragged.from, at, cx);
            }))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(name),
            )
            .context_menu(move |menu, _, _| Self::menu(view.clone(), at, count, menu))
            .into_any_element()
    }
}

impl Render for SavedSearches {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected();
        let unsaved = self.has_unsaved_search();
        let lines: Vec<AnyElement> = (0..self.searches.len())
            .map(|at| self.line(at, selected == Some(at), cx))
            .collect();
        let empty = lines.is_empty();
        v_flex()
            .id("saved-searches")
            .role(Role::List)
            .aria_label("Saved searches")
            .w_full()
            .gap_px()
            .child(
                h_flex()
                    .justify_between()
                    .pl_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Saved searches")
                    .child(
                        Button::new("save-search")
                            .debug_selector(|| "save-search".into())
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::Plus))
                            .accessibility_label("Save this search")
                            .tooltip("Save this search")
                            .disabled(!unsaved)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_shown(window, cx);
                            })),
                    ),
            )
            .children(lines)
            .when(empty, |this| {
                this.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("None yet: search, then +"),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, Entity, Modifiers, MouseButton, TestAppContext,
        VisualTestContext, point, px, size,
    };

    use super::{SavedSearch, SavedSearches, SavedSearchesEvent};
    use crate::filter_bar::{Filter, Filters, Kind};

    fn kinds() -> Vec<Kind> {
        vec![
            Kind::new("repo", "Repository").open(),
            Kind::new("label", "Label").sigil('+').open(),
            Kind::new("is", "State").words(["open", "closed"]),
        ]
    }

    fn saved() -> Vec<SavedSearch> {
        vec![
            SavedSearch::new("Open bugs", "is:open label:bug"),
            SavedSearch::new("API", "repo:acme/api"),
            SavedSearch::new("Flaky", "flaky -retry"),
        ]
    }

    type Heard = Rc<RefCell<Vec<SavedSearchesEvent>>>;

    fn list(cx: &mut TestAppContext) -> (Entity<SavedSearches>, Heard, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let heard: Heard = Rc::new(RefCell::new(vec![]));
        let said = heard.clone();
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let list = cx.new(|_| SavedSearches::new(saved(), kinds()));
            cx.subscribe(&list, move |_, _, event: &SavedSearchesEvent, _| {
                said.borrow_mut().push(match event {
                    SavedSearchesEvent::Chosen(filters) => {
                        SavedSearchesEvent::Chosen(filters.clone())
                    }
                    SavedSearchesEvent::Changed(searches) => {
                        SavedSearchesEvent::Changed(searches.clone())
                    }
                });
            })
            .detach();
            made = Some(list.clone());
            Root::new(list, window, cx)
        });
        cx.simulate_resize(size(px(260.), px(400.)));
        cx.run_until_parked();
        (made.unwrap(), heard, cx)
    }

    fn names(list: &Entity<SavedSearches>, cx: &mut VisualTestContext) -> Vec<String> {
        list.read_with(cx, |list, _| {
            list.searches()
                .iter()
                .map(|search| search.name.clone())
                .collect()
        })
    }

    fn click(selector: &'static str, cx: &mut VisualTestContext) {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn last_saved(heard: &Heard) -> Vec<String> {
        match heard.borrow().last() {
            Some(SavedSearchesEvent::Changed(searches)) => {
                searches.iter().map(|search| search.name.clone()).collect()
            }
            _ => panic!("the last thing said wasn't the list"),
        }
    }

    #[gpui_kit::test]
    fn clicking_a_search_chooses_its_filters(cx: &mut TestAppContext) {
        let (list, heard, cx) = list(cx);
        click("saved-search-0", cx);
        let expected = Filters::new(
            vec![Filter::new("is", "open"), Filter::new("label", "bug")],
            "",
        );
        assert!(matches!(
            heard.borrow().as_slice(),
            [SavedSearchesEvent::Chosen(filters)] if *filters == expected
        ));
        assert_eq!(list.read_with(cx, |list, _| list.selected()), Some(0));
    }

    #[gpui_kit::test]
    fn the_search_shown_is_marked_however_its_written(cx: &mut TestAppContext) {
        let (list, _, cx) = list(cx);
        // `+bug` is `label:bug`, and the order of the pills doesn't matter.
        let shown = Filters::from_query("+bug open", &kinds());
        cx.update(|_, cx| list.update(cx, |list, cx| list.show_filters(&shown, cx)));
        assert_eq!(list.read_with(cx, |list, _| list.selected()), Some(0));
        assert!(!list.read_with(cx, |list, _| list.has_unsaved_search()));
        let shown = Filters::from_query("+bug open flaky", &kinds());
        cx.update(|_, cx| list.update(cx, |list, cx| list.show_filters(&shown, cx)));
        assert_eq!(list.read_with(cx, |list, _| list.selected()), None);
        assert!(list.read_with(cx, |list, _| list.has_unsaved_search()));
    }

    #[gpui_kit::test]
    fn plus_saves_whats_shown_and_opens_its_name(cx: &mut TestAppContext) {
        let (list, heard, cx) = list(cx);
        let shown = Filters::from_query("repo:acme/web is:closed", &kinds());
        cx.update(|_, cx| list.update(cx, |list, cx| list.show_filters(&shown, cx)));
        cx.run_until_parked();
        click("save-search", cx);
        assert_eq!(
            last_saved(&heard),
            ["Open bugs", "API", "Flaky", "repo:acme/web is:closed"]
        );
        assert!(list.read_with(cx, |list, _| list.is_renaming()));
        cx.simulate_input("Web, done");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            last_saved(&heard),
            ["Open bugs", "API", "Flaky", "Web, done"]
        );
        assert_eq!(
            list.read_with(cx, |list, _| list.searches()[3].query.clone()),
            "repo:acme/web is:closed"
        );
        assert_eq!(list.read_with(cx, |list, _| list.selected()), Some(3));
    }

    #[gpui_kit::test]
    fn nothing_shown_is_nothing_to_save(cx: &mut TestAppContext) {
        let (list, heard, cx) = list(cx);
        click("save-search", cx);
        assert!(heard.borrow().is_empty());
        assert_eq!(names(&list, cx).len(), 3);
    }

    #[gpui_kit::test]
    fn double_click_renames_and_escape_leaves_it(cx: &mut TestAppContext) {
        let (list, heard, cx) = list(cx);
        let line = cx.debug_bounds("saved-search-1").unwrap().center();
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position: line,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_event(gpui_kit::MouseUpEvent {
            position: line,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 2,
        });
        cx.run_until_parked();
        assert!(list.read_with(cx, |list, _| list.is_renaming()));
        cx.simulate_input("Nope");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!list.read_with(cx, |list, _| list.is_renaming()));
        assert_eq!(names(&list, cx), ["Open bugs", "API", "Flaky"]);
        assert!(
            !heard
                .borrow()
                .iter()
                .any(|event| matches!(event, SavedSearchesEvent::Changed(_)))
        );
    }

    #[gpui_kit::test]
    fn dragging_a_search_moves_it(cx: &mut TestAppContext) {
        let (list, heard, cx) = list(cx);
        let from = cx.debug_bounds("saved-search-2").unwrap().center();
        let to = cx.debug_bounds("saved-search-0").unwrap().center();
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            point(from.x, from.y - px(10.)),
            MouseButton::Left,
            Modifiers::none(),
        );
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(names(&list, cx), ["Flaky", "Open bugs", "API"]);
        assert_eq!(last_saved(&heard), ["Flaky", "Open bugs", "API"]);
    }

    #[gpui_kit::test]
    fn moving_renaming_and_removing_each_say_the_list(cx: &mut TestAppContext) {
        let (list, heard, cx) = list(cx);
        cx.update(|_, cx| {
            list.update(cx, |list, cx| {
                list.move_to(0, 9, cx);
                list.rename(0, "  Our API ", cx);
                list.rename(1, "   ", cx);
                list.remove(1, cx);
                list.add(
                    SavedSearch::of("Mine", &Filters::from_query("me", &kinds())),
                    cx,
                );
            })
        });
        assert_eq!(names(&list, cx), ["Our API", "Open bugs", "Mine"]);
        assert_eq!(heard.borrow().len(), 4, "a blank name changes nothing");
        assert_eq!(
            list.read_with(cx, |list, _| list.searches()[2].query.clone()),
            "me"
        );
    }
}
