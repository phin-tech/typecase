//! A sheet of every shortcut, in sections, narrowed by typing. From Microfiche's help, made general.
//!
//! It's the card alone, so the app places it, usually over what's there, and hears [`HelpEvent::Dismissed`] when
//! it's done. The sections can come from a leader tree with [`Section::from_leader`], and the app adds its own.
//!
//! Keys: type to keep only the lines with every word typed in them, Backspace takes a letter back, Escape or
//! `ctrl-g` dismisses.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_leader::Binding;

const WIDTH: Rems = rems(64.5);
/// The least room a column of keys wants before it goes beneath the one beside it.
const COLUMN_WIDTH: Rems = rems(20.);
const KEY_WIDTH: Rems = rems(8.5);
const COLUMNS: usize = 3;

/// A key and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Shortcut {
    /// As written for people: `cmd-k` or `SPC f s`.
    pub keys: String,
    pub description: String,
}

impl Shortcut {
    pub fn new(keys: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            keys: keys.into(),
            description: description.into(),
        }
    }
}

/// Shortcuts under a title.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Section {
    pub title: String,
    pub shortcuts: Vec<Shortcut>,
}

impl Section {
    /// A section from `(keys, description)` pairs.
    pub fn new<K: Into<String>, D: Into<String>>(
        title: impl Into<String>,
        shortcuts: impl IntoIterator<Item = (K, D)>,
    ) -> Self {
        Self {
            title: title.into(),
            shortcuts: shortcuts
                .into_iter()
                .map(|(keys, description)| Shortcut {
                    keys: keys.into(),
                    description: description.into(),
                })
                .collect(),
        }
    }

    /// A section for each group in a leader tree that has actions of its own, in the tree's order, with each
    /// action's keys after `SPC`. A group within a group is titled with both: `git › branch`. Actions at the top of
    /// the tree are under the tree's own label.
    pub fn from_leader(root: &Binding) -> Vec<Section> {
        Self::from_leader_for("SPC", root)
    }

    /// [`Section::from_leader`] for a leader other than Space, written as its keys start: `,`.
    pub fn from_leader_for(leader: &str, root: &Binding) -> Vec<Section> {
        let mut sections: Vec<Section> = Vec::new();
        for entry in root.entries() {
            let title = if entry.groups.is_empty() {
                root.label().to_string()
            } else {
                entry.groups.join(" › ")
            };
            let shortcut = Shortcut {
                keys: entry.shortcut(leader),
                description: entry.label,
            };
            match sections.iter_mut().find(|section| section.title == title) {
                Some(section) => section.shortcuts.push(shortcut),
                None => sections.push(Section {
                    title,
                    shortcuts: vec![shortcut],
                }),
            }
        }
        sections
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpEvent {
    Dismissed,
}

/// The sections with only the lines holding every word of `query`, in a line's keys, its description or its
/// section's title, ignoring case. A section with nothing left goes.
fn narrow(sections: &[Section], query: &str) -> Vec<Section> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    sections
        .iter()
        .filter_map(|section| {
            let title = section.title.to_lowercase();
            let shortcuts: Vec<_> = section
                .shortcuts
                .iter()
                .filter(|shortcut| {
                    let line = format!(
                        "{title} {} {}",
                        shortcut.keys.to_lowercase(),
                        shortcut.description.to_lowercase()
                    );
                    words.iter().all(|word| line.contains(word.as_str()))
                })
                .cloned()
                .collect();
            (!shortcuts.is_empty()).then(|| Section {
                title: section.title.clone(),
                shortcuts,
            })
        })
        .collect()
}

/// Splits sections into at most `columns` columns of about the same height, keeping their order, as a reader goes
/// down one column and then the next. A section's title counts as a line.
fn columns(sections: Vec<Section>, columns: usize) -> Vec<Vec<Section>> {
    let lines: usize = sections
        .iter()
        .map(|section| section.shortcuts.len() + 1)
        .sum();
    let height = lines.div_ceil(columns.max(1));
    let mut split: Vec<Vec<Section>> = vec![Vec::new()];
    let mut filled = 0;
    for section in sections {
        let size = section.shortcuts.len() + 1;
        // Start the next column when this one is full, or this section would overfill it by more than it fits.
        let full = filled >= height || (filled > 0 && filled + size > height + size / 2);
        if full && split.len() < columns {
            split.push(Vec::new());
            filled = 0;
        }
        filled += size;
        split
            .last_mut()
            .expect("there's always a column")
            .push(section);
    }
    split
}

/// Every shortcut, in sections, narrowed by typing.
pub struct KeyHelp {
    title: String,
    sections: Vec<Section>,
    query: String,
    columns: usize,
    focus: FocusHandle,
    /// Gives focus back once it's dropped.
    _held: Subscription,
}

impl EventEmitter<HelpEvent> for KeyHelp {}

impl KeyHelp {
    /// Focuses the sheet, showing every section. `title` heads it: `Keys`.
    pub fn new(
        title: &str,
        sections: Vec<Section>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let held = crate::overlay::hold_focus(&focus, window, cx);
        Self {
            title: title.to_string(),
            sections,
            query: String::new(),
            columns: COLUMNS,
            focus,
            _held: held,
        }
    }

    /// Lays the sections out in `columns` columns rather than three.
    pub fn with_columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }

    pub fn set_sections(&mut self, sections: Vec<Section>, cx: &mut Context<Self>) {
        self.sections = sections;
        cx.notify();
    }

    /// What's typed.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The sections showing, narrowed by what's typed.
    pub fn shown(&self) -> Vec<Section> {
        narrow(&self.sections, &self.query)
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let control = keystroke.modifiers.control;
        match keystroke.key.as_str() {
            "escape" => cx.emit(HelpEvent::Dismissed),
            "g" if control => cx.emit(HelpEvent::Dismissed),
            "backspace" => {
                self.query.pop();
            }
            _ => {
                if let Some(text) = &keystroke.key_char
                    && !control
                    && !keystroke.modifiers.platform
                {
                    self.query.push_str(text);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

fn section(section: &Section, cx: &App) -> Div {
    let lines = section.shortcuts.iter().map(|shortcut| {
        let keys = shortcut.keys.clone();
        div()
            .debug_selector(move || format!("key-help {keys}"))
            .flex()
            .gap_2()
            .child(
                div()
                    .flex_none()
                    .w(KEY_WIDTH)
                    .text_color(cx.theme().muted_foreground)
                    .child(shortcut.keys.clone()),
            )
            .child(div().min_w_0().child(shortcut.description.clone()))
    });
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .pb_1()
                .child(section.title.clone()),
        )
        .children(lines)
}

impl Render for KeyHelp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown();
        let empty = shown.is_empty();
        let width = crate::overlay::fitting(WIDTH, window);
        // Too narrow for its columns side by side, the sheet has them beneath each other, and scrolls.
        let is_narrow = width < WIDTH.to_pixels(window.rem_size());
        let columns: Vec<_> = columns(shown, self.columns)
            .iter()
            .map(|sections| {
                div()
                    .flex_1()
                    .map(|column| match is_narrow {
                        true => {
                            column.min_w(COLUMN_WIDTH.to_pixels(window.rem_size()).min(width * 0.8))
                        }
                        false => column.min_w_0(),
                    })
                    .flex()
                    .flex_col()
                    .gap_4()
                    .children(sections.iter().map(|each| section(each, cx)))
            })
            .collect();
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .w(width)
            .flex()
            .flex_col()
            .text_sm()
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
                    .px_5()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.title.clone()),
                    )
                    .child(self.query.clone()),
            )
            .child(
                div()
                    .id("key-help-sections")
                    .max_h(rems(43.))
                    .overflow_y_scroll()
                    .p_5()
                    .flex()
                    .when(is_narrow, |this| this.flex_wrap())
                    .gap_5()
                    .children(columns)
                    .when(empty, |this| {
                        this.text_color(cx.theme().muted_foreground)
                            .child("nothing found")
                    }),
            )
            .child(
                div()
                    .px_5()
                    .pb_2()
                    .text_color(cx.theme().muted_foreground)
                    .child("type to narrow  esc closes"),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, Entity, TestAppContext, VisualTestContext};
    use typecase_leader::Binding;

    use super::{HelpEvent, KeyHelp, Section, columns, narrow};

    fn tree() -> Binding {
        Binding::group(
            "leader",
            vec![
                (
                    'f',
                    Binding::group(
                        "file",
                        vec![
                            ('s', Binding::action("save", "file.save")),
                            (
                                'r',
                                Binding::group(
                                    "recent",
                                    vec![('c', Binding::action("clear", "recent.clear"))],
                                ),
                            ),
                            ('o', Binding::action("open", "file.open")),
                        ],
                    ),
                ),
                ('q', Binding::action("quit", "app.quit")),
            ],
        )
    }

    fn sections() -> Vec<Section> {
        let mut sections = vec![Section::new(
            "Menus",
            [("cmd-k", "command palette"), ("?", "this help")],
        )];
        sections.extend(Section::from_leader(&tree()));
        sections
    }

    fn lines(sections: &[Section]) -> Vec<(String, Vec<&str>)> {
        sections
            .iter()
            .map(|section| {
                (
                    section.title.clone(),
                    section
                        .shortcuts
                        .iter()
                        .map(|shortcut| shortcut.keys.as_str())
                        .collect(),
                )
            })
            .collect()
    }

    #[test]
    fn a_leader_tree_becomes_a_section_for_each_group() {
        let sections = Section::from_leader(&tree());
        assert_eq!(
            lines(&sections),
            [
                ("file".to_string(), vec!["SPC f s", "SPC f o"]),
                ("file › recent".to_string(), vec!["SPC f r c"]),
                ("leader".to_string(), vec!["SPC q"]),
            ]
        );
        assert_eq!(sections[0].shortcuts[0].description, "save");
    }

    #[test]
    fn every_word_typed_must_be_in_the_line_or_its_title() {
        let sections = sections();
        assert_eq!(
            lines(&narrow(&sections, "OPEN")),
            [("file".to_string(), vec!["SPC f o"])]
        );
        assert_eq!(
            lines(&narrow(&sections, "file cl")),
            [("file › recent".to_string(), vec!["SPC f r c"])]
        );
        assert_eq!(
            lines(&narrow(&sections, "cmd")),
            [("Menus".to_string(), vec!["cmd-k"])]
        );
        assert_eq!(narrow(&sections, "").len(), 4);
        assert!(narrow(&sections, "zzz").is_empty());
    }

    #[test]
    fn sections_split_into_even_columns_in_order() {
        let section =
            |title: &str, size: usize| Section::new(title, (0..size).map(|n| (n.to_string(), "")));
        let split = columns(
            vec![
                section("a", 3),
                section("b", 3),
                section("c", 3),
                section("d", 1),
            ],
            3,
        );
        let titles: Vec<Vec<&str>> = split
            .iter()
            .map(|column| {
                column
                    .iter()
                    .map(|section| section.title.as_str())
                    .collect()
            })
            .collect();
        assert_eq!(titles, [vec!["a"], vec!["b"], vec!["c", "d"]]);
        assert_eq!(columns(vec![section("a", 9)], 3).len(), 1);
        assert_eq!(columns(Vec::new(), 3).len(), 1);
    }

    type Said = Rc<RefCell<Vec<HelpEvent>>>;

    fn help(cx: &mut TestAppContext) -> (Entity<KeyHelp>, Said, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let made = Rc::new(RefCell::new(None));
        let kept = made.clone();
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let help = cx.new(|cx| KeyHelp::new("Keys", sections(), window, cx));
            cx.subscribe(&help, move |_, _, event: &HelpEvent, _| {
                heard.borrow_mut().push(*event);
            })
            .detach();
            *kept.borrow_mut() = Some(help.clone());
            Root::new(help, window, cx)
        });
        let help = made.borrow_mut().take().unwrap();
        (help, said, cx)
    }

    #[gpui_kit::test]
    fn typing_narrows_what_is_drawn(cx: &mut TestAppContext) {
        let (help, said, cx) = help(cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("key-help cmd-k").is_some());
        assert!(cx.debug_bounds("key-help SPC f s").is_some());
        cx.simulate_keystrokes("s a v");
        cx.run_until_parked();
        assert!(cx.debug_bounds("key-help cmd-k").is_none());
        assert!(cx.debug_bounds("key-help SPC f s").is_some());
        assert_eq!(
            help.read_with(cx, |help, _| help.query().to_string()),
            "sav"
        );
        cx.simulate_keystrokes("backspace backspace backspace");
        cx.run_until_parked();
        assert!(cx.debug_bounds("key-help cmd-k").is_some());
        assert!(said.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn escape_and_ctrl_g_dismiss(cx: &mut TestAppContext) {
        let (_, said, cx) = help(cx);
        cx.simulate_keystrokes("escape ctrl-g");
        assert_eq!(*said.borrow(), [HelpEvent::Dismissed, HelpEvent::Dismissed]);
    }
}
