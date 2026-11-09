//! Word motions. A word is a run of alphanumerics or of punctuation, and an empty line
//! counts as a word of its own. Folded lines are stepped over.

use crate::Buffer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Punctuation,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Punctuation
    }
}

/// The nearest visible line after stepping by `delta`, if there is one.
pub(crate) fn visible_line(buffer: &impl Buffer, line: usize, delta: isize) -> Option<usize> {
    let mut line = line;
    loop {
        line = line.checked_add_signed(delta)?;
        if line >= buffer.line_count() {
            return None;
        }
        if !buffer.is_line_hidden(line) {
            return Some(line);
        }
    }
}

/// The last line belonging to `line`: itself, plus anything folded away beneath it.
pub(crate) fn fold_end(buffer: &impl Buffer, line: usize) -> usize {
    let mut last = line;
    while last + 1 < buffer.line_count() && buffer.is_line_hidden(last + 1) {
        last += 1;
    }
    last
}

/// The nearest line at or above `line` that isn't folded away.
pub(crate) fn visible_at_or_above(buffer: &impl Buffer, line: usize) -> usize {
    let mut line = line;
    while line > 0 && buffer.is_line_hidden(line) {
        line -= 1;
    }
    line
}

/// Where a word operator stops: the next word on this line, or the line's end, because
/// Vim's `dw` doesn't reach across lines.
pub(crate) fn word_end_in_line(buffer: &impl Buffer, line: usize, column: usize) -> usize {
    let chars: Vec<char> = buffer.line(line).chars().collect();
    let mut column = column;
    if let Some(&c) = chars.get(column) {
        let start = class(c);
        while chars.get(column).is_some_and(|&c| class(c) == start) {
            column += 1;
        }
    }
    while chars.get(column).is_some_and(|&c| class(c) == Class::Space) {
        column += 1;
    }
    column
}

pub(crate) fn word_forward(buffer: &impl Buffer, line: usize, column: usize) -> (usize, usize) {
    let mut chars: Vec<char> = buffer.line(line).chars().collect();
    let mut column = column;
    if let Some(&c) = chars.get(column) {
        let start = class(c);
        while chars.get(column).is_some_and(|&c| class(c) == start) {
            column += 1;
        }
    }
    let mut line = line;
    loop {
        while chars.get(column).is_some_and(|&c| class(c) == Class::Space) {
            column += 1;
        }
        if column < chars.len() {
            return (line, column);
        }
        let Some(next) = visible_line(buffer, line, 1) else {
            return (line, chars.len().saturating_sub(1));
        };
        line = next;
        column = 0;
        chars = buffer.line(line).chars().collect();
        if chars.is_empty() {
            return (line, 0);
        }
    }
}

pub(crate) fn word_backward(buffer: &impl Buffer, line: usize, column: usize) -> (usize, usize) {
    let mut chars: Vec<char> = buffer.line(line).chars().collect();
    let mut line = line;
    let mut column = column;
    loop {
        while column > 0 && class(chars[column - 1]) == Class::Space {
            column -= 1;
        }
        if column > 0 {
            let kind = class(chars[column - 1]);
            while column > 0 && class(chars[column - 1]) == kind {
                column -= 1;
            }
            return (line, column);
        }
        let Some(previous) = visible_line(buffer, line, -1) else {
            return (line, 0);
        };
        line = previous;
        chars = buffer.line(line).chars().collect();
        column = chars.len();
        if chars.is_empty() {
            return (line, 0);
        }
    }
}
