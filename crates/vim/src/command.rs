/// What an operator does with the text it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Delete,
    Change,
    Yank,
}

/// How far an operator reaches from the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordForward,
    WordBackward,
    LineStart,
    LineEnd,
}

/// What a key asks of the rendered view, which the host draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    Down,
    Up,
    PageDown,
    PageUp,
    Top,
    Bottom,
    NextTask,
    PreviousTask,
    ToggleTask,
}

/// A change to the structure around the cursor, carried out by the host's [`Structure`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restructure {
    MoveUp,
    MoveDown,
    Promote,
    Demote,
    ToHeading,
    ToListItem,
    ToTask,
    ToProse,
    ToCallout,
    ToCodeBlock,
}

/// What a text object reaches for around the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Item,
    Heading,
    Block,
}

/// A whole-line text object. `inner` leaves out the opening line and any surroundings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TextObject {
    pub scope: Scope,
    pub inner: bool,
}

impl TextObject {
    pub fn new(scope: Scope, inner: bool) -> Self {
        Self { scope, inner }
    }
}

/// A named editor action. Keys resolve to these, and Scripts will invoke them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    WordForward,
    WordBackward,
    LineStart,
    LineEnd,
    GoToTop,
    GoToBottom,
    EnterInsert,
    AppendAfterCursor,
    AppendAtLineEnd,
    /// `I` in Helix: types in front of the line's text.
    InsertAtLineStart,
    OpenBelow,
    OpenAbove,
    ExitInsert,
    Insert(char),
    DeleteBackward,
    Operate(Operator, Motion),
    /// `dd`, `cc` and `yy`.
    OperateLines(Operator),
    /// `dai`, `yih` and the like.
    OperateObject(Operator, TextObject),
    /// Acts on the selection if there is one, and otherwise on the Item at the cursor.
    Restructure(Restructure),
    /// `v` and, with `lines`, `V`.
    ToggleVisual {
        lines: bool,
    },
    ExitVisual,
    /// `o` in Visual mode.
    SwapSelectionEnds,
    /// Helix's `w`: selects to the end of the word, starting past any selection already made.
    SelectWordForward,
    /// Helix's `b`: selects back to the start of the word.
    SelectWordBackward,
    /// Helix's `x`: selects the cursor's line, or the next one too if it already is.
    SelectLine,
    OperateSelection(Operator),
    /// Moves between editing and the rendered view.
    ToggleReading,
    /// `i` while reading: back to the text, ready to type.
    InsertFromReading,
    Reader(Reader),
    /// Selects every line of the text.
    SelectAll,
    /// Selects a text object, such as `ah` in Visual mode.
    SelectObject(TextObject),
    /// Selects the Item at the cursor, or widens a selection to what holds it: `ai`.
    WidenSelection,
    /// Goes back one step of widening: `-` in Visual mode.
    NarrowSelection,
    /// Goes to the nearest Heading: `]]` and `[[`.
    NextHeading,
    PreviousHeading,
    /// Picks up the selected lines, or the Item at the cursor, to choose a place for them.
    StartPlacing,
    PlaceUp,
    PlaceDown,
    PlaceConfirm,
    PlaceCancel,
    PasteAfter,
    PasteBefore,
    OpenSearch,
    SearchNext,
    SearchPrevious,
    Undo,
    Redo,
    ToggleFold,
    OpenCommandLine,
    /// The command line, already holding `e `.
    PromptForFile,
    CommandInput(char),
    CommandBackspace,
    CommandSubmit,
    CommandCancel,
    OpenLeader,
    LeaderInput(char),
    LeaderBack,
    LeaderCancel,
}

pub(crate) const ITEM: TextObject = TextObject {
    scope: Scope::Item,
    inner: false,
};

/// Every Command a key or a leader action can name. Commands that only pass an action on to
/// the host, such as following a link, go by that action's name instead, so they're left out.
const NAMES: &[(&str, Command)] = &[
    ("cursor.left", Command::MoveLeft),
    ("cursor.right", Command::MoveRight),
    ("cursor.up", Command::MoveUp),
    ("cursor.down", Command::MoveDown),
    ("cursor.word-forward", Command::WordForward),
    ("cursor.word-backward", Command::WordBackward),
    ("cursor.line-start", Command::LineStart),
    ("cursor.line-end", Command::LineEnd),
    ("cursor.top", Command::GoToTop),
    ("cursor.bottom", Command::GoToBottom),
    ("heading.next", Command::NextHeading),
    ("heading.previous", Command::PreviousHeading),
    ("insert.before", Command::EnterInsert),
    ("insert.after", Command::AppendAfterCursor),
    ("insert.line-end", Command::AppendAtLineEnd),
    ("insert.line-start", Command::InsertAtLineStart),
    ("insert.below", Command::OpenBelow),
    ("insert.above", Command::OpenAbove),
    ("edit.undo", Command::Undo),
    ("edit.redo", Command::Redo),
    (
        "edit.delete-char",
        Command::Operate(Operator::Delete, Motion::Right),
    ),
    (
        "edit.delete-to-line-end",
        Command::Operate(Operator::Delete, Motion::LineEnd),
    ),
    (
        "edit.change-to-line-end",
        Command::Operate(Operator::Change, Motion::LineEnd),
    ),
    ("edit.delete-line", Command::OperateLines(Operator::Delete)),
    ("edit.change-line", Command::OperateLines(Operator::Change)),
    ("edit.yank-line", Command::OperateLines(Operator::Yank)),
    ("edit.paste-after", Command::PasteAfter),
    ("edit.paste-before", Command::PasteBefore),
    ("fold.toggle", Command::ToggleFold),
    ("file.open-path", Command::PromptForFile),
    ("command.open", Command::OpenCommandLine),
    ("leader.open", Command::OpenLeader),
    ("search.open", Command::OpenSearch),
    ("search.next", Command::SearchNext),
    ("search.previous", Command::SearchPrevious),
    ("select.all", Command::SelectAll),
    ("selection.visual", Command::ToggleVisual { lines: false }),
    (
        "selection.visual-lines",
        Command::ToggleVisual { lines: true },
    ),
    ("selection.collapse", Command::ExitVisual),
    ("selection.flip", Command::SwapSelectionEnds),
    ("selection.word-forward", Command::SelectWordForward),
    ("selection.word-backward", Command::SelectWordBackward),
    ("selection.line", Command::SelectLine),
    (
        "selection.delete",
        Command::OperateSelection(Operator::Delete),
    ),
    (
        "selection.change",
        Command::OperateSelection(Operator::Change),
    ),
    ("selection.yank", Command::OperateSelection(Operator::Yank)),
    ("view.reading", Command::ToggleReading),
    ("reading.insert", Command::InsertFromReading),
    ("reading.down", Command::Reader(Reader::Down)),
    ("reading.up", Command::Reader(Reader::Up)),
    ("reading.page-down", Command::Reader(Reader::PageDown)),
    ("reading.page-up", Command::Reader(Reader::PageUp)),
    ("reading.top", Command::Reader(Reader::Top)),
    ("reading.bottom", Command::Reader(Reader::Bottom)),
    ("reading.next-task", Command::Reader(Reader::NextTask)),
    (
        "reading.previous-task",
        Command::Reader(Reader::PreviousTask),
    ),
    ("reading.toggle-task", Command::Reader(Reader::ToggleTask)),
    ("item.move-up", Command::Restructure(Restructure::MoveUp)),
    (
        "item.move-down",
        Command::Restructure(Restructure::MoveDown),
    ),
    ("item.promote", Command::Restructure(Restructure::Promote)),
    ("item.demote", Command::Restructure(Restructure::Demote)),
    (
        "item.to-heading",
        Command::Restructure(Restructure::ToHeading),
    ),
    (
        "item.to-list",
        Command::Restructure(Restructure::ToListItem),
    ),
    ("item.to-task", Command::Restructure(Restructure::ToTask)),
    ("item.to-prose", Command::Restructure(Restructure::ToProse)),
    (
        "item.to-callout",
        Command::Restructure(Restructure::ToCallout),
    ),
    (
        "item.to-code",
        Command::Restructure(Restructure::ToCodeBlock),
    ),
    (
        "item.delete",
        Command::OperateObject(Operator::Delete, ITEM),
    ),
    ("item.yank", Command::OperateObject(Operator::Yank, ITEM)),
    ("item.select", Command::WidenSelection),
    ("item.narrow", Command::NarrowSelection),
    ("item.place", Command::StartPlacing),
    ("place.up", Command::PlaceUp),
    ("place.down", Command::PlaceDown),
    ("place.confirm", Command::PlaceConfirm),
    ("place.cancel", Command::PlaceCancel),
];

impl Command {
    /// Finds a Command by the name keymaps, leader bindings and Scripts use.
    pub fn named(name: &str) -> Option<Self> {
        NAMES
            .iter()
            .find(|(candidate, _)| *candidate == name)
            .map(|&(_, command)| command)
    }

    /// Every name [`Self::named`] knows, in a sensible order for listing.
    pub fn names() -> impl Iterator<Item = &'static str> {
        NAMES.iter().map(|(name, _)| *name)
    }
}
