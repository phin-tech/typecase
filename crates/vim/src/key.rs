//! The input the modal layer understands, independent of any front end.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    CommandLine,
    /// The leader key was pressed and the which-key panel is open.
    Leader,
    Visual,
    /// Visual mode, selecting whole lines.
    VisualLine,
    /// The text is showing rendered, which the host draws, and keys move through it rather than
    /// edit it.
    Reading,
    /// Lines have been picked up, and keys choose the gap they'll go into.
    Placing,
}

/// A key press, already translated from whatever the front end received.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Char(char),
    Ctrl(char),
    /// The option key held, with the key it was held over rather than what it typed.
    Alt(char),
    Escape,
    Enter,
    Backspace,
}
