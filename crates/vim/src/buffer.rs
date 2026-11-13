use std::ops::{Range, RangeInclusive};

use ropey::Rope;

/// Text and a cursor that modal commands can act on. Columns are counted in chars.
pub trait Buffer {
    fn line_count(&self) -> usize;
    /// A line's text, without its line ending.
    fn line(&self, line: usize) -> String;
    /// Cursor position as `(line, column)`, both zero-based.
    fn cursor(&self) -> (usize, usize);
    fn set_cursor(&mut self, line: usize, column: usize);
    fn insert(&mut self, c: char);
    fn delete_backward(&mut self);
    /// Replaces the text from `start` up to `end`, each `(line, column)`, as one undo step.
    fn replace_span(&mut self, start: (usize, usize), end: (usize, usize), text: &str);
    /// Removes whole lines, including their line endings.
    fn delete_lines(&mut self, lines: RangeInclusive<usize>);
    fn undo(&mut self);
    fn redo(&mut self);

    /// Length of a line in chars, without its line ending.
    fn line_len(&self, line: usize) -> usize {
        self.line(line).chars().count()
    }

    /// Folds or unfolds around the cursor. Buffers without folds ignore this.
    fn toggle_fold(&mut self) {}

    /// Folds what starts at `line`, if anything can. Buffers without folds ignore this.
    fn fold_line(&mut self, _line: usize) {}

    fn is_line_hidden(&self, _line: usize) -> bool {
        false
    }

    /// Hears what `y`, `d`, `c` or `x` just took, `lines` when it was whole lines, to keep
    /// somewhere of the host's too, such as the system clipboard. Buffers that leave it to the
    /// engine's own register ignore this.
    fn yanked(&mut self, _text: &str, _lines: bool) {}

    /// What `p` and `P` paste instead of the engine's register, as `(text, lines)`, such as
    /// what's on the system clipboard. `None` pastes the register.
    fn to_paste(&mut self) -> Option<(String, bool)> {
        None
    }
}

/// A rope-backed [`Buffer`] for headless use.
#[derive(Clone, Debug)]
pub struct RopeBuffer {
    text: Rope,
    /// Char index into `text`.
    cursor: usize,
    undo: Vec<(Rope, usize)>,
    redo: Vec<(Rope, usize)>,
    hidden: Vec<Range<usize>>,
}

impl RopeBuffer {
    pub fn new(text: &str) -> Self {
        Self {
            text: Rope::from_str(text),
            cursor: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            hidden: Vec::new(),
        }
    }

    pub fn text(&self) -> String {
        self.text.to_string()
    }

    /// Marks lines as folded away.
    pub fn hide_lines(&mut self, lines: Range<usize>) {
        self.hidden.push(lines);
    }

    fn snapshot(&mut self) {
        self.undo.push((self.text.clone(), self.cursor));
        self.redo.clear();
    }
}

impl Buffer for RopeBuffer {
    fn line_count(&self) -> usize {
        self.text.len_lines()
    }

    fn line(&self, line: usize) -> String {
        let mut text = self.text.line(line).to_string();
        if text.ends_with('\n') {
            text.pop();
        }
        text
    }

    fn cursor(&self) -> (usize, usize) {
        let line = self.text.char_to_line(self.cursor);
        (line, self.cursor - self.text.line_to_char(line))
    }

    fn set_cursor(&mut self, line: usize, column: usize) {
        self.cursor = self.text.line_to_char(line) + column;
    }

    fn insert(&mut self, c: char) {
        self.snapshot();
        self.text.insert_char(self.cursor, c);
        self.cursor += 1;
    }

    fn delete_backward(&mut self) {
        if self.cursor > 0 {
            self.snapshot();
            self.text.remove(self.cursor - 1..self.cursor);
            self.cursor -= 1;
        }
    }

    fn replace_span(&mut self, start: (usize, usize), end: (usize, usize), text: &str) {
        self.snapshot();
        let start = self.text.line_to_char(start.0) + start.1;
        let end = self.text.line_to_char(end.0) + end.1;
        self.text.remove(start..end);
        self.text.insert(start, text);
    }

    fn delete_lines(&mut self, lines: RangeInclusive<usize>) {
        self.snapshot();
        let (first, last) = (*lines.start(), *lines.end());
        let start = self.text.line_to_char(first);
        let end = self.text.line_to_char(last + 1);
        // The last line has no ending of its own, so it takes the previous line's.
        let start = if last + 1 == self.text.len_lines() {
            start.saturating_sub(1)
        } else {
            start
        };
        self.text.remove(start..end);
        self.cursor = 0;
    }

    fn undo(&mut self) {
        if let Some((text, cursor)) = self.undo.pop() {
            self.redo
                .push((std::mem::replace(&mut self.text, text), self.cursor));
            self.cursor = cursor;
        }
    }

    fn redo(&mut self) {
        if let Some((text, cursor)) = self.redo.pop() {
            self.undo
                .push((std::mem::replace(&mut self.text, text), self.cursor));
            self.cursor = cursor;
        }
    }

    fn is_line_hidden(&self, line: usize) -> bool {
        self.hidden.iter().any(|lines| lines.contains(&line))
    }
}
