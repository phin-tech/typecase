//! A command palette: a card listing the app's commands, narrowed by typing letters of a name, with the keyboard
//! held here until one runs or it's dismissed. From Microfiche's pickers, made general.
//!
//! It's the card alone, so the app places it, usually near the top of the window over what's there, and hears what
//! to run as a [`PaletteEvent`]. The commands can come straight from a leader tree with [`Command::from_leader`],
//! each showing its keys, and the app adds its own beside them.
//!
//! Keys: type to narrow the list, Up and Down (or `ctrl-p` and `ctrl-n`) move, Return runs, Escape or `ctrl-g`
//! dismisses. Clicking a command runs it.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_leader::Binding;
use typecase_query::fuzzy_match;

/// How many commands show at once unless the app says otherwise.
const ROWS: usize = 14;
const WIDTH: Pixels = px(560.);

/// Something the palette can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// What it's called in the list: `save`.
    pub label: String,
    /// What the app runs, which the palette never interprets: `file.save`.
    pub action: String,
    /// What it belongs to, shown beside it and matched as well: `file`.
    pub group: Option<String>,
    /// Its keys, as written beside it: `SPC f s` or `cmd-s`.
    pub shortcut: Option<String>,
}

impl Command {
    pub fn new(label: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            action: action.into(),
            group: None,
            shortcut: None,
        }
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Every action in a leader tree, in its order, with its keys after `SPC` as its shortcut and its groups'
    /// labels as its group.
    pub fn from_leader(root: &Binding) -> Vec<Command> {
        Self::from_leader_for("SPC", root)
    }

    /// [`Command::from_leader`] for a leader other than Space, written as its shortcuts start: `,`.
    pub fn from_leader_for(leader: &str, root: &Binding) -> Vec<Command> {
        root.entries()
            .into_iter()
            .map(|entry| Command {
                shortcut: Some(entry.shortcut(leader)),
                group: (!entry.groups.is_empty()).then(|| entry.groups.join(" › ")),
                label: entry.label,
                action: entry.name,
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteEvent {
    /// A command was chosen: its action.
    Run(String),
    Dismissed,
}

/// A command that matches what's typed, and which letters of its label matched.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    index: usize,
    highlight: Vec<std::ops::Range<usize>>,
}

/// The commands matching `query`, best first. With nothing typed, all of them in the order given. A command matches
/// by its label, its group or its shortcut, whichever does best, and only its label is highlighted.
fn find(query: &str, commands: &[Command]) -> Vec<Found> {
    let mut scored: Vec<_> = commands
        .iter()
        .enumerate()
        .filter_map(|(index, command)| {
            let label = fuzzy_match(query, &command.label);
            let others = [&command.group, &command.shortcut]
                .into_iter()
                .flatten()
                .filter_map(|text| fuzzy_match(query, text).map(|found| found.score));
            let score = label.iter().map(|found| found.score).chain(others).max()?;
            let highlight = label.map_or_else(Vec::new, |found| found.ranges(&command.label));
            Some((score, Found { index, highlight }))
        })
        .collect();
    // Without a query, keep the app's order. The sort is stable, so equal scores keep it too.
    if !query.is_empty() {
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    }
    scored.into_iter().map(|(_, found)| found).collect()
}

/// A list of commands to run, narrowed by typing.
pub struct CommandPalette {
    title: String,
    commands: Vec<Command>,
    query: String,
    /// The commands that match `query`, best first.
    found: Vec<Found>,
    selected: usize,
    /// The first of `found` showing, which moves to keep the selection in sight.
    top: usize,
    rows: usize,
    focus: FocusHandle,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl CommandPalette {
    /// Focuses the palette, showing every command. `title` names it at the start of the line typed into: `run`.
    pub fn new(
        title: &str,
        commands: Vec<Command>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut palette = Self {
            title: title.to_string(),
            commands,
            query: String::new(),
            found: Vec::new(),
            selected: 0,
            top: 0,
            rows: ROWS,
            focus,
        };
        palette.filter();
        palette
    }

    /// Shows at most `rows` commands at once, scrolling to keep the selected one in sight.
    pub fn with_rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    /// Replaces the commands, keeping what's typed and as close to the selection as it can.
    pub fn set_commands(&mut self, commands: Vec<Command>, cx: &mut Context<Self>) {
        let selected = self.selected;
        self.commands = commands;
        self.filter();
        self.select(selected);
        cx.notify();
    }

    /// What's typed.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The selected command, if anything matches.
    pub fn selected(&self) -> Option<&Command> {
        let found = self.found.get(self.selected)?;
        Some(&self.commands[found.index])
    }

    /// The commands showing, best first.
    pub fn shown(&self) -> Vec<&Command> {
        self.found
            .iter()
            .map(|found| &self.commands[found.index])
            .collect()
    }

    fn filter(&mut self) {
        self.found = find(&self.query, &self.commands);
        self.selected = 0;
        self.top = 0;
    }

    fn select(&mut self, row: usize) {
        self.selected = row.min(self.found.len().saturating_sub(1));
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + self.rows {
            self.top = self.selected + 1 - self.rows;
        }
    }

    fn step(&mut self, delta: isize) {
        self.select(self.selected.saturating_add_signed(delta));
    }

    fn run(&self, row: usize, cx: &mut Context<Self>) {
        if let Some(found) = self.found.get(row) {
            cx.emit(PaletteEvent::Run(self.commands[found.index].action.clone()));
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let control = keystroke.modifiers.control;
        match keystroke.key.as_str() {
            "escape" => cx.emit(PaletteEvent::Dismissed),
            "g" if control => cx.emit(PaletteEvent::Dismissed),
            "enter" => self.run(self.selected, cx),
            "down" => self.step(1),
            "n" if control => self.step(1),
            "up" => self.step(-1),
            "p" if control => self.step(-1),
            "backspace" => {
                if self.query.pop().is_some() {
                    self.filter();
                }
            }
            _ => {
                if let Some(text) = &keystroke.key_char
                    && !control
                    && !keystroke.modifiers.platform
                {
                    self.query.push_str(text);
                    self.filter();
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, row: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let found = &self.found[row];
        let command = &self.commands[found.index];
        let matched = HighlightStyle {
            color: Some(cx.theme().primary),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let label = StyledText::new(command.label.clone())
            .with_highlights(found.highlight.iter().map(|range| (range.clone(), matched)));
        let muted = cx.theme().muted_foreground;
        div()
            .id(("palette-row", row))
            .debug_selector(move || format!("palette-row-{row}"))
            .flex()
            .justify_between()
            .gap_4()
            .px_3()
            .py(px(2.))
            .cursor_pointer()
            .when(row == self.selected, |this| this.bg(cx.theme().selection))
            .on_click(cx.listener(move |palette, _, _, cx| palette.run(row, cx)))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .min_w_0()
                    .child(label)
                    .when_some(command.group.clone(), |this, group| {
                        this.child(div().text_color(muted).child(group))
                    }),
            )
            .when_some(command.shortcut.clone(), |this, shortcut| {
                this.child(div().flex_none().text_color(muted).child(shortcut))
            })
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let end = (self.top + self.rows).min(self.found.len());
        let rows: Vec<_> = (self.top..end).map(|row| self.row(row, cx)).collect();
        let empty = rows.is_empty();
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .w(WIDTH)
            .flex()
            .flex_col()
            .bg(cx.theme().background)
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
                    .child(self.query.clone()),
            )
            .child(div().py_1().flex().flex_col().children(rows))
            .when(empty, |this| {
                this.child(
                    div()
                        .px_3()
                        .pb_2()
                        .text_color(cx.theme().muted_foreground)
                        .child("nothing found"),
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
        AppContext as _, Context, Entity, Modifiers, TestAppContext, VisualTestContext,
    };
    use typecase_leader::Binding;

    use super::{Command, CommandPalette, PaletteEvent, find};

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
                            ('o', Binding::action("open", "file.open")),
                        ],
                    ),
                ),
                ('q', Binding::action("quit", "app.quit")),
            ],
        )
    }

    fn commands() -> Vec<Command> {
        let mut commands = Command::from_leader(&tree());
        commands.push(Command::new("show palette", "app.palette").shortcut("cmd-k"));
        commands
    }

    type Said = Rc<RefCell<Vec<PaletteEvent>>>;

    /// A focused palette of [`commands`] showing `rows` at once, and everything it says.
    fn palette(
        cx: &mut TestAppContext,
        commands: Vec<Command>,
        rows: usize,
    ) -> (Entity<CommandPalette>, Said, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let made = Rc::new(RefCell::new(None));
        let kept = made.clone();
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let palette =
                cx.new(|cx| CommandPalette::new("run", commands, window, cx).with_rows(rows));
            cx.subscribe(&palette, move |_, _, event: &PaletteEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
            *kept.borrow_mut() = Some(palette.clone());
            Root::new(palette, window, cx)
        });
        let palette = made.borrow_mut().take().unwrap();
        (palette, said, cx)
    }

    fn shown(palette: &Entity<CommandPalette>, cx: &mut VisualTestContext) -> Vec<String> {
        palette.read_with(cx, |palette, _| {
            palette
                .shown()
                .iter()
                .map(|command| command.action.clone())
                .collect()
        })
    }

    #[test]
    fn a_leader_tree_becomes_commands_with_their_keys() {
        assert_eq!(
            Command::from_leader(&tree()),
            [
                Command::new("save", "file.save")
                    .group("file")
                    .shortcut("SPC f s"),
                Command::new("open", "file.open")
                    .group("file")
                    .shortcut("SPC f o"),
                Command::new("quit", "app.quit").shortcut("SPC q"),
            ]
        );
        assert_eq!(
            Command::from_leader_for(",", &tree())[2]
                .shortcut
                .as_deref(),
            Some(", q")
        );
    }

    #[test]
    fn letters_of_a_label_find_it_and_are_highlighted() {
        let commands = commands();
        let found = find("plt", &commands);
        assert_eq!(found.len(), 1);
        assert_eq!(commands[found[0].index].action, "app.palette");
        // `p`, then `l`, then the `t` of `palette`: "show palette".
        assert_eq!(found[0].highlight, [5..6, 7..8, 9..10]);
    }

    #[test]
    fn a_group_or_shortcut_finds_a_command_without_highlighting_it() {
        let commands = commands();
        let found = find("file", &commands);
        let actions: Vec<_> = found
            .iter()
            .map(|found| commands[found.index].action.as_str())
            .collect();
        assert_eq!(actions, ["file.save", "file.open"]);
        assert!(found[0].highlight.is_empty());
        let found = find("fs", &commands);
        assert_eq!(commands[found[0].index].action, "file.save");
    }

    #[gpui_kit::test]
    fn typing_narrows_and_return_runs_the_best(cx: &mut TestAppContext) {
        let (palette, said, cx) = palette(cx, commands(), 14);
        assert_eq!(shown(&palette, cx).len(), 4);
        cx.simulate_keystrokes("o p e n");
        assert_eq!(shown(&palette, cx), ["file.open"]);
        cx.simulate_keystrokes("enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run("file.open".into())]);
    }

    #[gpui_kit::test]
    fn arrows_and_ctrl_n_p_move_and_stop_at_the_ends(cx: &mut TestAppContext) {
        let (_, said, cx) = palette(cx, commands(), 14);
        cx.simulate_keystrokes("up down ctrl-n ctrl-n ctrl-n ctrl-n ctrl-p enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run("app.quit".into())]);
    }

    #[gpui_kit::test]
    fn backspace_widens_and_nothing_found_runs_nothing(cx: &mut TestAppContext) {
        let (palette, said, cx) = palette(cx, commands(), 14);
        cx.simulate_keystrokes("z z enter");
        assert!(shown(&palette, cx).is_empty());
        assert!(said.borrow().is_empty());
        cx.simulate_keystrokes("backspace backspace");
        assert_eq!(shown(&palette, cx).len(), 4);
    }

    #[gpui_kit::test]
    fn escape_and_ctrl_g_dismiss(cx: &mut TestAppContext) {
        let (_, said, cx) = palette(cx, commands(), 14);
        cx.simulate_keystrokes("escape ctrl-g");
        assert_eq!(
            *said.borrow(),
            [PaletteEvent::Dismissed, PaletteEvent::Dismissed]
        );
    }

    #[gpui_kit::test]
    fn the_selection_stays_in_sight(cx: &mut TestAppContext) {
        let many = (0..10)
            .map(|n| Command::new(format!("command {n}"), format!("app.{n}")))
            .collect();
        let (_, said, cx) = palette(cx, many, 3);
        cx.run_until_parked();
        assert!(cx.debug_bounds("palette-row-2").is_some());
        assert!(
            cx.debug_bounds("palette-row-3").is_none(),
            "only three rows show"
        );
        cx.simulate_keystrokes("down down down down");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("palette-row-4").is_some(),
            "the selection scrolls into sight"
        );
        assert!(cx.debug_bounds("palette-row-1").is_none());
        cx.simulate_keystrokes("up up up up");
        cx.run_until_parked();
        assert!(cx.debug_bounds("palette-row-0").is_some(), "and back");
        cx.simulate_keystrokes("enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run("app.0".into())]);
    }

    #[gpui_kit::test]
    fn clicking_a_command_runs_it(cx: &mut TestAppContext) {
        let (_, said, cx) = palette(cx, commands(), 14);
        cx.run_until_parked();
        let row = cx.debug_bounds("palette-row-2").expect("quit is shown");
        cx.simulate_click(row.center(), Modifiers::none());
        assert_eq!(*said.borrow(), [PaletteEvent::Run("app.quit".into())]);
    }

    #[gpui_kit::test]
    fn new_commands_keep_what_is_typed(cx: &mut TestAppContext) {
        let (palette, _, cx) = palette(cx, commands(), 14);
        cx.simulate_keystrokes("q");
        palette.update(cx, |palette, cx| {
            let mut commands = commands();
            commands.push(Command::new("quit all", "app.quit-all"));
            palette.set_commands(commands, cx);
        });
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.query().to_string()),
            "q"
        );
        assert_eq!(shown(&palette, cx), ["app.quit", "app.quit-all"]);
    }
}
