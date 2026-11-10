use crate::{Restructure, TextObject};

/// Replaces the lines `first..=last` with `text`, which has no final line ending, and
/// says which line the cursor belongs on afterwards. `moves` lists the kept lines as
/// `(first, last, delta)`, so folds on them can be put back.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LineEdit {
    pub first: usize,
    pub last: usize,
    pub text: String,
    pub cursor: usize,
    pub moves: Vec<(usize, usize, isize)>,
}

impl LineEdit {
    /// Replaces the lines `first..=last` with `text`, the cursor then on line `cursor`, moving no folds.
    pub fn new(first: usize, last: usize, text: impl Into<String>, cursor: usize) -> Self {
        Self {
            first,
            last,
            text: text.into(),
            cursor,
            moves: Vec::new(),
        }
    }

    /// With the kept lines `moves`, as `(first, last, delta)`.
    pub fn moves(mut self, moves: Vec<(usize, usize, isize)>) -> Self {
        self.moves = moves;
        self
    }
}

/// Whole lines, as `(first, last)`.
pub type Lines = (usize, usize);

/// What the text is made of. This layer doesn't know any file format, so the host supplies
/// these, and each is given the whole text and the cursor's line.
/// Every function is the host's to give, so it's built whole, as a literal.
#[derive(Clone, Copy, Debug)]
pub struct Structure {
    /// The edit for a change, or a short reason it can't be done.
    pub restructure: fn(&str, usize, Restructure) -> Result<LineEdit, &'static str>,
    /// The same for a selection of whole lines, given as `(first, last)`.
    pub restructure_lines: fn(&str, usize, usize, Restructure) -> Result<LineEdit, &'static str>,
    /// The lines a text object covers, as `(first, last)`.
    pub object: fn(&str, usize, TextObject) -> Option<(usize, usize)>,
    /// What the lines `first..=last` widen to. The flag skips an Item they already are.
    pub widen: fn(&str, usize, usize, bool) -> Option<Lines>,
    /// The nearest Heading from a line, after it if the flag is set and otherwise before it.
    pub heading: fn(&str, usize, bool) -> Option<usize>,
    /// Where the lines `first..=last` could be placed, as lines to insert before.
    pub gaps: fn(&str, usize, usize) -> Vec<usize>,
    /// The edit moving the lines `first..=last` to just before a gap.
    pub place: fn(&str, usize, usize, usize) -> Result<LineEdit, &'static str>,
}
