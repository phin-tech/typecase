//! A command palette: a card listing the app's commands, narrowed by typing letters of a name, with the keyboard
//! held here until one runs or it's dismissed. From Microfiche's pickers, made general.
//!
//! It's the card alone, so the app places it, usually near the top of the window over what's there, and hears what
//! to run as a [`PaletteEvent`]. The commands can come straight from a leader tree with [`Command::from_leader`],
//! each showing its keys, and the app adds its own beside them.
//!
//! An app can give it more lists than its commands, each a [`Source`] chosen by the first character typed: `#` for
//! headings, `/` for notes. What a command carries is the app's own type, given back when it's chosen, and a source
//! can have keys of its own that act on the selected command, narrow to one kind of command, or hold commands
//! nested under others that Tab goes into. A source can be [searched](Source::searched) by the app instead, as a
//! query box is, with the palette showing its answers, its suggestions for the word being typed and the finished
//! words as chips.
//!
//! Keys: type to narrow the list, Up and Down (or `ctrl-p` and `ctrl-n`) move, Return runs, Escape or `ctrl-g`
//! dismisses. Tab goes into the selected command's nested ones, and Shift-Tab, or Backspace with nothing typed,
//! comes back out. Clicking a command runs it.

use std::ops::Range;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_leader::Binding;
use typecase_query::fuzzy_match;

/// How many commands show at once unless the app says otherwise.
const ROWS: usize = 14;
const WIDTH: Rems = rems(43.);
const CONTEXT: &str = "CommandPalette";

actions!(palette, [IntoNested, OutOfNested]);

/// Whether the palette's bindings are in, since they're bound once for the app.
struct Bound;

impl Global for Bound {}

/// Binds Tab and Shift-Tab to actions, as a window's root binds them to move focus and a key handler here would
/// never see them.
fn bind(cx: &mut App) {
    if !cx.has_global::<Bound>() {
        cx.set_global(Bound);
        cx.bind_keys([
            KeyBinding::new("tab", IntoNested, Some(CONTEXT)),
            KeyBinding::new("shift-tab", OutOfNested, Some(CONTEXT)),
        ]);
    }
}

/// Something the palette can run. What it carries, `T`, is the app's: an action's name by default, or anything the
/// app would rather have back, such as which Note to open.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Command<T = String> {
    /// What it's called in the list: `save`.
    pub label: String,
    /// What the app runs, which the palette never interprets: `file.save`.
    pub action: T,
    /// What it belongs to, shown beside it and matched as well: `file`.
    pub group: Option<String>,
    /// Its keys, as written beside it: `SPC f s` or `cmd-s`.
    pub shortcut: Option<String>,
    /// How far it's nested, from 0. The deeper commands straight after one are nested under it, as a Heading's
    /// subheadings are, and Tab goes into them.
    pub depth: usize,
    /// What sort of thing it is, for [`Source::narrow`]: `task`.
    pub kind: Option<String>,
}

impl<T> Command<T> {
    pub fn new(label: impl Into<String>, action: impl Into<T>) -> Self {
        Self {
            label: label.into(),
            action: action.into(),
            group: None,
            shortcut: None,
            depth: 0,
            kind: None,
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

    pub fn depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }

    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }
}

impl Command {
    /// Every action in a leader tree, in its order, with its keys after `SPC` as its shortcut and its groups'
    /// labels as its group.
    pub fn from_leader(root: &Binding) -> Vec<Command> {
        Self::from_leader_for("SPC", root)
    }

    /// [`Command::from_leader`] for a leader other than Space, written as its shortcuts start: `,`.
    pub fn from_leader_for(leader: &str, root: &Binding) -> Vec<Command> {
        root.entries()
            .into_iter()
            .map(|entry| {
                let shortcut = entry.shortcut(leader);
                let command = Command::new(entry.label, entry.name).shortcut(shortcut);
                if entry.groups.is_empty() {
                    command
                } else {
                    command.group(entry.groups.join(" › "))
                }
            })
            .collect()
    }
}

/// A key that acts on the selected command, written as gpui writes keys: `ctrl-d`, `cmd-shift-o`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    modifiers: Modifiers,
    key: String,
    written: String,
    label: String,
    action: String,
}

impl Key {
    fn new(written: &str, label: &str, action: &str) -> Self {
        let mut modifiers = Modifiers::default();
        let mut key = written;
        loop {
            let flag = match key.split_once('-') {
                Some(("ctrl", _)) => &mut modifiers.control,
                Some(("alt", _)) => &mut modifiers.alt,
                Some(("shift", _)) => &mut modifiers.shift,
                Some(("cmd", _)) => &mut modifiers.platform,
                Some(("fn", _)) => &mut modifiers.function,
                _ => break,
            };
            *flag = true;
            key = &key[key.find('-').unwrap_or(0) + 1..];
        }
        Self {
            modifiers,
            key: key.to_string(),
            written: written.to_string(),
            label: label.to_string(),
            action: action.to_string(),
        }
    }

    fn is(&self, keystroke: &Keystroke) -> bool {
        keystroke.key == self.key && keystroke.modifiers == self.modifiers
    }
}

/// One of the palette's lists, chosen by the first character typed, which isn't searched for: with `#` for
/// headings, `#intro` finds `Introduction`.
#[derive(Clone, Debug)]
pub struct Source<T = String> {
    prefix: Option<char>,
    title: String,
    commands: Vec<Command<T>>,
    keys: Vec<Key>,
    narrows: Vec<(char, String)>,
    /// Whether the app finds what's typed, rather than the palette matching its commands.
    searched: bool,
}

impl<T> Source<T> {
    /// The list shown once `prefix` is typed first, named `title` where it's typed.
    pub fn new(prefix: char, title: impl Into<String>, commands: Vec<Command<T>>) -> Self {
        Self::main(Some(prefix), title.into(), commands)
    }

    fn main(prefix: Option<char>, title: String, commands: Vec<Command<T>>) -> Self {
        Self {
            prefix,
            title,
            commands,
            keys: Vec::new(),
            narrows: Vec::new(),
            searched: false,
        }
    }

    /// Makes this a list the app finds for itself, as a query box's results. The palette says
    /// [`PaletteEvent::Query`] with what's typed after the prefix whenever it changes, shows the commands the app
    /// gives back with [`CommandPalette::set_commands`] in its order, and shows each finished word as a chip.
    pub fn searched(mut self) -> Self {
        self.searched = true;
        self
    }

    /// Makes `keys` say [`PaletteEvent::Key`] with `action` and the selected command, while this list shows.
    /// `label` is what the line under the list calls it: `ctrl-d done`. The palette's own keys come first.
    pub fn key(mut self, keys: &str, label: &str, action: &str) -> Self {
        self.keys.push(Key::new(keys, label, action));
        self
    }

    /// Typing `sigil` first, after the prefix, keeps only the commands of `kind`: with `@` for events, `!@lunch`
    /// finds only the events with `lunch`.
    pub fn narrow(mut self, sigil: char, kind: impl Into<String>) -> Self {
        self.narrows.push((sigil, kind.into()));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteEvent<T = String> {
    /// A command was chosen: what it carries.
    Run(T),
    /// One of a [`Source`]'s keys was pressed: its action, with the selected command's, if anything matches.
    Key {
        action: String,
        command: Option<T>,
    },
    /// What's typed into a [`Source::searched`] list changed, or it was chosen: what's typed after its prefix, for
    /// the app to find and show with [`CommandPalette::set_commands`].
    Query(String),
    /// The selection moved by a key, onto this command if anything matches, as when a preview should follow it.
    Moved(Option<T>),
    Dismissed,
}

/// A command that matches what's typed, and which letters of its label matched.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    index: usize,
    highlight: Vec<Range<usize>>,
}

/// The commands among `shown` matching `query`, and of `kind` if one is given, best first. With nothing typed, all
/// of them in the order given. A command matches by its label, its group or its shortcut, whichever does best, and
/// only its label is highlighted.
fn find<T>(
    query: &str,
    commands: &[Command<T>],
    shown: Range<usize>,
    kind: Option<&str>,
) -> Vec<Found> {
    let mut scored: Vec<_> = shown
        .filter_map(|index| {
            let command = &commands[index];
            if kind.is_some_and(|kind| command.kind.as_deref() != Some(kind)) {
                return None;
            }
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

/// The commands nested under the one at `index`: the deeper ones straight after it.
fn nested<T>(commands: &[Command<T>], index: usize) -> Range<usize> {
    let depth = commands[index].depth;
    let start = index + 1;
    let length = commands[start..]
        .iter()
        .take_while(|command| command.depth > depth)
        .count();
    start..start + length
}

/// A command gone into with Tab, with what to put back on coming out.
struct Scope {
    title: String,
    commands: Range<usize>,
    query: String,
    selected: usize,
}

/// A list of commands to run, narrowed by typing.
pub struct CommandPalette<T = String> {
    /// The lists, the first being the one shown when no other's prefix is typed.
    sources: Vec<Source<T>>,
    /// Which of `sources` is showing.
    active: usize,
    /// The commands gone into with Tab, innermost last.
    scopes: Vec<Scope>,
    query: String,
    /// The commands that match `query`, best first.
    found: Vec<Found>,
    selected: usize,
    /// The first of `found` showing, which moves to keep the selection in sight.
    top: usize,
    rows: usize,
    /// Why the last key did nothing, from the app, shown where the eye already is.
    notice: Option<String>,
    /// What the word being typed could become, from the app, with Tab taking the chosen one.
    suggestions: Vec<String>,
    /// Which of `suggestions` Tab takes.
    suggested: usize,
    /// What the app calls each finished word in a searched list, in order, shown on its chip in place of it.
    chips: Vec<String>,
    /// Lines under the list from the app, such as the start of what's selected.
    preview: Vec<String>,
    focus: FocusHandle,
    /// Gives focus back once it's dropped.
    _held: Subscription,
}

impl<T: 'static> EventEmitter<PaletteEvent<T>> for CommandPalette<T> {}

impl<T: Clone + 'static> CommandPalette<T> {
    /// Focuses the palette, showing every command. `title` names it at the start of the line typed into: `run`.
    pub fn new(
        title: &str,
        commands: Vec<Command<T>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind(cx);
        let focus = cx.focus_handle();
        let held = crate::overlay::hold_focus(&focus, window, cx);
        let mut palette = Self {
            sources: vec![Source::main(None, title.to_string(), commands)],
            active: 0,
            scopes: Vec::new(),
            query: String::new(),
            found: Vec::new(),
            selected: 0,
            top: 0,
            rows: ROWS,
            notice: None,
            suggestions: Vec::new(),
            suggested: 0,
            chips: Vec::new(),
            preview: Vec::new(),
            focus,
            _held: held,
        };
        palette.filter();
        palette
    }

    /// Shows at most `rows` commands at once, scrolling to keep the selected one in sight.
    pub fn with_rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    /// Adds a list chosen by typing its prefix first, replacing any with the same prefix.
    pub fn source(mut self, source: Source<T>) -> Self {
        self.sources.retain(|other| other.prefix != source.prefix);
        self.sources.push(source);
        self
    }

    /// [`Source::key`] for the commands shown when no prefix is typed.
    pub fn key(mut self, keys: &str, label: &str, action: &str) -> Self {
        self.sources[0].keys.push(Key::new(keys, label, action));
        self
    }

    /// [`Source::narrow`] for the commands shown when no prefix is typed.
    pub fn narrow(mut self, sigil: char, kind: impl Into<String>) -> Self {
        self.sources[0].narrows.push((sigil, kind.into()));
        self
    }

    /// [`Source::searched`] for the commands shown when no prefix is typed, as for a palette that's only a query
    /// box. The app finds what it opens with itself, since nothing is listening yet.
    pub fn searched(mut self) -> Self {
        self.sources[0].searched = true;
        self
    }

    /// Replaces what's typed, as when opening on a saved query, without saying [`PaletteEvent::Query`]: the app
    /// that typed it knows.
    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        self.scopes.clear();
        self.query = query.into();
        self.chips.clear();
        self.filter();
        cx.notify();
    }

    /// What's typed after the prefix of the list showing: what [`PaletteEvent::Query`] last said, in a searched
    /// list, for an app to check results that come in later are still wanted.
    pub fn search(&self) -> &str {
        self.searched_for().0
    }

    /// Adds to the commands of the list showing, as for results that come in later, keeping the selection.
    pub fn add_commands(&mut self, commands: Vec<Command<T>>, cx: &mut Context<Self>) {
        let mut all = std::mem::take(&mut self.sources[self.active].commands);
        all.extend(commands);
        self.set_commands(all, cx);
    }

    /// What the word being typed could become, shown under the line typed into. Tab takes the chosen one, and Left
    /// and Right choose. A new list starts on its first.
    pub fn set_suggestions(&mut self, suggestions: Vec<String>, cx: &mut Context<Self>) {
        if self.suggestions != suggestions {
            self.suggested = 0;
        }
        self.suggestions = suggestions;
        cx.notify();
    }

    /// What to call each finished word on its chip, in order, as `due before Friday` for `due:<fri`. A word with
    /// none shows as typed. They're forgotten when what's typed changes.
    pub fn set_chips(&mut self, chips: Vec<String>, cx: &mut Context<Self>) {
        self.chips = chips;
        cx.notify();
    }

    /// Lines shown under the list, such as the start of the selected Note. An empty list shows none.
    pub fn set_preview(&mut self, preview: Vec<String>, cx: &mut Context<Self>) {
        self.preview = preview;
        cx.notify();
    }

    /// Replaces the commands of the list showing, keeping what's typed and as close to the selection as it can.
    pub fn set_commands(&mut self, commands: Vec<Command<T>>, cx: &mut Context<Self>) {
        let selected = self.selected;
        let length = commands.len();
        self.sources[self.active].commands = commands;
        for scope in &mut self.scopes {
            scope.commands = scope.commands.start.min(length)..scope.commands.end.min(length);
        }
        self.filter();
        self.select(selected);
        cx.notify();
    }

    /// Replaces the name of the list showing.
    pub fn set_title(&mut self, title: impl Into<String>, cx: &mut Context<Self>) {
        self.sources[self.active].title = title.into();
        cx.notify();
    }

    /// Shows a few words under the list, such as why a key did nothing, until what's typed changes.
    pub fn set_notice(&mut self, notice: Option<String>, cx: &mut Context<Self>) {
        self.notice = notice;
        cx.notify();
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// What's typed, with any prefix.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The prefix of the list showing, or `None` for the commands shown without one.
    pub fn showing(&self) -> Option<char> {
        self.sources[self.active].prefix
    }

    /// The selected command, if anything matches.
    pub fn selected(&self) -> Option<&Command<T>> {
        let found = self.found.get(self.selected)?;
        Some(&self.commands()[found.index])
    }

    /// The commands showing, best first.
    pub fn shown(&self) -> Vec<&Command<T>> {
        self.found
            .iter()
            .map(|found| &self.commands()[found.index])
            .collect()
    }

    fn commands(&self) -> &[Command<T>] {
        &self.sources[self.active].commands
    }

    /// Shows the list the first character typed chooses. Gone into a command, what's typed only searches, so the
    /// list stays.
    fn choose_source(&mut self) {
        if !self.scopes.is_empty() {
            return;
        }
        let first = self.query.chars().next();
        self.active = self
            .sources
            .iter()
            .position(|source| source.prefix.is_some() && source.prefix == first)
            .unwrap_or(0);
    }

    fn is_searched(&self) -> bool {
        self.sources[self.active].searched
    }

    /// What's typed without the prefix or sigil that chose what shows, and the kind a sigil keeps.
    fn searched_for(&self) -> (&str, Option<&str>) {
        let source = &self.sources[self.active];
        let mut search = self.query.as_str();
        if let Some(prefix) = source.prefix
            && self.scopes.is_empty()
        {
            search = search.strip_prefix(prefix).unwrap_or(search);
        }
        if source.searched {
            return (search, None);
        }
        for (sigil, kind) in &source.narrows {
            if let Some(rest) = search.strip_prefix(*sigil) {
                return (rest, Some(kind));
            }
        }
        (search, None)
    }

    fn filter(&mut self) {
        self.choose_source();
        let shown = self
            .scopes
            .last()
            .map_or_else(|| 0..self.commands().len(), |scope| scope.commands.clone());
        self.found = if self.is_searched() {
            // The app found them, so they show as given.
            shown
                .map(|index| Found {
                    index,
                    highlight: Vec::new(),
                })
                .collect()
        } else {
            let (search, kind) = self.searched_for();
            find(search, self.commands(), shown, kind)
        };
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

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let was = self.selected;
        self.select(self.selected.saturating_add_signed(delta));
        if self.selected != was {
            cx.emit(PaletteEvent::Moved(
                self.selected().map(|command| command.action.clone()),
            ));
        }
    }

    /// The finished words of a searched list, and the one still being typed.
    fn words(&self) -> (Vec<&str>, &str) {
        typecase_query::typed_words(self.search())
    }

    /// Replaces the word being typed with the chosen suggestion, and finishes it unless it's a key waiting for its
    /// value, `due:`, or a folder waiting for what's in it, `essays/`.
    fn take_suggestion(&mut self, cx: &mut Context<Self>) {
        let Some(word) = self.suggestions.get(self.suggested).cloned() else {
            return;
        };
        let start = self.query.len() - self.words().1.len();
        self.query.truncate(start);
        self.query.push_str(&word);
        if !word.ends_with([':', '/']) {
            self.query.push(' ');
        }
        self.query_changed(cx);
    }

    /// Takes a finished word out of a searched list's query, as when its chip is clicked.
    fn remove_word(&mut self, index: usize, cx: &mut Context<Self>) {
        let (mut words, last) = self.words();
        if index >= words.len() {
            return;
        }
        words.remove(index);
        let mut text = words.join(" ");
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(last);
        let prefix = self.query.len() - self.search().len();
        self.query = format!("{}{text}", &self.query[..prefix]);
        self.query_changed(cx);
    }

    fn step_suggestion(&mut self, delta: isize) {
        let last = self.suggestions.len().saturating_sub(1);
        self.suggested = self.suggested.saturating_add_signed(delta).min(last);
    }

    /// Tab: takes a suggestion in a searched list that has one, or goes into the selected command.
    fn tab(&mut self, cx: &mut Context<Self>) {
        if self.is_searched() && !self.suggestions.is_empty() {
            self.take_suggestion(cx);
        } else {
            self.enter();
        }
    }

    fn run(&self, row: usize, cx: &mut Context<Self>) {
        if let Some(found) = self.found.get(row) {
            cx.emit(PaletteEvent::Run(
                self.commands()[found.index].action.clone(),
            ));
        }
    }

    /// Goes into the selected command's nested ones, if it has any.
    fn enter(&mut self) {
        let Some(found) = self.found.get(self.selected) else {
            return;
        };
        let commands = nested(self.commands(), found.index);
        if commands.is_empty() {
            return;
        }
        self.scopes.push(Scope {
            title: self.commands()[found.index].label.clone(),
            commands,
            query: std::mem::take(&mut self.query),
            selected: self.selected,
        });
        self.filter();
    }

    /// Comes back out of the command last gone into, with what was typed and selected there.
    fn leave(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            self.query = scope.query;
            self.filter();
            self.select(scope.selected);
        }
    }

    /// The keys that do something in the list showing, for the line under it.
    fn hint(&self) -> Option<String> {
        let source = &self.sources[self.active];
        let mut parts = Vec::new();
        if source.searched && !self.suggestions.is_empty() {
            parts.extend(["tab take".to_string(), "←→ choose".to_string()]);
        }
        if source.commands.iter().any(|command| command.depth > 0) {
            parts.extend(["tab into".to_string(), "shift-tab out".to_string()]);
        }
        parts.extend(
            source
                .keys
                .iter()
                .map(|key| format!("{} {}", key.written, key.label)),
        );
        parts.extend(
            source
                .narrows
                .iter()
                .map(|(sigil, kind)| format!("{sigil} {kind}")),
        );
        if self.active == 0 && self.scopes.is_empty() {
            parts.extend(
                self.sources
                    .iter()
                    .filter_map(|source| Some(format!("{} {}", source.prefix?, source.title))),
            );
        }
        (!parts.is_empty()).then(|| parts.join("  "))
    }

    /// What the line typed into is named: the list's title, then the commands gone into.
    fn title(&self) -> String {
        let source = &self.sources[self.active];
        std::iter::once(source.title.as_str())
            .chain(self.scopes.iter().map(|scope| scope.title.as_str()))
            .collect::<Vec<_>>()
            .join(" › ")
    }

    fn query_changed(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        self.chips.clear();
        let was = self.active;
        self.filter();
        if self.active != was {
            self.suggestions.clear();
            self.preview.clear();
        }
        if self.is_searched() {
            cx.emit(PaletteEvent::Query(self.search().to_string()));
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let control = keystroke.modifiers.control;
        match keystroke.key.as_str() {
            "escape" => cx.emit(PaletteEvent::Dismissed),
            "g" if control => cx.emit(PaletteEvent::Dismissed),
            "enter" => self.run(self.selected, cx),
            "down" => self.step(1, cx),
            "n" if control => self.step(1, cx),
            "up" => self.step(-1, cx),
            "p" if control => self.step(-1, cx),
            "left" if self.is_searched() => self.step_suggestion(-1),
            "right" if self.is_searched() => self.step_suggestion(1),
            "backspace" if self.query.is_empty() => self.leave(),
            "backspace" => {
                self.query.pop();
                self.query_changed(cx);
            }
            _ => {
                if let Some(key) = self.sources[self.active]
                    .keys
                    .iter()
                    .find(|key| key.is(keystroke))
                {
                    cx.emit(PaletteEvent::Key {
                        action: key.action.clone(),
                        command: self.selected().map(|command| command.action.clone()),
                    });
                } else if let Some(text) = &keystroke.key_char
                    && !control
                    && !keystroke.modifiers.platform
                {
                    self.query.push_str(text);
                    self.query_changed(cx);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, row: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let found = &self.found[row];
        let command = &self.commands()[found.index];
        let matched = HighlightStyle {
            color: Some(cx.theme().primary),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let label = StyledText::new(command.label.clone())
            .with_highlights(found.highlight.iter().map(|range| (range.clone(), matched)));
        let muted = cx.theme().muted_foreground;
        let has_nested = !nested(self.commands(), found.index).is_empty();
        let shortcut = match (command.shortcut.clone(), has_nested) {
            (Some(shortcut), true) => Some(format!("{shortcut} ›")),
            (None, true) => Some("›".to_string()),
            (shortcut, false) => shortcut,
        };
        div()
            .id(("palette-row", row))
            .debug_selector(move || format!("palette-row-{row}"))
            .flex()
            .justify_between()
            .gap_4()
            .px_3()
            .py_0p5()
            .cursor_pointer()
            .when(row == self.selected, |this| this.bg(cx.theme().selection))
            .on_click(cx.listener(move |palette, _, _, cx| palette.run(row, cx)))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .min_w_0()
                    // The middle goes, since a path is told by its end and a title by its start.
                    .child(shortened(div()).min_w_0().child(label))
                    .when_some(command.group.clone(), |this, group| {
                        this.child(div().flex_none().text_color(muted).child(group))
                    }),
            )
            .when_some(shortcut, |this, shortcut| {
                this.child(
                    // Keys stay whole; something longer, such as a path, leaves the label some of the row.
                    shortened(div())
                        .flex_none()
                        .max_w(relative(0.6))
                        .text_color(muted)
                        .child(shortcut),
                )
            })
    }
}

/// One line, without its middle if there isn't room for all of it.
fn shortened(text: Div) -> Div {
    text.overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis_middle()
}

impl<T: Clone + 'static> Render for CommandPalette<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let end = (self.top + self.rows).min(self.found.len());
        let rows: Vec<_> = (self.top..end).map(|row| self.row(row, cx)).collect();
        let empty = rows.is_empty();
        let muted = cx.theme().muted_foreground;
        let selection = cx.theme().selection;
        let searched = self.is_searched();
        // A searched list shows its finished words as chips, and only the word being typed as text.
        let (chips, typed): (Vec<_>, String) = if searched {
            let (words, last) = self.words();
            let chips = words
                .iter()
                .enumerate()
                .map(|(index, word)| {
                    let label = self
                        .chips
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| word.to_string());
                    div()
                        .id(("palette-chip", index))
                        .debug_selector(move || format!("palette-chip-{index}"))
                        .flex()
                        .gap_1()
                        .px_2()
                        .rounded_md()
                        .bg(selection)
                        .cursor_pointer()
                        .child(label)
                        .child("×")
                        .on_click(cx.listener(move |palette, _, _, cx| {
                            palette.remove_word(index, cx);
                            cx.notify();
                        }))
                })
                .collect();
            (chips, last.to_string())
        } else {
            (Vec::new(), self.query.clone())
        };
        let suggestions: Vec<_> = if searched {
            self.suggestions
                .iter()
                .enumerate()
                .map(|(index, word)| {
                    div()
                        .px_1()
                        .rounded_sm()
                        .when(index == self.suggested, |this| this.bg(selection))
                        .child(word.clone())
                })
                .collect()
        } else {
            Vec::new()
        };
        let footer = |text: String| {
            div()
                .px_3()
                .py_1()
                .border_t_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(muted)
                .child(text)
        };
        div()
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(|palette, _: &IntoNested, _, cx| {
                palette.tab(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|palette, _: &OutOfNested, _, cx| {
                palette.leave();
                cx.notify();
            }))
            .w(crate::overlay::fitting(WIDTH, window))
            .debug_selector(|| "palette".into())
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
                    .flex_wrap()
                    .child(div().text_color(muted).child(self.title()))
                    .children(chips)
                    .child(div().min_w_0().child(typed)),
            )
            .when(!suggestions.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .text_color(muted)
                        .children(suggestions),
                )
            })
            .child(div().py_1().flex().flex_col().children(rows))
            .when(empty && !(searched && self.search().is_empty()), |this| {
                this.child(div().px_3().pb_2().text_color(muted).child("nothing found"))
            })
            .when(!self.preview.is_empty(), |this| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .text_color(muted)
                        .children(self.preview.iter().map(|line| div().child(line.clone()))),
                )
            })
            .when_some(self.notice.clone(), |this, notice| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(notice),
                )
            })
            .when_some(self.hint(), |this, hint| this.child(footer(hint)))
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

    use super::{Command, CommandPalette, PaletteEvent, Source, find};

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

    type Said<T = String> = Rc<RefCell<Vec<PaletteEvent<T>>>>;

    /// A focused palette made by `make`, and everything it says.
    fn open<T: Clone + 'static>(
        cx: &mut TestAppContext,
        make: impl FnOnce(&mut gpui_kit::Window, &mut Context<CommandPalette<T>>) -> CommandPalette<T>
        + 'static,
    ) -> (Entity<CommandPalette<T>>, Said<T>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let made = Rc::new(RefCell::new(None));
        let kept = made.clone();
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let palette = cx.new(|cx| make(window, cx));
            cx.subscribe(&palette, move |_, _, event: &PaletteEvent<T>, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
            *kept.borrow_mut() = Some(palette.clone());
            Root::new(palette, window, cx)
        });
        let palette = made.borrow_mut().take().unwrap();
        (palette, said, cx)
    }

    /// What was run, leaving out the selection moving.
    fn runs<T: Clone>(said: &Said<T>) -> Vec<PaletteEvent<T>> {
        said.borrow()
            .iter()
            .filter(|event| matches!(event, PaletteEvent::Run(_)))
            .cloned()
            .collect()
    }

    /// A focused palette of `commands` showing `rows` at once, and everything it says.
    fn palette(
        cx: &mut TestAppContext,
        commands: Vec<Command>,
        rows: usize,
    ) -> (Entity<CommandPalette>, Said, &mut VisualTestContext) {
        open(cx, move |window, cx| {
            CommandPalette::new("run", commands, window, cx).with_rows(rows)
        })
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
        let found = find("plt", &commands, 0..commands.len(), None);
        assert_eq!(found.len(), 1);
        assert_eq!(commands[found[0].index].action, "app.palette");
        // `p`, then `l`, then the `t` of `palette`: "show palette".
        assert_eq!(found[0].highlight, [5..6, 7..8, 9..10]);
    }

    #[test]
    fn a_group_or_shortcut_finds_a_command_without_highlighting_it() {
        let commands = commands();
        let found = find("file", &commands, 0..commands.len(), None);
        let actions: Vec<_> = found
            .iter()
            .map(|found| commands[found.index].action.as_str())
            .collect();
        assert_eq!(actions, ["file.save", "file.open"]);
        assert!(found[0].highlight.is_empty());
        let found = find("fs", &commands, 0..commands.len(), None);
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
        assert_eq!(runs(&said), [PaletteEvent::Run("app.quit".into())]);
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
        assert_eq!(runs(&said), [PaletteEvent::Run("app.0".into())]);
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

    /// What an app might carry instead of an action's name.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Target {
        Action(&'static str),
        Heading(usize),
        Task(usize),
        Event(usize),
    }

    fn headings() -> Vec<Command<Target>> {
        vec![
            Command::new("Introduction", Target::Heading(0)),
            Command::new("Background", Target::Heading(1)).depth(1),
            Command::new("Earlier work", Target::Heading(2)).depth(2),
            Command::new("Method", Target::Heading(3)).depth(1),
            Command::new("Results", Target::Heading(4)),
        ]
    }

    fn agenda() -> Vec<Command<Target>> {
        vec![
            Command::new("pay rent", Target::Task(0)).kind("task"),
            Command::new("lunch with Ana", Target::Event(0)).kind("event"),
            Command::new("plan lunch", Target::Task(1)).kind("task"),
        ]
    }

    /// Commands, with headings under `#` and an agenda under `!`.
    fn launcher(
        cx: &mut TestAppContext,
    ) -> (
        Entity<CommandPalette<Target>>,
        Said<Target>,
        &mut VisualTestContext,
    ) {
        open(cx, |window, cx| {
            let commands = vec![
                Command::new("save", Target::Action("file.save")),
                Command::new("quit", Target::Action("app.quit")),
            ];
            CommandPalette::new("run", commands, window, cx)
                .source(Source::new('#', "headings", headings()).key("ctrl-l", "link here", "link"))
                .source(
                    Source::new('!', "agenda", agenda())
                        .narrow('!', "task")
                        .narrow('@', "event")
                        .key("ctrl-d", "done", "task.done"),
                )
        })
    }

    fn labels<T: Clone + 'static>(
        palette: &Entity<CommandPalette<T>>,
        cx: &mut VisualTestContext,
    ) -> Vec<String> {
        palette.read_with(cx, |palette, _| {
            palette
                .shown()
                .iter()
                .map(|command| command.label.clone())
                .collect()
        })
    }

    #[gpui_kit::test]
    fn a_prefix_chooses_a_source_and_is_not_searched_for(cx: &mut TestAppContext) {
        let (palette, said, cx) = launcher(cx);
        assert_eq!(labels(&palette, cx), ["save", "quit"]);
        cx.simulate_input("#");
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.showing()),
            Some('#')
        );
        assert_eq!(labels(&palette, cx).len(), 5);
        cx.simulate_input("res");
        assert_eq!(labels(&palette, cx), ["Results"]);
        cx.simulate_keystrokes("enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run(Target::Heading(4))]);
        cx.simulate_keystrokes("backspace backspace backspace backspace");
        assert_eq!(palette.read_with(cx, |palette, _| palette.showing()), None);
        assert_eq!(labels(&palette, cx), ["save", "quit"]);
    }

    #[gpui_kit::test]
    fn a_sources_keys_act_on_the_selected_command_only_there(cx: &mut TestAppContext) {
        let (palette, said, cx) = launcher(cx);
        cx.simulate_keystrokes("ctrl-d");
        assert!(said.borrow().is_empty(), "ctrl-d is the agenda's");
        cx.simulate_input("!");
        cx.simulate_keystrokes("down ctrl-d");
        assert_eq!(
            *said.borrow(),
            [
                PaletteEvent::Moved(Some(Target::Event(0))),
                PaletteEvent::Key {
                    action: "task.done".into(),
                    command: Some(Target::Event(0)),
                },
            ]
        );
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.query().to_string()),
            "!"
        );
    }

    #[gpui_kit::test]
    fn a_sigil_narrows_to_one_kind(cx: &mut TestAppContext) {
        let (palette, _, cx) = launcher(cx);
        cx.simulate_input("!lunch");
        assert_eq!(
            labels(&palette, cx).len(),
            2,
            "after the prefix, both kinds"
        );
        cx.simulate_keystrokes("backspace backspace backspace backspace backspace");
        cx.simulate_input("@lunch");
        assert_eq!(labels(&palette, cx), ["lunch with Ana"]);
        cx.simulate_keystrokes("backspace backspace backspace backspace backspace backspace");
        cx.simulate_input("!lunch");
        assert_eq!(labels(&palette, cx), ["plan lunch"]);
    }

    #[gpui_kit::test]
    fn tab_goes_into_nested_commands_and_back_out(cx: &mut TestAppContext) {
        let (palette, said, cx) = launcher(cx);
        cx.simulate_input("#intro");
        cx.simulate_keystrokes("tab");
        assert_eq!(
            labels(&palette, cx),
            ["Background", "Earlier work", "Method"]
        );
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.title()),
            "headings › Introduction"
        );
        cx.simulate_input("meth");
        assert_eq!(labels(&palette, cx), ["Method"]);
        cx.simulate_keystrokes("backspace backspace backspace backspace");
        cx.simulate_keystrokes("tab");
        assert_eq!(labels(&palette, cx), ["Earlier work"], "and deeper");
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(labels(&palette, cx).len(), 3);
        cx.simulate_keystrokes("backspace");
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.query().to_string()),
            "#intro"
        );
        assert_eq!(labels(&palette, cx), ["Introduction"]);
        cx.simulate_keystrokes("tab tab");
        assert_eq!(
            labels(&palette, cx),
            ["Earlier work"],
            "a command with nothing nested stays as it is"
        );
        cx.simulate_keystrokes("tab enter");
        assert_eq!(*said.borrow(), [PaletteEvent::Run(Target::Heading(2))]);
    }

    #[gpui_kit::test]
    fn the_line_under_the_list_says_what_keys_do(cx: &mut TestAppContext) {
        let (palette, _, cx) = launcher(cx);
        let hint = |palette: &Entity<CommandPalette<Target>>, cx: &mut VisualTestContext| {
            palette.read_with(cx, |palette, _| palette.hint())
        };
        assert_eq!(hint(&palette, cx).as_deref(), Some("# headings  ! agenda"));
        cx.simulate_input("#");
        assert_eq!(
            hint(&palette, cx).as_deref(),
            Some("tab into  shift-tab out  ctrl-l link here")
        );
        cx.simulate_keystrokes("backspace");
        cx.simulate_input("!");
        assert_eq!(
            hint(&palette, cx).as_deref(),
            Some("ctrl-d done  ! task  @ event")
        );
    }

    #[gpui_kit::test]
    fn a_notice_lasts_until_what_is_typed_changes(cx: &mut TestAppContext) {
        let (palette, _, cx) = launcher(cx);
        palette.update(cx, |palette, cx| {
            palette.set_notice(Some("already done".into()), cx);
        });
        cx.simulate_keystrokes("down");
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.notice().map(str::to_string)),
            Some("already done".into())
        );
        cx.simulate_input("q");
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.notice().map(str::to_string)),
            None
        );
    }

    #[gpui_kit::test]
    fn new_commands_replace_the_list_showing(cx: &mut TestAppContext) {
        let (palette, _, cx) = launcher(cx);
        cx.simulate_input("!");
        palette.update(cx, |palette, cx| {
            let mut agenda = agenda();
            agenda.remove(0);
            palette.set_commands(agenda, cx);
        });
        assert_eq!(labels(&palette, cx), ["lunch with Ana", "plan lunch"]);
        cx.simulate_keystrokes("backspace");
        assert_eq!(
            labels(&palette, cx),
            ["save", "quit"],
            "the others are as they were"
        );
    }

    /// Commands, with a query box under `?` that finds the commands whose label has every finished word.
    fn query_box(
        cx: &mut TestAppContext,
    ) -> (
        Entity<CommandPalette<Target>>,
        Said<Target>,
        &mut VisualTestContext,
    ) {
        open(cx, |window, cx| {
            let commands = vec![Command::new("save", Target::Action("file.save"))];
            CommandPalette::new("run", commands, window, cx).source(
                Source::new('?', "query", Vec::new()).searched().key(
                    "ctrl-l",
                    "insert",
                    "query.insert",
                ),
            )
        })
    }

    fn queries<T: Clone>(said: &Said<T>) -> Vec<String> {
        said.borrow()
            .iter()
            .filter_map(|event| match event {
                PaletteEvent::Query(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn a_searched_source_asks_the_app_and_shows_its_answer_as_given(cx: &mut TestAppContext) {
        let (palette, said, cx) = query_box(cx);
        cx.simulate_input("?due");
        assert_eq!(queries(&said), ["", "d", "du", "due"]);
        assert!(
            labels(&palette, cx).is_empty(),
            "nothing until the app answers"
        );
        palette.update(cx, |palette, cx| {
            assert_eq!(palette.search(), "due");
            palette.set_commands(
                vec![
                    Command::new("pay rent", Target::Task(0)),
                    Command::new("water plants", Target::Task(1)),
                ],
                cx,
            );
        });
        assert_eq!(
            labels(&palette, cx),
            ["pay rent", "water plants"],
            "not matched again by the palette"
        );
        cx.simulate_keystrokes("down");
        palette.update(cx, |palette, cx| {
            palette.add_commands(vec![Command::new("lunch", Target::Event(0))], cx);
        });
        assert_eq!(labels(&palette, cx).len(), 3);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            runs(&said),
            [PaletteEvent::Run(Target::Task(1))],
            "the selection stayed"
        );
        cx.simulate_keystrokes("backspace backspace backspace backspace");
        assert_eq!(
            labels(&palette, cx),
            ["save"],
            "without the prefix, the commands"
        );
        assert_eq!(queries(&said).len(), 7, "and leaving says nothing");
    }

    #[gpui_kit::test]
    fn moving_the_selection_says_where_to(cx: &mut TestAppContext) {
        let (palette, said, cx) = query_box(cx);
        cx.simulate_input("?");
        palette.update(cx, |palette, cx| {
            palette.set_commands(
                vec![
                    Command::new("one", Target::Task(0)),
                    Command::new("two", Target::Task(1)),
                ],
                cx,
            );
            palette.set_preview(vec!["- [ ] two".into()], cx);
        });
        said.borrow_mut().clear();
        cx.simulate_keystrokes("down down up");
        assert_eq!(
            *said.borrow(),
            [
                PaletteEvent::Moved(Some(Target::Task(1))),
                PaletteEvent::Moved(Some(Target::Task(0))),
            ],
            "nothing at the end, where it doesn't move"
        );
    }

    #[gpui_kit::test]
    fn tab_takes_the_chosen_suggestion(cx: &mut TestAppContext) {
        let (palette, said, cx) = query_box(cx);
        let query = |palette: &Entity<CommandPalette<Target>>, cx: &mut VisualTestContext| {
            palette.read_with(cx, |palette, _| palette.query().to_string())
        };
        cx.simulate_input("?is:open d");
        palette.update(cx, |palette, cx| {
            palette.set_suggestions(vec!["due:".into(), "done".into()], cx);
        });
        assert_eq!(
            palette
                .read_with(cx, |palette, _| palette.hint())
                .as_deref(),
            Some("tab take  ←→ choose  ctrl-l insert")
        );
        cx.simulate_keystrokes("tab");
        assert_eq!(
            query(&palette, cx),
            "?is:open due:",
            "a key waits for its value"
        );
        palette.update(cx, |palette, cx| {
            palette.set_suggestions(vec!["due:<fri".into(), "due:>today".into()], cx);
        });
        cx.simulate_keystrokes("right right left right tab");
        assert_eq!(query(&palette, cx), "?is:open due:>today ");
        assert_eq!(
            queries(&said).last().map(String::as_str),
            Some("is:open due:>today ")
        );
        cx.simulate_keystrokes("ctrl-l");
        assert!(said.borrow().contains(&PaletteEvent::Key {
            action: "query.insert".into(),
            command: None,
        }));
    }

    #[gpui_kit::test]
    fn a_folder_taken_by_tab_waits_for_what_is_in_it(cx: &mut TestAppContext) {
        let (palette, _, cx) = query_box(cx);
        cx.simulate_input("?es");
        palette.update(cx, |palette, cx| {
            palette.set_suggestions(vec!["essays/".into()], cx);
        });
        cx.simulate_keystrokes("tab");
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.query().to_string()),
            "?essays/"
        );
    }

    #[gpui_kit::test]
    fn finished_words_are_chips_named_by_the_app_and_clicking_one_removes_it(
        cx: &mut TestAppContext,
    ) {
        let (palette, said, cx) = query_box(cx);
        cx.simulate_input("?is:open \"good first\" due:<fri lun");
        palette.update(cx, |palette, cx| {
            assert_eq!(
                palette.words(),
                (vec!["is:open", "\"good first\"", "due:<fri"], "lun")
            );
            palette.set_chips(vec!["open".into(), "good first".into()], cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("palette-chip-2").is_some(), "three chips");
        let chip = cx
            .debug_bounds("palette-chip-1")
            .expect("a chip for the phrase");
        cx.simulate_click(chip.center(), Modifiers::none());
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.query().to_string()),
            "?is:open due:<fri lun"
        );
        assert_eq!(
            queries(&said).last().map(String::as_str),
            Some("is:open due:<fri lun")
        );
        assert!(
            palette.read_with(cx, |palette, _| palette.chips.is_empty()),
            "names are the app's to give again"
        );
    }

    #[gpui_kit::test]
    fn a_palette_can_be_only_a_query_box_opened_on_a_query(cx: &mut TestAppContext) {
        let (palette, said, cx) = open(cx, |window, cx| {
            let mut palette =
                CommandPalette::<Target>::new("query", Vec::new(), window, cx).searched();
            palette.set_query("+home ", cx);
            palette
        });
        assert!(said.borrow().is_empty(), "the app that set it knows");
        assert_eq!(
            palette.read_with(cx, |palette, _| palette.search().to_string()),
            "+home "
        );
        cx.simulate_input("x");
        assert_eq!(queries(&said), ["+home x"]);
    }

    /// How wide a palette is in a window `width` across, and how wide it would like to be, listing one short command and one longer than any window here.
    fn width_in(width: f32, cx: &mut TestAppContext) -> (gpui_kit::Pixels, gpui_kit::Pixels) {
        let path =
            "projects/a-rather-long-folder/another-folder/a-very-long-note-name.fiche".repeat(3);
        let (_, _, cx) = open::<String>(cx, move |window, cx| {
            let commands = vec![
                Command::new("save", "file.save".to_string()),
                Command::new(path.clone(), "open".to_string()).shortcut(path),
            ];
            CommandPalette::new("find note", commands, window, cx)
        });
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(600.)));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let palette = cx.debug_bounds("palette").unwrap();
        let row = cx.debug_bounds("palette-row-1").unwrap();
        assert!(row.left() >= palette.left() && row.right() <= palette.right());
        let wanted = cx.update(|window, _| super::WIDTH.to_pixels(window.rem_size()));
        (palette.size.width, wanted)
    }

    #[gpui_kit::test]
    fn it_fits_a_narrow_window_however_long_a_command_is(cx: &mut TestAppContext) {
        let (width, _) = width_in(320., cx);
        assert!(width < gpui_kit::px(320.), "{width:?}");
    }

    #[gpui_kit::test]
    fn it_keeps_its_width_in_a_wide_window_however_long_a_command_is(cx: &mut TestAppContext) {
        let (width, wanted) = width_in(1200., cx);
        assert_eq!(width, wanted);
    }
}
