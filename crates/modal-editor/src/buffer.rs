use std::ops::RangeInclusive;

use gpui_kit::base::input::{EditorState, RopeExt};
use gpui_kit::{Context, Window};
use typecase_vim::Buffer;

use crate::clipboard::Clipboard;

/// Presents the kit's editor state as a [`Buffer`]. It owns the text; this converts
/// between the engine's char columns and the editor's byte offsets.
pub(crate) struct EditorBuffer<'a, 'b> {
    pub state: &'a mut EditorState,
    pub window: &'a mut Window,
    pub cx: &'a mut Context<'b, EditorState>,
    pub clipboard: Option<&'a Clipboard>,
}

impl EditorBuffer<'_, '_> {
    fn line_text(&self, line: usize) -> String {
        line_text(self.state, line)
    }

    /// The byte offset of a char column.
    pub fn offset(&self, line: usize, column: usize) -> usize {
        let text = self.line_text(line);
        let bytes = text
            .char_indices()
            .nth(column)
            .map_or(text.len(), |(i, _)| i);
        self.state.text().line_start_offset(line) + bytes
    }

    /// The `(line, column)` of a byte offset.
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let text = self.state.text();
        let line = text.offset_to_point(offset).row;
        let bytes = offset - text.line_start_offset(line);
        (line, self.line_text(line)[..bytes].chars().count())
    }

    /// The last character before a byte offset, for where a selection ending there stops.
    pub fn last_position(&self, offset: usize) -> (usize, usize) {
        let (line, column) = self.position(offset);
        match (line, column) {
            (0, 0) => (0, 0),
            (line, 0) => {
                let line = line - 1;
                (line, self.line_text(line).chars().count().saturating_sub(1))
            }
            (line, column) => (line, column - 1),
        }
    }
}

fn line_text(state: &EditorState, line: usize) -> String {
    let mut text = state.text().slice_line(line).to_string();
    if text.ends_with('\n') {
        text.pop();
    }
    text
}

impl Buffer for EditorBuffer<'_, '_> {
    fn line_count(&self) -> usize {
        self.state.text().lines_len()
    }

    fn line(&self, line: usize) -> String {
        self.line_text(line)
    }

    fn cursor(&self) -> (usize, usize) {
        let text = self.state.text();
        let offset = self.state.cursor();
        let line = text.offset_to_point(offset).row;
        let bytes = offset - text.line_start_offset(line);
        (line, self.line_text(line)[..bytes].chars().count())
    }

    fn set_cursor(&mut self, line: usize, column: usize) {
        let offset = self.offset(line, column);
        self.state.set_selected_range(offset..offset, self.cx);
    }

    fn insert(&mut self, c: char) {
        self.state.insert(c.to_string(), self.window, self.cx);
    }

    fn replace_span(&mut self, start: (usize, usize), end: (usize, usize), text: &str) {
        let start = self.offset(start.0, start.1);
        let end = self.offset(end.0, end.1);
        self.state.set_selected_range(start..end, self.cx);
        self.state.replace(text.to_string(), self.window, self.cx);
    }

    fn delete_lines(&mut self, lines: RangeInclusive<usize>) {
        let (first, last) = (*lines.start(), *lines.end());
        let text = self.state.text();
        let range = if last + 1 < text.lines_len() {
            text.line_start_offset(first)..text.line_start_offset(last + 1)
        } else {
            // The last line has no ending of its own, so it takes the previous line's.
            text.line_start_offset(first).saturating_sub(1)..text.len()
        };
        self.state.set_selected_range(range, self.cx);
        self.state.replace("", self.window, self.cx);
    }

    fn undo(&mut self) {
        self.state.replay_edit(true, self.window, self.cx);
    }

    fn redo(&mut self) {
        self.state.replay_edit(false, self.window, self.cx);
    }

    fn toggle_fold(&mut self) {
        let (line, _) = self.cursor();
        if let Some((start, true)) = self.state.toggle_fold_around(line, self.cx) {
            self.set_cursor(start, 0);
        }
    }

    fn fold_line(&mut self, line: usize) {
        self.state.fold_line(line, self.cx);
    }

    fn is_line_hidden(&self, line: usize) -> bool {
        self.state.is_line_hidden(line)
    }

    fn delete_backward(&mut self) {
        let end = self.state.cursor();
        let text = self.state.text();
        let Some(index) = text.offset_to_char_index(end).checked_sub(1) else {
            return;
        };
        let start = text.char_index_to_offset(index);
        self.state.set_selected_range(start..end, self.cx);
        self.state.replace("", self.window, self.cx);
    }

    fn yanked(&mut self, text: &str, lines: bool) {
        if let Some(clipboard) = self.clipboard {
            (clipboard.write)(text, lines, self.cx);
        }
    }

    fn to_paste(&mut self) -> Option<(String, bool)> {
        (self.clipboard?.read)(self.cx)
    }
}
