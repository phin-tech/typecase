//! Which [`Command`] each key means in each [`Mode`]. A [`Keymap`] starts from a [`Preset`]
//! and takes changes on top, so bindings live here and in the user's config, and nowhere else.

use std::collections::BTreeMap;

use crate::{Command, Key, Mode, Motion, Operator, Reader, Restructure, Scope, TextObject};

/// The set of keys a Keymap starts from. Helix also changes how a selection behaves:
/// moving makes one, and acting needs one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    #[default]
    Vim,
    Helix,
}

/// The modes whose keys can be changed. Insert, the command line and the Leader menu take
/// what's typed, so their keys stay fixed. Visual covers both Visual modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Layer {
    Normal,
    Visual,
    Reading,
    Placing,
}

impl Layer {
    pub const ALL: [Layer; 4] = [Layer::Normal, Layer::Visual, Layer::Reading, Layer::Placing];

    /// The name a config uses for the layer.
    pub fn name(self) -> &'static str {
        match self {
            Layer::Normal => "normal",
            Layer::Visual => "visual",
            Layer::Reading => "reading",
            Layer::Placing => "placing",
        }
    }

    fn of(mode: Mode) -> Option<Self> {
        match mode {
            Mode::Normal => Some(Layer::Normal),
            Mode::Visual | Mode::VisualLine => Some(Layer::Visual),
            Mode::Reading => Some(Layer::Reading),
            Mode::Placing => Some(Layer::Placing),
            Mode::Insert | Mode::CommandLine | Mode::Leader => None,
        }
    }
}

/// What a sequence of keys does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Command(Command),
    /// A name the host handles itself, as a leader action does.
    Action(String),
}

/// What a key does, given the keys already waiting for the rest of their sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Run(Command),
    Action(String),
    /// The keys so far begin a longer sequence.
    Await,
    Ignore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    preset: Preset,
    layers: BTreeMap<Layer, BTreeMap<Vec<Key>, Target>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::preset(Preset::Vim)
    }
}

impl Keymap {
    pub fn preset(preset: Preset) -> Self {
        let mut keymap = Self {
            preset,
            layers: BTreeMap::new(),
        };
        match preset {
            Preset::Vim => vim(&mut keymap),
            Preset::Helix => helix(&mut keymap),
        }
        reading_and_placing(&mut keymap);
        handed_on(&mut keymap);
        keymap
    }

    pub fn kind(&self) -> Preset {
        self.preset
    }

    /// Binds `keys`, written as a config writes them, to a Command or host action name.
    /// `"none"` takes the binding away. Bindings that would hide this one, or that this one
    /// would hide, go, so the newest binding always works.
    pub fn bind(&mut self, layer: Layer, keys: &str, name: &str) -> Result<(), String> {
        let keys = parse_keys(keys)?;
        let table = self.layers.entry(layer).or_default();
        table.retain(|bound, _| !(bound.starts_with(&keys) || keys.starts_with(bound)));
        if name != "none" {
            let target = match Command::named(name) {
                Some(command) => Target::Command(command),
                None => Target::Action(name.to_string()),
            };
            table.insert(keys, target);
        }
        Ok(())
    }

    /// Every binding in a layer, in key order.
    pub fn bindings(&self, layer: Layer) -> impl Iterator<Item = (&[Key], &Target)> {
        self.layers
            .get(&layer)
            .into_iter()
            .flatten()
            .map(|(keys, target)| (keys.as_slice(), target))
    }

    fn put(&mut self, layer: Layer, keys: &str, command: Command) {
        let keys = parse_keys(keys).expect("a preset's keys parse");
        self.layers
            .entry(layer)
            .or_default()
            .insert(keys, Target::Command(command));
    }

    fn put_action(&mut self, layer: Layer, keys: &str, name: &str) {
        let keys = parse_keys(keys).expect("a preset's keys parse");
        self.layers
            .entry(layer)
            .or_default()
            .insert(keys, Target::Action(name.to_string()));
    }

    /// Whether `keys` is bound, or starts a longer sequence that is.
    pub(crate) fn is_bound(&self, mode: Mode, keys: &[Key]) -> bool {
        let Some(table) = Layer::of(mode).and_then(|layer| self.layers.get(&layer)) else {
            return false;
        };
        table
            .range(keys.to_vec()..)
            .next()
            .is_some_and(|(bound, _)| bound.starts_with(keys))
    }

    pub fn resolve(&self, mode: Mode, pending: &[Key], key: Key) -> Step {
        let Some(layer) = Layer::of(mode) else {
            return typing(mode, key);
        };
        let mut keys = pending.to_vec();
        keys.push(key);
        let Some(table) = self.layers.get(&layer) else {
            return Step::Ignore;
        };
        if let Some(target) = table.get(&keys) {
            return match target {
                Target::Command(command) => Step::Run(*command),
                Target::Action(name) => Step::Action(name.clone()),
            };
        }
        if self.is_bound(mode, &keys) {
            Step::Await
        } else {
            Step::Ignore
        }
    }
}

/// The modes that take what's typed.
fn typing(mode: Mode, key: Key) -> Step {
    match mode {
        Mode::Insert => match key {
            Key::Char(c) => Step::Run(Command::Insert(c)),
            Key::Enter => Step::Run(Command::Insert('\n')),
            Key::Backspace => Step::Run(Command::DeleteBackward),
            Key::Escape => Step::Run(Command::ExitInsert),
            Key::Ctrl(_) | Key::Alt(_) => Step::Ignore,
        },
        Mode::CommandLine => match key {
            Key::Char(c) => Step::Run(Command::CommandInput(c)),
            Key::Enter => Step::Run(Command::CommandSubmit),
            Key::Backspace => Step::Run(Command::CommandBackspace),
            Key::Escape => Step::Run(Command::CommandCancel),
            Key::Ctrl(_) | Key::Alt(_) => Step::Ignore,
        },
        Mode::Leader => match key {
            Key::Char(c) => Step::Run(Command::LeaderInput(c)),
            Key::Backspace => Step::Run(Command::LeaderBack),
            Key::Escape | Key::Ctrl('g') => Step::Run(Command::LeaderCancel),
            Key::Enter | Key::Ctrl(_) | Key::Alt(_) => Step::Ignore,
        },
        Mode::Normal | Mode::Visual | Mode::VisualLine | Mode::Reading | Mode::Placing => {
            Step::Ignore
        }
    }
}

/// Reads keys as a config writes them: separated by spaces, as `g g`, or run together, as
/// `gg`. A key is a character, `space`, `esc`, `enter`, `backspace`, or `ctrl-` or `alt-`
/// before a character.
pub fn parse_keys(text: &str) -> Result<Vec<Key>, String> {
    let mut keys = Vec::new();
    for word in text.split_whitespace() {
        match named_key(word)? {
            Some(key) => keys.push(key),
            None => keys.extend(word.chars().map(Key::Char)),
        }
    }
    if keys.is_empty() {
        return Err("no keys given".to_string());
    }
    Ok(keys)
}

fn named_key(word: &str) -> Result<Option<Key>, String> {
    let held = |rest: &str| {
        let mut chars = rest.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(c),
            _ if rest == "space" => Ok(' '),
            _ => Err(format!("not a key: {word}")),
        }
    };
    for prefix in ["ctrl-", "C-"] {
        if let Some(rest) = word.strip_prefix(prefix) {
            return held(rest).map(|c| Some(Key::Ctrl(c)));
        }
    }
    for prefix in ["alt-", "opt-", "A-"] {
        if let Some(rest) = word.strip_prefix(prefix) {
            return held(rest).map(|c| Some(Key::Alt(c)));
        }
    }
    Ok(match word {
        "space" => Some(Key::Char(' ')),
        "esc" | "escape" => Some(Key::Escape),
        "enter" | "ret" => Some(Key::Enter),
        "backspace" => Some(Key::Backspace),
        _ => None,
    })
}

const OPERATORS: [(char, Operator); 3] = [
    ('d', Operator::Delete),
    ('c', Operator::Change),
    ('y', Operator::Yank),
];

const MOTIONS: [(char, Motion); 6] = [
    ('h', Motion::Left),
    ('l', Motion::Right),
    ('w', Motion::WordForward),
    ('b', Motion::WordBackward),
    ('0', Motion::LineStart),
    ('$', Motion::LineEnd),
];

const SCOPES: [(char, Scope); 3] = [
    ('i', Scope::Item),
    ('h', Scope::Heading),
    ('b', Scope::Block),
];

fn vim(keymap: &mut Keymap) {
    use Command as C;
    use Layer::{Normal, Visual};
    for layer in [Normal, Visual] {
        for (keys, command) in [
            ("h", C::MoveLeft),
            ("j", C::MoveDown),
            ("k", C::MoveUp),
            ("l", C::MoveRight),
            ("w", C::WordForward),
            ("b", C::WordBackward),
            ("0", C::LineStart),
            ("$", C::LineEnd),
            ("G", C::GoToBottom),
            ("gg", C::GoToTop),
            ("n", C::SearchNext),
            ("N", C::SearchPrevious),
            ("[[", C::PreviousHeading),
            ("]]", C::NextHeading),
            ("[e", C::Restructure(Restructure::MoveUp)),
            ("]e", C::Restructure(Restructure::MoveDown)),
            ("v", C::ToggleVisual { lines: false }),
            ("V", C::ToggleVisual { lines: true }),
            ("m", C::StartPlacing),
            ("space", C::OpenLeader),
        ] {
            keymap.put(layer, keys, command);
        }
    }
    for (keys, command) in [
        ("za", C::ToggleFold),
        ("<<", C::Restructure(Restructure::Promote)),
        (">>", C::Restructure(Restructure::Demote)),
        ("i", C::EnterInsert),
        ("a", C::AppendAfterCursor),
        ("A", C::AppendAtLineEnd),
        ("o", C::OpenBelow),
        ("O", C::OpenAbove),
        ("u", C::Undo),
        ("ctrl-r", C::Redo),
        (":", C::OpenCommandLine),
        ("x", C::Operate(Operator::Delete, Motion::Right)),
        ("D", C::Operate(Operator::Delete, Motion::LineEnd)),
        ("C", C::Operate(Operator::Change, Motion::LineEnd)),
        ("p", C::PasteAfter),
        ("P", C::PasteBefore),
        ("/", C::OpenSearch),
    ] {
        keymap.put(Normal, keys, command);
    }
    for (key, operator) in OPERATORS {
        keymap.put(Normal, &format!("{key}{key}"), C::OperateLines(operator));
        for (motion_key, motion) in MOTIONS {
            keymap.put(
                Normal,
                &format!("{key}{motion_key}"),
                C::Operate(operator, motion),
            );
        }
        for (object_key, scope) in SCOPES {
            for (around, inner) in [('a', false), ('i', true)] {
                let object = TextObject { scope, inner };
                keymap.put(
                    Normal,
                    &format!("{key}{around}{object_key}"),
                    C::OperateObject(operator, object),
                );
            }
        }
    }

    for (keys, command) in [
        ("esc", C::ExitVisual),
        ("o", C::SwapSelectionEnds),
        ("-", C::NarrowSelection),
        ("d", C::OperateSelection(Operator::Delete)),
        ("x", C::OperateSelection(Operator::Delete)),
        ("c", C::OperateSelection(Operator::Change)),
        ("y", C::OperateSelection(Operator::Yank)),
        (">", C::Restructure(Restructure::Demote)),
        ("<", C::Restructure(Restructure::Promote)),
        ("ai", C::WidenSelection),
    ] {
        keymap.put(Visual, keys, command);
    }
    select_objects(keymap, Visual, "a", "i");
}

/// The text objects, after `around` and `inner`. Around an Item is left to widening.
fn select_objects(keymap: &mut Keymap, layer: Layer, around: &str, inner: &str) {
    for (object_key, scope) in SCOPES {
        let inner_object = TextObject { scope, inner: true };
        keymap.put(
            layer,
            &format!("{inner}{object_key}"),
            Command::SelectObject(inner_object),
        );
        if scope != Scope::Item {
            let object = TextObject {
                scope,
                inner: false,
            };
            keymap.put(
                layer,
                &format!("{around}{object_key}"),
                Command::SelectObject(object),
            );
        }
    }
    keymap.put(layer, &format!("{around}i"), Command::WidenSelection);
}

fn helix(keymap: &mut Keymap) {
    use Command as C;
    use Layer::{Normal, Visual};
    for layer in [Normal, Visual] {
        for (keys, command) in [
            ("h", C::MoveLeft),
            ("j", C::MoveDown),
            ("k", C::MoveUp),
            ("l", C::MoveRight),
            ("G", C::GoToBottom),
            ("gg", C::GoToTop),
            ("ge", C::GoToBottom),
            ("gh", C::LineStart),
            ("gl", C::LineEnd),
            ("n", C::SearchNext),
            ("N", C::SearchPrevious),
            ("[h", C::PreviousHeading),
            ("]h", C::NextHeading),
            ("[e", C::Restructure(Restructure::MoveUp)),
            ("]e", C::Restructure(Restructure::MoveDown)),
            (">", C::Restructure(Restructure::Demote)),
            ("<", C::Restructure(Restructure::Promote)),
            ("x", C::SelectLine),
            ("%", C::SelectAll),
            (";", C::ExitVisual),
            ("alt-;", C::SwapSelectionEnds),
            ("alt-o", C::WidenSelection),
            ("alt-i", C::NarrowSelection),
            ("d", C::OperateSelection(Operator::Delete)),
            ("c", C::OperateSelection(Operator::Change)),
            ("y", C::OperateSelection(Operator::Yank)),
            ("p", C::PasteAfter),
            ("P", C::PasteBefore),
            ("i", C::EnterInsert),
            ("a", C::AppendAfterCursor),
            ("I", C::InsertAtLineStart),
            ("A", C::AppendAtLineEnd),
            ("o", C::OpenBelow),
            ("O", C::OpenAbove),
            ("u", C::Undo),
            ("U", C::Redo),
            ("v", C::ToggleVisual { lines: false }),
            ("M", C::StartPlacing),
            ("za", C::ToggleFold),
            ("/", C::OpenSearch),
            (":", C::OpenCommandLine),
            ("space", C::OpenLeader),
        ] {
            keymap.put(layer, keys, command);
        }
        select_objects(keymap, layer, "ma", "mi");
    }
    for (keys, command) in [
        ("w", C::SelectWordForward),
        ("b", C::SelectWordBackward),
        ("esc", C::ExitVisual),
    ] {
        keymap.put(Normal, keys, command);
    }
    // Select mode stretches the selection, so words move its far end like any other motion.
    for (keys, command) in [
        ("w", C::WordForward),
        ("b", C::WordBackward),
        ("esc", C::ToggleVisual { lines: false }),
    ] {
        keymap.put(Visual, keys, command);
    }
}

/// Keys every preset hands on to the host by name, because what they do depends on what the
/// host's text means: following a link, coming back from one, acting on the line, and finding
/// a file. A host that has none of these leaves the names unhandled.
pub const HANDED_ON: &[(&str, &str)] = &[
    ("gd", "link.follow"),
    ("gf", "file.find"),
    ("ctrl-o", "link.back"),
    ("enter", "line.activate"),
];

fn handed_on(keymap: &mut Keymap) {
    for &(keys, name) in HANDED_ON {
        keymap.put_action(Layer::Normal, keys, name);
        // Helix keeps a selection in Normal mode, so its Visual mode has the same keys,
        // except Enter.
        if keymap.preset == Preset::Helix && keys != "enter" {
            keymap.put_action(Layer::Visual, keys, name);
        }
    }
    keymap.put_action(Layer::Reading, "ctrl-o", "link.back");
}

/// Reading and Placing work the same in every preset, since neither Vim nor Helix has them.
fn reading_and_placing(keymap: &mut Keymap) {
    use Command as C;
    for (keys, command) in [
        ("j", C::Reader(Reader::Down)),
        ("k", C::Reader(Reader::Up)),
        ("ctrl-d", C::Reader(Reader::PageDown)),
        ("ctrl-u", C::Reader(Reader::PageUp)),
        ("gg", C::Reader(Reader::Top)),
        ("G", C::Reader(Reader::Bottom)),
        ("n", C::Reader(Reader::NextTask)),
        ("N", C::Reader(Reader::PreviousTask)),
        ("x", C::Reader(Reader::ToggleTask)),
        ("enter", C::Reader(Reader::ToggleTask)),
        ("space", C::OpenLeader),
        ("esc", C::ToggleReading),
        ("i", C::InsertFromReading),
    ] {
        keymap.put(Layer::Reading, keys, command);
    }
    for (keys, command) in [
        ("j", C::PlaceDown),
        ("k", C::PlaceUp),
        ("m", C::PlaceConfirm),
        ("enter", C::PlaceConfirm),
        ("esc", C::PlaceCancel),
    ] {
        keymap.put(Layer::Placing, keys, command);
    }
}
