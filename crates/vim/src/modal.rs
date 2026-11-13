use std::sync::Arc;

use crate::command::ITEM;
use crate::keymap::{Keymap, Preset, Step};
use crate::motion::{
    fold_end, visible_at_or_above, visible_line, word_backward, word_end_in_line, word_forward,
};
use crate::{
    Buffer, Command, ExCommand, Key, Leader, LeaderBinding, LeaderMenu, LeaderPress, Mode, Motion,
    Operator, Reader, Restructure, Structure, TextObject, ex,
};

/// Counts this large are mistakes, and motions would just stop at the edge anyway.
const MAX_COUNT: usize = 99_999;

/// Something for the host to carry out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Ex(ExCommand),
    /// A leader action that isn't a [`Command`], by name.
    Action(String),
    /// The same for a selection of whole lines, as `(first, last)`, which ended with it.
    ActionOnLines(String, (usize, usize)),
    /// A short message for the user.
    Notice(String),
    /// A request for the rendered view, with how many times to carry it out.
    Reader(Reader, usize),
}

/// What `y`, `d` and `c` last took, for `p`. `lines` pastes as whole lines.
#[derive(Clone, Debug, Default)]
struct Register {
    text: String,
    lines: bool,
}

/// Where a selection started. The cursor is its other end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    anchor: (usize, usize),
    lines: bool,
}

/// One press of `ai`, as `(first, last)` lines, so `-` can go back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Widened {
    from: (usize, usize),
    to: (usize, usize),
}

/// Lines picked up to move, and the gaps they could go into.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Placing {
    first: usize,
    last: usize,
    gaps: Vec<usize>,
    at: usize,
}

/// What Placing has to show: the lines `first..=last`, and that they'd go before `gap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Placement {
    pub first: usize,
    pub last: usize,
    pub gap: usize,
}

/// A selection as drawn: `(line, column)` ends with `end` exclusive, and whether the cursor
/// is at the start rather than the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SelectionSpan {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub reversed: bool,
}

/// The modal state machine. It holds no text, so any [`Buffer`] can sit under it.
#[derive(Clone, Debug)]
pub struct Modal {
    mode: Mode,
    /// Column that vertical motion returns to after crossing a shorter line.
    goal_column: usize,
    /// The keys of an unfinished sequence, such as the `d` of `dd`.
    pending: Vec<Key>,
    keymap: Arc<Keymap>,
    /// Helix's Select mode, which stretches the selection rather than replacing it.
    selecting: bool,
    command_line: String,
    leader: Leader,
    /// What the text is made of, if the host knows.
    structure: Option<Structure>,
    selection: Option<Selection>,
    /// How the selection got as wide as it is.
    widened: Vec<Widened>,
    placing: Option<Placing>,
    /// True while the rendered view is up, even with the leader menu over it.
    reading: bool,
    /// The count being typed, such as the `3` in `3j`.
    count: Option<usize>,
    /// The count for the command now running.
    active_count: Option<usize>,
    register: Register,
    /// True while the command line is reading a `/` search.
    searching: bool,
    last_search: String,
}

impl Default for Modal {
    fn default() -> Self {
        Self {
            mode: Mode::Normal,
            goal_column: 0,
            pending: Vec::new(),
            keymap: Arc::default(),
            selecting: false,
            command_line: String::new(),
            leader: Leader::default(),
            structure: None,
            selection: None,
            widened: Vec::new(),
            placing: None,
            reading: false,
            count: None,
            active_count: None,
            register: Register::default(),
            searching: false,
            last_search: String::new(),
        }
    }
}

impl Modal {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// What has been typed after `:`, while the command line is open.
    pub fn command_line(&self) -> Option<&str> {
        (self.mode == Mode::CommandLine).then_some(self.command_line.as_str())
    }

    /// A fresh state machine with the same keys, leader tree and structure, for newly
    /// loaded text.
    pub fn with_leader_of(other: &Self) -> Self {
        Self {
            keymap: other.keymap.clone(),
            leader: {
                let mut leader = other.leader.clone();
                leader.close();
                leader
            },
            structure: other.structure,
            reading: other.reading,
            mode: if other.reading {
                Mode::Reading
            } else {
                Mode::Normal
            },
            ..Self::default()
        }
    }

    /// Opens the command line with `text` already typed, such as the start of a command the
    /// host defines. Submitting it comes back as an [`ExCommand`].
    pub fn prompt(&mut self, text: &str) {
        self.pending.clear();
        self.mode = Mode::CommandLine;
        self.searching = false;
        self.command_line = text.to_string();
    }

    /// The character shown before the command line: `:` or `/`.
    pub fn command_prompt(&self) -> char {
        if self.searching { '/' } else { ':' }
    }

    /// Sets which keys mean what. Any half-typed sequence and any selection are dropped,
    /// since a selection means something different from one keymap to the next.
    pub fn set_keymap(&mut self, keymap: Arc<Keymap>) {
        self.keymap = keymap;
        self.pending.clear();
        self.selection = None;
        self.selecting = false;
        if self.is_visual() {
            self.mode = self.resting_mode();
        }
    }

    pub fn preset(&self) -> Preset {
        self.keymap.kind()
    }

    fn is_helix(&self) -> bool {
        self.keymap.kind() == Preset::Helix
    }

    /// Sets the tree behind the leader key. Without one, the leader key does nothing.
    pub fn set_leader(&mut self, root: LeaderBinding) {
        self.leader.set_root(root);
    }

    /// Sets what structural commands and text objects use. Without one, they do nothing.
    pub fn set_structure(&mut self, structure: Structure) {
        self.structure = Some(structure);
    }

    /// The which-key panel's contents, while the leader menu is open.
    pub fn leader_menu(&self) -> Option<LeaderMenu> {
        if self.mode != Mode::Leader {
            return None;
        }
        self.leader.menu()
    }

    fn close_leader(&mut self) {
        self.mode = self.resting_mode();
        self.leader.close();
    }

    /// The mode to return to. In Vim that's Visual while there's still a selection; Helix
    /// keeps a selection in Normal mode, and is Visual only while it's stretching one.
    fn resting_mode(&self) -> Mode {
        if self.is_helix() {
            return match () {
                () if self.selecting => Mode::Visual,
                () if self.reading => Mode::Reading,
                () => Mode::Normal,
            };
        }
        match self.selection {
            Some(Selection { lines: true, .. }) => Mode::VisualLine,
            Some(Selection { lines: false, .. }) => Mode::Visual,
            None if self.reading => Mode::Reading,
            None => Mode::Normal,
        }
    }

    /// What's being placed, while keys are choosing where it goes.
    pub fn placement(&self) -> Option<Placement> {
        let placing = self.placing.as_ref()?;
        Some(Placement {
            first: placing.first,
            last: placing.last,
            gap: placing.gaps[placing.at],
        })
    }

    /// Whether the rendered view is up.
    pub fn is_reading(&self) -> bool {
        self.reading
    }

    fn is_visual(&self) -> bool {
        matches!(self.mode, Mode::Visual | Mode::VisualLine)
    }

    fn end_selection(&mut self, buffer: &mut impl Buffer) {
        self.selection = None;
        self.selecting = false;
        if self.is_visual() {
            self.mode = Mode::Normal;
        }
        self.settle(buffer);
    }

    /// The selection to draw, if there is one.
    pub fn selection(&self, buffer: &impl Buffer) -> Option<SelectionSpan> {
        let selection = self.selection?;
        let head = buffer.cursor();
        let (first, last) = (selection.anchor.min(head), selection.anchor.max(head));
        let (start, end) = if selection.lines {
            let end = fold_end(buffer, last.0);
            ((first.0, 0), (end, buffer.line_len(end)))
        } else {
            (first, (last.0, (last.1 + 1).min(buffer.line_len(last.0))))
        };
        Some(SelectionSpan {
            start,
            end,
            reversed: head < selection.anchor,
        })
    }

    /// Ends the selection, returning the whole lines it covered.
    fn take_selected_lines(&mut self, buffer: &mut impl Buffer) -> Option<(usize, usize)> {
        let span = self.selection(buffer)?;
        self.selection = None;
        self.selecting = false;
        if self.is_visual() {
            self.mode = Mode::Normal;
        }
        Some((span.start.0, span.end.0))
    }

    /// Pastes text from outside at the cursor, replacing any selection. Replacing whole
    /// lines pastes as whole lines.
    pub fn paste_text(&mut self, text: String, buffer: &mut impl Buffer) {
        if self.mode == Mode::CommandLine {
            self.command_line
                .push_str(text.lines().next().unwrap_or_default().trim_end());
            return;
        }
        let span = self.selection(buffer);
        let lines = self.selection.is_some_and(|selection| selection.lines);
        // Deleting up to the end of a line leaves the cursor on what came before it.
        let after = !lines && span.is_some_and(|span| span.end.1 == buffer.line_len(span.end.0));
        self.operate_selection(Operator::Delete, buffer);
        self.register = Register { text, lines };
        self.active_count = None;
        self.paste(after, buffer);
    }

    /// Whether `key` means anything right now, so other keys can be left to the host.
    pub fn binds(&self, key: Key) -> bool {
        !matches!(
            self.keymap.resolve(self.mode, &self.pending, key),
            Step::Ignore
        )
    }

    /// Returns anything for the host to carry out.
    pub fn handle_key(&mut self, key: Key, buffer: &mut impl Buffer) -> Option<Output> {
        if (matches!(self.mode, Mode::Normal | Mode::Reading) || self.is_visual())
            && let Key::Char(c) = key
            && let Some(digit) = c.to_digit(10)
            // A count under way takes every digit. Otherwise a digit is a count only where
            // it isn't a key, as `0` is, or the next key of the sequence, as in `d0`.
            && (self.count.is_some()
                || digit > 0 && !self.keymap.is_bound(self.mode, &[&self.pending[..], &[key]].concat()))
        {
            let count = self.count.unwrap_or(0) * 10 + digit as usize;
            self.count = Some(count.min(MAX_COUNT));
            return None;
        }
        let pending = std::mem::take(&mut self.pending);
        match self.keymap.resolve(self.mode, &pending, key) {
            Step::Run(command) => {
                self.active_count = self.count.take();
                self.run(command, buffer)
            }
            Step::Action(name) => {
                self.count = None;
                Some(Output::Action(name))
            }
            Step::Await => {
                self.pending = pending;
                self.pending.push(key);
                None
            }
            Step::Ignore => {
                self.count = None;
                None
            }
        }
    }

    /// Runs a command, repeating those a count simply repeats.
    fn run(&mut self, command: Command, buffer: &mut impl Buffer) -> Option<Output> {
        let repeats = matches!(
            command,
            Command::MoveLeft
                | Command::MoveRight
                | Command::MoveUp
                | Command::MoveDown
                | Command::WordForward
                | Command::WordBackward
                | Command::Undo
                | Command::Redo
                | Command::SearchNext
                | Command::SearchPrevious
                | Command::NextHeading
                | Command::PreviousHeading
                | Command::SelectWordForward
                | Command::SelectWordBackward
                | Command::SelectLine
        ) || self.selection.is_none()
            && matches!(
                command,
                Command::Restructure(
                    Restructure::MoveUp
                        | Restructure::MoveDown
                        | Restructure::Promote
                        | Restructure::Demote
                )
            );
        let times = if repeats {
            self.active_count.unwrap_or(1)
        } else {
            1
        };
        let mut output = None;
        for _ in 0..times {
            output = self.execute(command, buffer).or(output);
        }
        output
    }

    pub fn execute(&mut self, command: Command, buffer: &mut impl Buffer) -> Option<Output> {
        // Shortcuts arrive here in any mode, and the gaps are only true of the text as it was.
        if self.placing.is_some()
            && !matches!(
                command,
                Command::PlaceUp
                    | Command::PlaceDown
                    | Command::PlaceConfirm
                    | Command::PlaceCancel
            )
        {
            return None;
        }
        // In Helix a selection stays put in Normal mode until a key moves away from it.
        if self.is_helix() && self.mode == Mode::Normal && drops_selection(command) {
            self.selection = None;
        }
        let (line, column) = buffer.cursor();
        match command {
            Command::MoveLeft => self.move_to(line, column.saturating_sub(1), buffer),
            Command::MoveRight => self.move_to(line, column + 1, buffer),
            Command::MoveUp => self.move_vertically(-1, buffer),
            Command::MoveDown => self.move_vertically(1, buffer),
            Command::WordForward => {
                let (line, column) = word_forward(buffer, line, column);
                self.move_to(line, column, buffer);
            }
            Command::WordBackward => {
                let (line, column) = word_backward(buffer, line, column);
                self.move_to(line, column, buffer);
            }
            Command::LineStart => self.move_to(line, 0, buffer),
            Command::LineEnd => {
                self.place(line, usize::MAX, buffer);
                self.goal_column = usize::MAX;
            }
            Command::GoToTop => self.move_to(0, 0, buffer),
            Command::GoToBottom => {
                let target = match self.active_count {
                    Some(count) => count.min(buffer.line_count()) - 1,
                    None => buffer.line_count() - 1,
                };
                self.move_to(visible_at_or_above(buffer, target), 0, buffer);
            }
            Command::EnterInsert | Command::AppendAfterCursor
                if let Some(span) = self.selection(buffer) =>
            {
                // Typing goes in at whichever side of the selection was asked for.
                self.end_selection(buffer);
                self.mode = Mode::Insert;
                let (line, column) = if command == Command::EnterInsert {
                    span.start
                } else {
                    span.end
                };
                self.move_to(line, column, buffer);
            }
            Command::EnterInsert => self.mode = Mode::Insert,
            Command::AppendAfterCursor => {
                self.mode = Mode::Insert;
                self.move_to(line, column + 1, buffer);
            }
            Command::InsertAtLineStart => {
                self.mode = Mode::Insert;
                let indent = buffer
                    .line(line)
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .count();
                self.move_to(line, indent, buffer);
            }
            Command::AppendAtLineEnd => {
                self.mode = Mode::Insert;
                self.move_to(line, usize::MAX, buffer);
            }
            Command::OpenBelow => {
                self.mode = Mode::Insert;
                self.move_to(fold_end(buffer, line), usize::MAX, buffer);
                buffer.insert('\n');
            }
            Command::OpenAbove => {
                self.mode = Mode::Insert;
                self.move_to(line, 0, buffer);
                buffer.insert('\n');
                self.move_to(line, 0, buffer);
            }
            Command::ExitInsert => {
                self.mode = Mode::Normal;
                self.move_to(line, column.saturating_sub(1), buffer);
            }
            Command::Insert(c) => {
                buffer.insert(c);
                self.goal_column = buffer.cursor().1;
            }
            Command::DeleteBackward => {
                buffer.delete_backward();
                self.goal_column = buffer.cursor().1;
            }
            Command::Operate(operator, motion) => {
                self.operate(operator, motion, buffer);
            }
            Command::OperateLines(operator) => self.operate_lines(operator, buffer),
            Command::OperateObject(operator, object) => {
                return self.operate_object(operator, object, buffer);
            }
            Command::Restructure(change) => return self.restructure(change, buffer),
            Command::ToggleReading => {
                self.selection = None;
                self.reading = !self.reading;
                self.mode = self.resting_mode();
                self.settle(buffer);
            }
            Command::InsertFromReading => {
                self.reading = false;
                self.mode = Mode::Insert;
            }
            Command::Reader(reader) => {
                return Some(Output::Reader(reader, self.active_count.unwrap_or(1)));
            }
            Command::ToggleVisual { lines } => self.toggle_visual(lines, buffer),
            Command::ExitVisual => self.end_selection(buffer),
            Command::SwapSelectionEnds => {
                if let Some(selection) = &mut self.selection {
                    let anchor = std::mem::replace(&mut selection.anchor, (line, column));
                    self.move_to(anchor.0, anchor.1, buffer);
                }
            }
            Command::SelectWordForward => self.select_word(true, buffer),
            Command::SelectWordBackward => self.select_word(false, buffer),
            Command::SelectLine => self.select_line(buffer),
            Command::OperateSelection(operator) => self.operate_selection(operator, buffer),
            Command::SelectObject(object) => return self.select_object(object, buffer),
            Command::WidenSelection => return self.widen_selection(buffer),
            Command::NarrowSelection => return self.narrow_selection(buffer),
            Command::NextHeading => return self.jump_to_heading(true, buffer),
            Command::PreviousHeading => return self.jump_to_heading(false, buffer),
            Command::StartPlacing => return self.start_placing(buffer),
            Command::PlaceUp => self.step_placing(-1, buffer),
            Command::PlaceDown => self.step_placing(1, buffer),
            Command::PlaceConfirm => return self.confirm_placing(buffer),
            Command::PlaceCancel => {
                if let Some(placing) = self.placing.take() {
                    self.mode = self.resting_mode();
                    self.move_to(placing.first, 0, buffer);
                }
            }
            Command::SelectAll => {
                self.selection = Some(Selection {
                    anchor: (0, 0),
                    lines: true,
                });
                self.mode = self.resting_mode();
                let last = visible_at_or_above(buffer, buffer.line_count() - 1);
                self.move_to(last, 0, buffer);
            }
            Command::PasteAfter | Command::PasteBefore => {
                let after = command == Command::PasteAfter;
                // Helix pastes beside a selection: after its last character, or before its first.
                if let Some(span) = self.selection(buffer) {
                    self.end_selection(buffer);
                    let (line, column) = if after {
                        (span.end.0, span.end.1.saturating_sub(1))
                    } else {
                        span.start
                    };
                    self.move_to(line, column, buffer);
                }
                self.paste_from_host(after, buffer);
            }
            Command::OpenSearch => {
                self.mode = Mode::CommandLine;
                self.searching = true;
                self.command_line.clear();
            }
            Command::SearchNext => return self.search(true, buffer),
            Command::SearchPrevious => return self.search(false, buffer),
            Command::Undo => {
                buffer.undo();
                self.settle(buffer);
            }
            Command::Redo => {
                buffer.redo();
                self.settle(buffer);
            }
            Command::ToggleFold => buffer.toggle_fold(),
            Command::OpenCommandLine => {
                self.mode = Mode::CommandLine;
                self.searching = false;
                self.command_line.clear();
            }
            Command::PromptForFile => self.prompt("e "),
            Command::CommandInput(c) => self.command_line.push(c),
            Command::CommandBackspace => {
                if self.command_line.pop().is_none() {
                    self.mode = self.resting_mode();
                }
            }
            Command::CommandCancel => self.mode = self.resting_mode(),
            Command::CommandSubmit if self.searching => {
                self.mode = self.resting_mode();
                self.last_search = self.command_line.clone();
                return self.search(true, buffer);
            }
            Command::CommandSubmit => {
                self.mode = self.resting_mode();
                return match ex::parse(&self.command_line) {
                    ExCommand::GoToLine(target) => {
                        let target = target.saturating_sub(1).min(buffer.line_count() - 1);
                        self.move_to(visible_at_or_above(buffer, target), 0, buffer);
                        None
                    }
                    other => Some(Output::Ex(other)),
                };
            }
            Command::OpenLeader => {
                self.pending.clear();
                if self.leader.open() {
                    self.mode = Mode::Leader;
                }
            }
            Command::LeaderBack => {
                if !self.leader.back() {
                    self.mode = self.resting_mode();
                }
            }
            Command::LeaderCancel => self.close_leader(),
            Command::LeaderInput(key) => {
                return match self.leader.press(key) {
                    LeaderPress::Pending => None,
                    LeaderPress::Run(name) => {
                        self.close_leader();
                        let lines = self.selected_lines(buffer);
                        let command = Command::named(&name);
                        let output = match (command, lines) {
                            (Some(command), _) => self.execute(command, buffer),
                            (None, Some(lines)) => Some(Output::ActionOnLines(name, lines)),
                            (None, None) => Some(Output::Action(name)),
                        };
                        // A leader action is the end of whatever was selected for it, unless
                        // making the selection was the action.
                        if self.selection.is_some()
                            && !matches!(command, Some(Command::WidenSelection))
                        {
                            self.end_selection(buffer);
                        }
                        output
                    }
                    // An unbound key closes the menu, as which-key does.
                    LeaderPress::Unbound => {
                        self.close_leader();
                        None
                    }
                };
            }
        }
        None
    }

    /// Where a motion lands from the cursor, as `(line, column)`.
    fn motion_end(&self, motion: Motion, buffer: &impl Buffer) -> (usize, usize) {
        let (line, column) = buffer.cursor();
        let count = self.active_count.unwrap_or(1);
        match motion {
            Motion::Left => (line, column.saturating_sub(count)),
            Motion::Right => (line, (column + count).min(buffer.line_len(line))),
            Motion::LineStart => (line, 0),
            Motion::LineEnd => (line, buffer.line_len(line)),
            Motion::WordBackward => {
                (0..count).fold((line, column), |at, _| word_backward(buffer, at.0, at.1))
            }
            Motion::WordForward => (0..count).fold((line, column), |at, _| {
                (line, word_end_in_line(buffer, line, at.1))
            }),
        }
    }

    /// Selects from `first` to `last`, both included, as if `v` had made it. The cursor goes
    /// to `last`, or to `first` when `reversed`.
    pub fn select(
        &mut self,
        first: (usize, usize),
        last: (usize, usize),
        reversed: bool,
        buffer: &mut impl Buffer,
    ) {
        let (anchor, head) = if reversed {
            (last, first)
        } else {
            (first, last)
        };
        self.selection = Some(Selection {
            anchor,
            lines: false,
        });
        self.mode = self.resting_mode();
        buffer.set_cursor(head.0, head.1);
    }

    /// Drops the selection, leaving the cursor where it is.
    pub fn clear_selection(&mut self, buffer: &mut impl Buffer) {
        self.end_selection(buffer);
    }

    fn toggle_visual(&mut self, lines: bool, buffer: &mut impl Buffer) {
        // Helix's `v` starts or stops stretching, and the selection stays either way.
        if self.is_helix() {
            self.selecting = !self.selecting;
            if self.selecting && self.selection.is_none() {
                self.selection = Some(Selection {
                    anchor: buffer.cursor(),
                    lines: false,
                });
            }
            self.mode = self.resting_mode();
            return;
        }
        match self.selection {
            Some(selection) if selection.lines == lines => self.end_selection(buffer),
            Some(selection) => {
                self.selection = Some(Selection { lines, ..selection });
                self.mode = self.resting_mode();
            }
            None => {
                self.selection = Some(Selection {
                    anchor: buffer.cursor(),
                    lines,
                });
                self.mode = self.resting_mode();
            }
        }
    }

    fn select_object(&mut self, object: TextObject, buffer: &mut impl Buffer) -> Option<Output> {
        let structure = self.structure?;
        let (line, _) = buffer.cursor();
        let Some((first, last)) = (structure.object)(&whole_text(buffer), line, object) else {
            return Some(Output::Notice("nothing there".to_string()));
        };
        self.select_lines(first, last, buffer);
        None
    }

    fn select_lines(&mut self, first: usize, last: usize, buffer: &mut impl Buffer) {
        self.selection = Some(Selection {
            anchor: (first, 0),
            lines: true,
        });
        self.mode = self.resting_mode();
        self.move_to(visible_at_or_above(buffer, last), 0, buffer);
    }

    /// Helix's word selection. A fresh one starts at the cursor; another press starts just
    /// past the last, so each press selects the next word along.
    fn select_word(&mut self, forward: bool, buffer: &mut impl Buffer) {
        let cursor = buffer.cursor();
        let start = match self.selection {
            Some(_) => step(buffer, cursor, forward),
            None => cursor,
        };
        let end = if forward {
            let next = word_end_in_line(buffer, start.0, start.1);
            (start.0, next.saturating_sub(1).max(start.1))
        } else {
            let past = (start.1 + 1).min(buffer.line_len(start.0));
            word_backward(buffer, start.0, past)
        };
        self.selection = Some(Selection {
            anchor: start,
            lines: false,
        });
        self.mode = self.resting_mode();
        self.move_to(end.0, end.1, buffer);
    }

    /// Helix's `x`: selects the line, and each press after takes in the next.
    fn select_line(&mut self, buffer: &mut impl Buffer) {
        let (line, _) = buffer.cursor();
        let span = self.selection(buffer);
        let whole = self.selection.is_some_and(|selection| selection.lines);
        let first = match span {
            Some(span) if whole && !span.reversed => span.start.0,
            _ => line,
        };
        let last = match span {
            Some(span) if whole && !span.reversed => {
                visible_line(buffer, span.end.0, 1).unwrap_or(span.end.0)
            }
            _ => line,
        };
        self.select_lines(first, last, buffer);
    }

    /// The whole lines selected, as `(first, last)`. Part of a line doesn't count.
    fn selected_lines(&self, buffer: &impl Buffer) -> Option<(usize, usize)> {
        self.selection.filter(|selection| selection.lines)?;
        let span = self.selection(buffer)?;
        Some((span.start.0, span.end.0))
    }

    fn widen_selection(&mut self, buffer: &mut impl Buffer) -> Option<Output> {
        let Some(span) = self.selection(buffer) else {
            return self.select_object(ITEM, buffer);
        };
        let structure = self.structure?;
        let from = (span.start.0, span.end.0);
        // A selection of part of a line isn't yet the Item it's in, even if that's one line.
        let strict = self.selection.is_some_and(|selection| selection.lines);
        let wider = (structure.widen)(&whole_text(buffer), from.0, from.1, strict);
        let Some(to) = wider else {
            return Some(Output::Notice("nothing wider".to_string()));
        };
        if self.widened.last().is_some_and(|last| last.to != from) {
            self.widened.clear();
        }
        self.widened.push(Widened { from, to });
        self.select_lines(to.0, to.1, buffer);
        None
    }

    fn narrow_selection(&mut self, buffer: &mut impl Buffer) -> Option<Output> {
        let current = self.selected_lines(buffer);
        let Some(step) = self.widened.pop().filter(|step| Some(step.to) == current) else {
            self.widened.clear();
            return Some(Output::Notice("nothing to narrow".to_string()));
        };
        self.select_lines(step.from.0, step.from.1, buffer);
        None
    }

    fn jump_to_heading(&mut self, forward: bool, buffer: &mut impl Buffer) -> Option<Output> {
        // While reading, the cursor isn't what's on show, and moving it would mean nothing.
        if self.mode == Mode::Reading {
            return None;
        }
        let structure = self.structure?;
        let text = whole_text(buffer);
        let mut line = buffer.cursor().0;
        // A Heading folded away can't be landed on, so the search carries on past it.
        loop {
            let Some(found) = (structure.heading)(&text, line, forward) else {
                let side = if forward { "below" } else { "above" };
                return Some(Output::Notice(format!("no heading {side}")));
            };
            line = found;
            if !buffer.is_line_hidden(line) {
                break;
            }
        }
        // Typing at the start of a Heading would go in front of its `#`.
        let column = if self.mode == Mode::Insert {
            usize::MAX
        } else {
            0
        };
        self.move_to(line, column, buffer);
        None
    }

    fn start_placing(&mut self, buffer: &mut impl Buffer) -> Option<Output> {
        let structure = self.structure?;
        let text = whole_text(buffer);
        let (line, _) = buffer.cursor();
        let lines = self
            .selected_lines(buffer)
            .or_else(|| (structure.object)(&text, line, ITEM));
        self.end_selection(buffer);
        let Some((first, last)) = lines else {
            return Some(Output::Notice("nothing there".to_string()));
        };
        let mut gaps = (structure.gaps)(&text, first, last);
        gaps.retain(|&gap| gap >= buffer.line_count() || !buffer.is_line_hidden(gap));
        let Some(at) = gaps.iter().position(|&gap| gap == first) else {
            return Some(Output::Notice("nowhere to place that".to_string()));
        };
        self.placing = Some(Placing {
            first,
            last,
            gaps,
            at,
        });
        self.mode = Mode::Placing;
        self.step_placing(0, buffer);
        None
    }

    /// Moves to another gap. The cursor goes along, unseen, so the view follows it.
    fn step_placing(&mut self, delta: isize, buffer: &mut impl Buffer) {
        let Some(placing) = &mut self.placing else {
            return;
        };
        let last = placing.gaps.len() - 1;
        placing.at = placing.at.saturating_add_signed(delta).min(last);
        let line = placing.gaps[placing.at].min(buffer.line_count() - 1);
        self.move_to(visible_at_or_above(buffer, line), 0, buffer);
    }

    fn confirm_placing(&mut self, buffer: &mut impl Buffer) -> Option<Output> {
        let placing = self.placing.take()?;
        self.mode = self.resting_mode();
        let gap = placing.gaps[placing.at];
        let structure = self.structure?;
        let edit = (gap != placing.first)
            .then(|| (structure.place)(&whole_text(buffer), placing.first, placing.last, gap));
        match edit {
            None => self.move_to(placing.first, 0, buffer),
            Some(Err(reason)) => {
                self.move_to(placing.first, 0, buffer);
                return Some(Output::Notice(reason.to_string()));
            }
            Some(Ok(edit)) => {
                let folds = apply_edit(&edit, buffer);
                self.move_to(edit.cursor, 0, buffer);
                for line in folds {
                    buffer.fold_line(line);
                }
            }
        }
        None
    }

    fn operate_selection(&mut self, operator: Operator, buffer: &mut impl Buffer) {
        // In Helix the cursor is a selection one character wide.
        let cursor = self.is_helix().then(|| {
            let (line, column) = buffer.cursor();
            SelectionSpan {
                start: (line, column),
                end: (line, (column + 1).min(buffer.line_len(line))),
                reversed: false,
            }
        });
        let Some(span) = self.selection(buffer).or(cursor) else {
            return;
        };
        let lines = self.selection.is_some_and(|selection| selection.lines);
        self.selection = None;
        self.selecting = false;
        self.mode = Mode::Normal;
        if lines {
            self.operate_span(operator, span.start.0, span.end.0, 0, buffer);
        } else {
            self.operate_chars(operator, span.start, span.end, buffer);
        }
    }

    fn operate(&mut self, operator: Operator, motion: Motion, buffer: &mut impl Buffer) {
        let cursor = buffer.cursor();
        let target = self.motion_end(motion, buffer);
        let (start, mut end) = (cursor.min(target), cursor.max(target));
        let text: Vec<char> = buffer.line(start.0).chars().collect();
        if operator == Operator::Change && motion == Motion::WordForward && start.0 == end.0 {
            // `cw` keeps the space after the word.
            while end.1 > start.1 && text.get(end.1 - 1).is_some_and(|c| c.is_whitespace()) {
                end.1 -= 1;
            }
        }
        self.operate_chars(operator, start, end, buffer);
    }

    fn operate_chars(
        &mut self,
        operator: Operator,
        start: (usize, usize),
        end: (usize, usize),
        buffer: &mut impl Buffer,
    ) {
        if start == end {
            return;
        }
        self.register = Register {
            text: span_text(buffer, start, end),
            lines: false,
        };
        buffer.yanked(&self.register.text, false);
        match operator {
            Operator::Yank => self.move_to(start.0, start.1, buffer),
            Operator::Delete => {
                buffer.replace_span(start, end, "");
                self.move_to(start.0, start.1, buffer);
            }
            Operator::Change => {
                buffer.replace_span(start, end, "");
                self.mode = Mode::Insert;
                self.move_to(start.0, start.1, buffer);
            }
        }
    }

    fn operate_lines(&mut self, operator: Operator, buffer: &mut impl Buffer) {
        let (line, column) = buffer.cursor();
        let last_line = buffer.line_count() - 1;
        let reach = (line + self.active_count.unwrap_or(1) - 1).min(last_line);
        let last = fold_end(buffer, reach);
        self.operate_span(operator, line, last, column, buffer);
    }

    /// Runs an operator over a text object, which covers whole lines.
    fn operate_object(
        &mut self,
        operator: Operator,
        object: TextObject,
        buffer: &mut impl Buffer,
    ) -> Option<Output> {
        if self.selection.is_some() {
            self.operate_selection(operator, buffer);
            return None;
        }
        let structure = self.structure?;
        let (line, _) = buffer.cursor();
        let Some((first, mut last)) = (structure.object)(&whole_text(buffer), line, object) else {
            return Some(Output::Notice("nothing there".to_string()));
        };
        if operator == Operator::Change {
            // What's typed in replaces the object, and the gap after it stays.
            while last > first && buffer.line(last).trim().is_empty() {
                last -= 1;
            }
        }
        self.operate_span(operator, first, last, 0, buffer);
        None
    }

    fn restructure(&mut self, change: Restructure, buffer: &mut impl Buffer) -> Option<Output> {
        let structure = self.structure?;
        let (line, column) = buffer.cursor();
        let length = buffer.line_len(line);
        let selected = self.take_selected_lines(buffer);
        let text = whole_text(buffer);
        let edit = match selected {
            Some((first, last)) => (structure.restructure_lines)(&text, first, last, change),
            None => (structure.restructure)(&text, line, change),
        };
        let edit = match edit {
            Ok(edit) => edit,
            Err(reason) => {
                self.settle(buffer);
                return Some(Output::Notice(reason.to_string()));
            }
        };
        let folds = apply_edit(&edit, buffer);
        // Text added or removed at the start of the line carries the cursor with it.
        let column = match selected {
            Some(_) => 0,
            None => (column + buffer.line_len(edit.cursor)).saturating_sub(length),
        };
        self.move_to(edit.cursor, column, buffer);
        for line in folds {
            buffer.fold_line(line);
        }
        None
    }

    /// Runs an operator over whole lines, leaving a yank's cursor on `first` at `column`.
    fn operate_span(
        &mut self,
        operator: Operator,
        line: usize,
        last: usize,
        column: usize,
        buffer: &mut impl Buffer,
    ) {
        let lines: Vec<String> = (line..=last).map(|at| buffer.line(at)).collect();
        self.register = Register {
            text: lines.join("\n"),
            lines: true,
        };
        buffer.yanked(&self.register.text, true);
        match operator {
            Operator::Yank => self.move_to(line, column, buffer),
            Operator::Delete => {
                buffer.delete_lines(line..=last);
                let target = line.min(buffer.line_count() - 1);
                self.move_to(visible_at_or_above(buffer, target), 0, buffer);
            }
            Operator::Change => {
                buffer.replace_span((line, 0), (last, buffer.line_len(last)), "");
                self.mode = Mode::Insert;
                self.move_to(line, 0, buffer);
            }
        }
    }

    /// `p` and `P`: what the host offers in place of the register, or the register.
    fn paste_from_host(&mut self, after: bool, buffer: &mut impl Buffer) {
        if let Some((text, lines)) = buffer.to_paste() {
            self.register = Register { text, lines };
        }
        self.paste(after, buffer);
    }

    fn paste(&mut self, after: bool, buffer: &mut impl Buffer) {
        let (line, column) = buffer.cursor();
        let count = self.active_count.unwrap_or(1);
        if self.register.text.is_empty() && !self.register.lines {
            return;
        }
        if self.register.lines {
            let block = vec![self.register.text.as_str(); count].join("\n");
            if after {
                let last = fold_end(buffer, line);
                let end = (last, buffer.line_len(last));
                buffer.replace_span(end, end, &format!("\n{block}"));
                self.move_to(last + 1, 0, buffer);
            } else {
                buffer.replace_span((line, 0), (line, 0), &format!("{block}\n"));
                self.move_to(line, 0, buffer);
            }
            return;
        }
        let text = self.register.text.repeat(count);
        let at = if after {
            (column + 1).min(buffer.line_len(line))
        } else {
            column
        };
        buffer.replace_span((line, at), (line, at), &text);
        let pasted = text.chars().count();
        let single_line = !text.contains('\n');
        let target = if single_line { at + pasted - 1 } else { at };
        self.move_to(line, target, buffer);
    }

    /// Moves to the next match, wrapping around the text. A search in lowercase ignores
    /// case; one with a capital matches exactly.
    fn search(&mut self, forward: bool, buffer: &mut impl Buffer) -> Option<Output> {
        if self.last_search.is_empty() {
            return None;
        }
        let exact = self.last_search.chars().any(char::is_uppercase);
        let fold = |c: char| {
            if exact {
                c
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        };
        let query: Vec<char> = self.last_search.chars().map(fold).collect();
        let (line, column) = buffer.cursor();
        let total = buffer.line_count();
        // Visits every line once and the cursor's line twice, for matches around it.
        for step in 0..=total {
            let at = if forward {
                (line + step) % total
            } else {
                (line + total * 2 - step) % total
            };
            let text: Vec<char> = buffer.line(at).chars().map(fold).collect();
            let found: Vec<usize> = (0..text.len().saturating_sub(query.len() - 1))
                .filter(|&start| text[start..start + query.len()] == query[..])
                .collect();
            let hit = match (step, forward) {
                (0, true) => found.into_iter().find(|&start| start > column),
                (0, false) => found.into_iter().rev().find(|&start| start < column),
                (_, true) => found.first().copied(),
                (_, false) => found.last().copied(),
            };
            if let Some(start) = hit {
                self.move_to(visible_at_or_above(buffer, at), start, buffer);
                return None;
            }
        }
        Some(Output::Notice(format!("not found: {}", self.last_search)))
    }

    fn settle(&mut self, buffer: &mut impl Buffer) {
        let (line, column) = buffer.cursor();
        self.move_to(line, column, buffer);
    }

    fn move_vertically(&self, delta: isize, buffer: &mut impl Buffer) {
        let (line, _) = buffer.cursor();
        if let Some(target) = visible_line(buffer, line, delta) {
            self.place(target, self.goal_column, buffer);
        }
    }

    /// Moves the cursor and makes its column the new goal.
    fn move_to(&mut self, line: usize, column: usize, buffer: &mut impl Buffer) {
        self.place(line, column, buffer);
        self.goal_column = buffer.cursor().1;
    }

    fn place(&self, line: usize, column: usize, buffer: &mut impl Buffer) {
        let len = buffer.line_len(line);
        let max = match self.mode {
            Mode::Insert => len,
            Mode::Normal
            | Mode::CommandLine
            | Mode::Leader
            | Mode::Visual
            | Mode::VisualLine
            | Mode::Reading
            | Mode::Placing => len.saturating_sub(1),
        };
        buffer.set_cursor(line, column.min(max));
    }
}

/// Makes an edit, returning the lines to fold again where they ended up. The edit drops any
/// fold it touches, so they're noted while they can still be seen.
fn apply_edit(edit: &crate::LineEdit, buffer: &mut impl Buffer) -> Vec<usize> {
    let folds = (edit.first..=edit.last)
        .filter(|&at| {
            at + 1 < buffer.line_count()
                && !buffer.is_line_hidden(at)
                && buffer.is_line_hidden(at + 1)
        })
        .filter_map(|at| {
            let &(.., delta) = edit
                .moves
                .iter()
                .find(|(first, last, _)| (*first..=*last).contains(&at))?;
            at.checked_add_signed(delta)
        })
        .collect();
    buffer.replace_span(
        (edit.first, 0),
        (edit.last, buffer.line_len(edit.last)),
        &edit.text,
    );
    folds
}

/// Commands that move away from a Helix selection in Normal mode, and so drop it.
fn drops_selection(command: Command) -> bool {
    matches!(
        command,
        Command::MoveLeft
            | Command::MoveRight
            | Command::MoveUp
            | Command::MoveDown
            | Command::WordForward
            | Command::WordBackward
            | Command::LineStart
            | Command::LineEnd
            | Command::GoToTop
            | Command::GoToBottom
            | Command::NextHeading
            | Command::PreviousHeading
            | Command::SearchNext
            | Command::SearchPrevious
            | Command::Undo
            | Command::Redo
            | Command::OpenBelow
            | Command::OpenAbove
            | Command::AppendAtLineEnd
            | Command::InsertAtLineStart
            | Command::ToggleFold
    )
}

/// The position one character on from `at`, across line ends.
fn step(buffer: &impl Buffer, at: (usize, usize), forward: bool) -> (usize, usize) {
    let (line, column) = at;
    if forward {
        if column + 1 < buffer.line_len(line) {
            return (line, column + 1);
        }
        visible_line(buffer, line, 1).map_or(at, |next| (next, 0))
    } else if column > 0 {
        (line, column - 1)
    } else {
        visible_line(buffer, line, -1).map_or(at, |previous| {
            (previous, buffer.line_len(previous).saturating_sub(1))
        })
    }
}

fn whole_text(buffer: &impl Buffer) -> String {
    let lines: Vec<String> = (0..buffer.line_count()).map(|at| buffer.line(at)).collect();
    lines.join("\n")
}

fn span_text(buffer: &impl Buffer, start: (usize, usize), end: (usize, usize)) -> String {
    let mut text = String::new();
    for line in start.0..=end.0 {
        let chars: Vec<char> = buffer.line(line).chars().collect();
        let from = if line == start.0 { start.1 } else { 0 };
        let to = if line == end.0 { end.1 } else { chars.len() };
        text.extend(&chars[from.min(chars.len())..to.min(chars.len())]);
        if line != end.0 {
            text.push('\n');
        }
    }
    text
}
