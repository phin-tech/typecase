//! Reading what's typed in a filter bar, and writing it back, free of UI so an app's own reader can use it too. A
//! word `key:value` (or `+value`, for a kind with that sigil, or a word a kind lists on its own, such as `open`) is a
//! filter, `key:<value` and `key:>value` compare for an ordered kind, and every other word is text to search for.
//! What a value means, such as which day `fri` is, stays the app's.
//!
//! [`fuzzy`] matches typed letters against names, as a command palette does, and [`capture`] reads a line typed to add something, as `Pay rent fri 3pm +home due:+2w`, into its title, dates
//! and filters.

pub mod capture;
pub mod fuzzy;

pub use fuzzy::{Fuzzy, fuzzy_match, fuzzy_score};

/// One kind of filter an app offers: `repo:`, `author:`, `is:`…
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Kind {
    /// What's typed before the colon: `repo`.
    pub key: String,
    /// Other words for it: `in` for `channel`.
    pub aliases: Vec<String>,
    /// A character that starts a filter of this kind on its own, as `+` does a tag.
    pub sigil: Option<char>,
    /// What the `+ Filter` menu calls it: `Repository`.
    pub label: String,
    /// Whether any value will do, rather than only one of its choices.
    pub open: bool,
    /// Whether its values can be compared, as `due:<fri` asks for before.
    pub ordered: bool,
    /// Values that are written alone, as `open` is for `is:open`.
    pub words: Vec<String>,
    /// Whether it takes every `key:value` whose key no other kind has, keeping that key.
    pub any: bool,
}

impl Kind {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Kind {
        Kind {
            key: key.into(),
            aliases: vec![],
            sigil: None,
            label: label.into(),
            open: false,
            ordered: false,
            words: vec![],
            any: false,
        }
    }

    /// A kind for every `key:value` no other kind claims, such as a Field an app doesn't know by name. Its filters
    /// keep the key that was typed, and take any value.
    pub fn any(label: impl Into<String>) -> Kind {
        Kind {
            any: true,
            open: true,
            ..Kind::new("", label)
        }
    }

    /// Lets its values be compared: `key:<value` and `key:>value`.
    pub fn ordered(mut self) -> Kind {
        self.ordered = true;
        self
    }

    /// Values that are written alone: `open` means `is:open` when `is` lists it.
    pub fn words<S: Into<String>>(mut self, words: impl IntoIterator<Item = S>) -> Kind {
        self.words.extend(words.into_iter().map(Into::into));
        self
    }

    pub fn alias(mut self, alias: impl Into<String>) -> Kind {
        self.aliases.push(alias.into());
        self
    }

    pub fn sigil(mut self, sigil: char) -> Kind {
        self.sigil = Some(sigil);
        self
    }

    /// Takes any value, not only one of its choices.
    pub fn open(mut self) -> Kind {
        self.open = true;
        self
    }

    fn named(&self, name: &str) -> bool {
        self.key.eq_ignore_ascii_case(name)
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(name))
    }
}

/// A value a kind of filter can take, and what it's called.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Choice {
    pub value: String,
    pub title: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, title: impl Into<String>) -> Choice {
        Choice {
            value: value.into(),
            title: title.into(),
        }
    }

    /// A choice whose title is its value.
    pub fn plain(value: impl Into<String>) -> Choice {
        let value = value.into();
        Choice {
            title: value.clone(),
            value,
        }
    }
}

/// How a filter's value is compared: equal to it, or before or after it for an ordered kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Op {
    #[default]
    Is,
    Before,
    After,
}

impl Op {
    /// What's written between the colon and the value.
    pub fn sign(self) -> &'static str {
        match self {
            Op::Is => "",
            Op::Before => "<",
            Op::After => ">",
        }
    }

    /// The comparison `value` starts with, and the rest of it.
    pub fn split(value: &str) -> (Op, &str) {
        match value.as_bytes().first() {
            Some(b'<') => (Op::Before, &value[1..]),
            Some(b'>') => (Op::After, &value[1..]),
            _ => (Op::Is, value),
        }
    }
}

/// One filter: a kind's key and the value it's set to, or with `negated`, the value it mustn't be. `op` compares
/// for an ordered kind; the value stays as written, so `fri` means whichever Friday is next when the app reads it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Filter {
    pub key: String,
    pub value: String,
    pub negated: bool,
    pub op: Op,
}

impl Filter {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Filter {
        Filter {
            key: key.into(),
            value: value.into(),
            negated: false,
            op: Op::Is,
        }
    }

    /// A filter comparing with `value`: `due:<fri`.
    pub fn compared(key: impl Into<String>, op: Op, value: impl Into<String>) -> Filter {
        Filter {
            op,
            ..Filter::new(key, value)
        }
    }

    /// A filter that leaves out what has this value: `-repo:x`.
    pub fn not(key: impl Into<String>, value: impl Into<String>) -> Filter {
        Filter {
            negated: true,
            ..Filter::new(key, value)
        }
    }

    /// Leaving out what has the value, if `negated`.
    pub fn negated(mut self, negated: bool) -> Filter {
        self.negated = negated;
        self
    }

    /// Comparing with the value by `op`.
    pub fn op(mut self, op: Op) -> Filter {
        self.op = op;
        self
    }
}

/// A word without the `-` or `!` that leaves out what it names, and whether it had one.
pub fn negation(word: &str) -> (bool, &str) {
    match word.strip_prefix(['-', '!']) {
        Some(rest) if !rest.is_empty() => (true, rest),
        _ => (false, word),
    }
}

/// Text to search for: words that must all be found, and words that mustn't. A quoted phrase is one word; a word
/// after `-`, `!` or `NOT` is one to leave out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Search {
    pub words: Vec<String>,
    pub excluded: Vec<String>,
}

impl Search {
    pub fn parse(text: &str) -> Search {
        let mut search = Search::default();
        let mut not = false;
        let mut rest = text.trim();
        while !rest.is_empty() {
            let (negated, word, after) = if let Some(quoted) = rest.strip_prefix('"') {
                let end = quoted.find('"').unwrap_or(quoted.len());
                (false, &quoted[..end], quoted.get(end + 1..).unwrap_or(""))
            } else if let Some(quoted) = rest
                .strip_prefix(['-', '!'])
                .and_then(|r| r.strip_prefix('"'))
            {
                let end = quoted.find('"').unwrap_or(quoted.len());
                (true, &quoted[..end], quoted.get(end + 1..).unwrap_or(""))
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let (negated, word) = negation(&rest[..end]);
                (negated, word, &rest[end..])
            };
            rest = after.trim_start();
            if word == "NOT" && !negated {
                not = true;
                continue;
            }
            let word = word.trim().to_lowercase();
            if word.is_empty() {
                continue;
            }
            if negated || std::mem::take(&mut not) {
                search.excluded.push(word);
            } else {
                search.words.push(word);
            }
        }
        search
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.excluded.is_empty()
    }

    /// Whether `haystack` has every word and none of the excluded ones, ignoring case.
    pub fn matches(&self, haystack: &str) -> bool {
        let haystack = haystack.to_lowercase();
        self.words
            .iter()
            .all(|word| haystack.contains(word.as_str()))
            && !self
                .excluded
                .iter()
                .any(|word| haystack.contains(word.as_str()))
    }
}

/// Whether two filters are of one kind and name one value, whatever its case, as a person typing it would mean.
fn same_value(one: &Filter, other: &Filter) -> bool {
    one.key == other.key && one.value.eq_ignore_ascii_case(&other.value)
}

/// The key of the pill that holds searched-for text, which no kind may use.
pub const TEXT: &str = "text";

/// Everything a filter bar says: its filters, and the text to search for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Filters {
    pub pills: Vec<Filter>,
    pub text: String,
}

impl Filters {
    /// `pills`, and `text` to search for.
    pub fn new(pills: Vec<Filter>, text: impl Into<String>) -> Self {
        Self {
            pills,
            text: text.into(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pills.is_empty() && self.text.is_empty()
    }

    /// The values chosen for `key`, in the order they were added.
    pub fn values<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.pills
            .iter()
            .filter(move |filter| filter.key == key && !filter.negated)
            .map(|filter| filter.value.as_str())
    }

    /// The values `key` mustn't have.
    pub fn excluded<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.pills
            .iter()
            .filter(move |filter| filter.key == key && filter.negated)
            .map(|filter| filter.value.as_str())
    }

    /// The text to search for, read.
    pub fn search(&self) -> Search {
        Search::parse(&self.text)
    }

    pub fn has(&self, filter: &Filter) -> bool {
        self.pills.contains(filter)
    }

    /// Adds `filter`, or takes it away if it's there.
    pub fn toggle(&mut self, filter: Filter) {
        match self.pills.iter().position(|pill| *pill == filter) {
            Some(at) => {
                self.pills.remove(at);
            }
            None => self.pills.push(filter),
        }
    }

    /// Keeps only what has `filter`'s value of its kind: every other value of that kind is let go, and `filter` named.
    /// A heading's "only this" menu item, as a Corkboard column's is.
    pub fn only(&mut self, filter: Filter) {
        self.pills.retain(|pill| pill.key != filter.key);
        self.pills.push(filter.negated(false));
    }

    /// Lets what has `filter`'s value through as well as what's let through already: no longer left out, and named
    /// beside the others of its kind if any are named. With none named, every value but those left out is let
    /// through already, and naming this one would keep out the rest, so it's only no longer left out.
    pub fn also(&mut self, filter: Filter) {
        let filter = filter.negated(false);
        self.pills
            .retain(|pill| !(pill.negated && same_value(pill, &filter)));
        let named = self.values(&filter.key).next().is_some();
        let has = self
            .pills
            .iter()
            .any(|pill| !pill.negated && same_value(pill, &filter));
        if named && !has {
            self.pills.push(filter);
        }
    }

    /// Leaves out what has `filter`'s value: no longer named, and left out.
    pub fn hide(&mut self, filter: Filter) {
        self.pills.retain(|pill| !same_value(pill, &filter));
        self.pills.push(filter.negated(true));
    }

    /// Whether what has `filter`'s value is let through: it's not left out, and it's named if any of its kind are.
    /// What an app asks to show only the groups the filters keep, as the board's empty columns.
    pub fn keeps(&self, filter: &Filter) -> bool {
        let left_out = self
            .pills
            .iter()
            .any(|pill| pill.negated && same_value(pill, filter));
        let mut named = self
            .pills
            .iter()
            .filter(|pill| pill.key == filter.key && !pill.negated)
            .peekable();
        let unnamed = named.peek().is_none();
        !left_out && (unnamed || named.any(|pill| same_value(pill, filter)))
    }

    /// Every pill's id, the text's last.
    pub fn token_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.pills.iter().map(token_id).collect();
        if !self.text.is_empty() {
            ids.push(token_id(&Filter::new(TEXT, self.text.clone())));
        }
        ids
    }

    /// The filters as text that [`Filters::from_query`] reads back: each pill as `key:value` (`-key:value` for one
    /// that leaves things out, the value quoted if it has a space), then the text. An app keeps a saved search as
    /// this, since a person can read and write it.
    pub fn query(&self) -> String {
        let mut words: Vec<String> = self
            .pills
            .iter()
            .map(|filter| {
                let not = if filter.negated { "-" } else { "" };
                format!(
                    "{not}{}:{}{}",
                    filter.key,
                    filter.op.sign(),
                    quoted(&filter.value)
                )
            })
            .collect();
        if !self.text.is_empty() {
            words.push(self.text.clone());
        }
        words.join(" ")
    }

    /// What `text` says, read as the bar reads what's typed when Return is pressed, except that a value is taken as
    /// written rather than matched to a choice: a saved search may name a repository that has nothing open today.
    pub fn from_query(text: &str, kinds: &[Kind]) -> Filters {
        let mut filters = Filters::default();
        for part in parts(text, kinds) {
            match part {
                Part::Filter {
                    key,
                    value,
                    op,
                    negated,
                    ..
                } => {
                    let filter = Filter {
                        negated,
                        op,
                        ..Filter::new(key, value)
                    };
                    if !filters.has(&filter) {
                        filters.pills.push(filter);
                    }
                }
                Part::Text(text) => filters.text = text,
            }
        }
        filters
    }

    /// What a box of pills with these ids says.
    pub fn from_token_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Filters {
        let mut filters = Filters::default();
        for filter in ids.into_iter().filter_map(from_token_id) {
            if filter.key == TEXT {
                filters.text = filter.value;
            } else if !filters.pills.contains(&filter) {
                filters.pills.push(filter);
            }
        }
        filters
    }
}

/// A pill's id, which names its filter whatever its label says: `repo:phin-tech/redpen`, `-label:wip`, `due:<fri`.
/// A value that's equal but starts with a sign is marked `=`, so it reads back as itself.
pub fn token_id(filter: &Filter) -> String {
    let not = if filter.negated { "-" } else { "" };
    let sign = match filter.op {
        Op::Is if filter.value.starts_with(['<', '>', '=']) => "=",
        op => op.sign(),
    };
    format!("{not}{}:{sign}{}", filter.key, filter.value)
}

pub fn from_token_id(id: &str) -> Option<Filter> {
    let (negated, id) = match id.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, id),
    };
    let (key, value) = id.split_once(':')?;
    let (op, value) = match value.strip_prefix('=') {
        Some(value) => (Op::Is, value),
        None => Op::split(value),
    };
    Some(Filter {
        negated,
        op,
        ..Filter::new(key, value)
    })
}

/// Whether `name` could be a key a person typed: lowercase letters, digits, `-` and `_`, from a letter.
fn is_key(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The kind a word names, the key its filter has, and the value after its colon or sigil, or the word itself when
/// a kind lists it to stand alone. A key no kind has goes to the kind that takes [`Kind::any`], unless what follows
/// its colon starts `//`, as a link's does.
pub fn named<'a, 'k>(word: &'a str, kinds: &'k [Kind]) -> Option<(&'k Kind, String, &'a str)> {
    let mut chars = word.chars();
    if let Some(first) = chars.next()
        && let Some(kind) = kinds.iter().find(|kind| kind.sigil == Some(first))
    {
        return Some((kind, kind.key.clone(), chars.as_str()));
    }
    if let Some(kind) = kinds.iter().find(|kind| {
        kind.words
            .iter()
            .any(|alone| alone.eq_ignore_ascii_case(word))
    }) {
        return Some((kind, kind.key.clone(), word));
    }
    let (name, value) = word.split_once(':')?;
    if let Some(kind) = kinds.iter().find(|kind| !kind.any && kind.named(name)) {
        return Some((kind, kind.key.clone(), value));
    }
    let any = kinds.iter().find(|kind| kind.any)?;
    (is_key(name) && !value.starts_with("//")).then(|| (any, name.to_string(), value))
}

/// The word under the cursor, which starts at this byte of the text before it, never inside a pill.
pub fn word_start(before_cursor: &str, tokens_end: usize) -> usize {
    before_cursor
        .rfind(char::is_whitespace)
        .map_or(0, |at| at + 1)
        .max(tokens_end)
}

/// What suggestions fit the word being typed.
#[derive(Debug, PartialEq)]
pub enum Typing<'a, 'k> {
    /// The start of a kind's key.
    Key(&'a str),
    /// The start of a value for a kind, under a key, and whether it's one to leave out.
    Value(&'k Kind, String, &'a str, bool),
}

pub fn typing<'a, 'k>(word: &'a str, kinds: &'k [Kind]) -> Typing<'a, 'k> {
    let (negated, bare) = negation(word);
    match named(bare, kinds) {
        Some((kind, key, value)) => Typing::Value(kind, key, value, negated),
        None => Typing::Key(bare),
    }
}

/// One part of what was typed when Return was pressed.
#[derive(Debug, PartialEq)]
pub enum Part<'a, 'k> {
    /// A filter: its kind and key, the value typed, how it compares, and whether it's one to leave out.
    Filter {
        kind: &'k Kind,
        key: String,
        value: &'a str,
        op: Op,
        negated: bool,
    },
    Text(String),
}

/// `value`, in quotes if it has a space or is empty, so that [`parts`] reads it as one value.
pub fn quoted(value: &str) -> String {
    if value.is_empty() || value.contains(char::is_whitespace) {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

/// The words of `text`, split at spaces outside quotes, so `label:"good first issue"` and `"a phrase"` are one each.
pub fn words(text: &str) -> Vec<&str> {
    let (mut found, last) = typed_words(text);
    found.extend(Some(last).filter(|last| !last.is_empty()));
    found
}

/// The words of `text` as someone types them: those finished, with a space after them outside quotes, and the one
/// still being typed, which is empty after a space. A word with a quote left open is still being typed, spaces and
/// all, so a box can show `due:"10pm fri` as one word until its quote closes.
pub fn typed_words(text: &str) -> (Vec<&str>, &str) {
    let mut found = vec![];
    let mut start = None;
    let mut in_quotes = false;
    for (at, c) in text.char_indices() {
        if c == '"' {
            in_quotes = !in_quotes;
        }
        if c.is_whitespace() && !in_quotes {
            if let Some(from) = start.take() {
                found.push(&text[from..at]);
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    (found, start.map_or("", |from| &text[from..]))
}

/// `key:value` words become filters (`-key:value`, `!key:value` or `NOT key:value` ones that leave things out),
/// and the rest, together, the text to search for, which [`Search`] reads. A value in quotes, as in
/// `label:"good first issue"`, may have spaces.
pub fn parts<'a, 'k>(text: &'a str, kinds: &'k [Kind]) -> Vec<Part<'a, 'k>> {
    let mut found = vec![];
    let mut words: Vec<&str> = vec![];
    for word in self::words(text) {
        let (negated, bare) = negation(word);
        let named = named(bare, kinds).map(|(kind, key, value)| {
            let (op, value) = if kind.ordered {
                Op::split(value)
            } else {
                (Op::Is, value)
            };
            let value = value
                .strip_prefix('"')
                .map_or(value, |inner| inner.strip_suffix('"').unwrap_or(inner));
            (kind, key, value, op)
        });
        match named {
            Some((kind, key, value, op)) if !value.is_empty() => {
                // `NOT` before a filter belongs to it, not to the text.
                let not = words.last() == Some(&"NOT");
                if not {
                    words.pop();
                }
                found.push(Part::Filter {
                    kind,
                    key,
                    value,
                    op,
                    negated: negated || not,
                });
            }
            _ => words.push(word),
        }
    }
    if !words.is_empty() {
        found.push(Part::Text(words.join(" ")));
    }
    found
}

/// The value `typed` means for `kind`: a choice whose value or title it is, or with an open kind, itself.
pub fn resolve(kind: &Kind, typed: &str, choices: &[Choice]) -> Result<String, String> {
    let found = choices.iter().find(|choice| {
        choice.value.eq_ignore_ascii_case(typed) || choice.title.eq_ignore_ascii_case(typed)
    });
    match found {
        Some(choice) => Ok(choice.value.clone()),
        None if kind.open => Ok(typed.to_string()),
        None => Err(format!("No {} called {typed}", kind.label.to_lowercase())),
    }
}

/// The choices that could finish `typed`: those starting with it first, then those containing it.
pub fn matching<'c>(typed: &str, choices: &'c [Choice]) -> Vec<&'c Choice> {
    let typed = typed.to_lowercase();
    let starts = |text: &str| text.to_lowercase().starts_with(&typed);
    let contains = |text: &str| text.to_lowercase().contains(&typed);
    let mut found: Vec<&Choice> = choices
        .iter()
        .filter(|choice| starts(&choice.value) || starts(&choice.title))
        .collect();
    found.extend(choices.iter().filter(|choice| {
        !(starts(&choice.value) || starts(&choice.title))
            && (contains(&choice.value) || contains(&choice.title))
    }));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `parts` gives for a kind's filter, equal and under its own key.
    fn plain<'a, 'k>(kind: &'k Kind, value: &'a str, negated: bool) -> Part<'a, 'k> {
        Part::Filter {
            kind,
            key: kind.key.clone(),
            value,
            op: Op::Is,
            negated,
        }
    }

    fn kinds() -> Vec<Kind> {
        vec![
            Kind::new("repo", "Repository").alias("in"),
            Kind::new("author", "Author").alias("from").open(),
            Kind::new("label", "Label").sigil('+'),
        ]
    }

    #[test]
    fn a_word_names_a_kind_by_its_key_an_alias_or_its_sigil() {
        let kinds = kinds();
        assert_eq!(
            named("repo:a/b", &kinds).map(|(k, _, v)| (k.key.as_str(), v)),
            Some(("repo", "a/b"))
        );
        assert_eq!(
            named("IN:a/b", &kinds).map(|(k, _, v)| (k.key.as_str(), v)),
            Some(("repo", "a/b"))
        );
        assert_eq!(
            named("+bug", &kinds).map(|(k, _, v)| (k.key.as_str(), v)),
            Some(("label", "bug"))
        );
        assert_eq!(named("nope:x", &kinds), None);
        assert_eq!(named("plain", &kinds), None);
    }

    #[test]
    fn typing_is_a_key_until_its_colon() {
        let kinds = kinds();
        assert_eq!(typing("rep", &kinds), Typing::Key("rep"));
        assert_eq!(
            typing("from:an", &kinds),
            Typing::Value(&kinds[1], "author".to_string(), "an", false)
        );
        assert_eq!(
            typing("-from:an", &kinds),
            Typing::Value(&kinds[1], "author".to_string(), "an", true)
        );
    }

    #[test]
    fn a_word_starts_after_a_space_or_a_pill() {
        assert_eq!(word_start("repo:a fo", 0), 7);
        assert_eq!(word_start("fo", 0), 0);
        assert_eq!(word_start("pill fo", 9), 9);
    }

    #[test]
    fn filters_are_split_from_words() {
        let kinds = kinds();
        assert_eq!(
            parts("fix repo:a/b the +bug  leak author:", &kinds),
            [
                plain(&kinds[0], "a/b", false),
                plain(&kinds[2], "bug", false),
                Part::Text("fix the leak author:".to_string()),
            ]
        );
    }

    #[test]
    fn a_value_is_a_choice_or_with_an_open_kind_anything() {
        let kinds = kinds();
        let repos = [Choice::new("phin-tech/redpen", "Red Pen")];
        assert_eq!(
            resolve(&kinds[0], "red pen", &repos),
            Ok("phin-tech/redpen".to_string())
        );
        assert_eq!(
            resolve(&kinds[0], "nope", &repos),
            Err("No repository called nope".to_string())
        );
        assert_eq!(resolve(&kinds[1], "ana", &[]), Ok("ana".to_string()));
    }

    #[test]
    fn matching_choices_start_with_it_then_contain_it() {
        let choices = [
            Choice::plain("acme/api"),
            Choice::plain("api-docs"),
            Choice::plain("web"),
        ];
        let found: Vec<_> = matching("api", &choices)
            .iter()
            .map(|c| c.value.as_str())
            .collect();
        assert_eq!(found, ["api-docs", "acme/api"]);
    }

    #[test]
    fn filters_round_trip_through_pill_ids() {
        let mut filters = Filters::default();
        filters.toggle(Filter::new("repo", "a/b"));
        filters.toggle(Filter::new("label", "bug"));
        filters.text = "leak: two words".to_string();
        let ids = filters.token_ids();
        assert_eq!(ids, ["repo:a/b", "label:bug", "text:leak: two words"]);
        assert_eq!(
            Filters::from_token_ids(ids.iter().map(String::as_str)),
            filters
        );
        filters.toggle(Filter::new("repo", "a/b"));
        assert_eq!(filters.values("repo").count(), 0);
    }

    #[test]
    fn a_filter_can_leave_things_out() {
        let kinds = kinds();
        assert_eq!(
            parts("-repo:a/b NOT +bug !author:bo keep NOT this", &kinds),
            [
                plain(&kinds[0], "a/b", true),
                plain(&kinds[2], "bug", true),
                plain(&kinds[1], "bo", true),
                Part::Text("keep NOT this".to_string()),
            ]
        );
        let not = Filter::not("label", "wip");
        assert_eq!(token_id(&not), "-label:wip");
        assert_eq!(from_token_id("-label:wip"), Some(not.clone()));
        let filters = Filters {
            pills: vec![Filter::new("label", "bug"), not],
            text: String::new(),
        };
        assert_eq!(filters.values("label").collect::<Vec<_>>(), ["bug"]);
        assert_eq!(filters.excluded("label").collect::<Vec<_>>(), ["wip"]);
    }

    #[test]
    fn a_quoted_value_keeps_its_spaces() {
        let kinds = kinds();
        assert_eq!(
            parts(
                r#"+"good first issue" "a phrase" -label:"won't fix" x"#,
                &kinds
            ),
            [
                plain(&kinds[2], "good first issue", false),
                plain(&kinds[2], "won't fix", true),
                Part::Text(r#""a phrase" x"#.to_string()),
            ]
        );
    }

    #[test]
    fn filters_round_trip_through_a_query() {
        let kinds = kinds();
        let filters = Filters {
            pills: vec![
                Filter::new("repo", "a/b"),
                Filter::not("label", "good first issue"),
                Filter::new("author", "ana"),
            ],
            text: r#"leak -flaky "audit log""#.to_string(),
        };
        let query = filters.query();
        assert_eq!(
            query,
            r#"repo:a/b -label:"good first issue" author:ana leak -flaky "audit log""#
        );
        assert_eq!(Filters::from_query(&query, &kinds), filters);
        assert_eq!(Filters::default().query(), "");
        assert!(Filters::from_query("  ", &kinds).is_empty());
    }

    #[test]
    fn a_query_reads_aliases_and_sigils_as_their_kind() {
        let kinds = kinds();
        let filters = Filters::from_query("in:a/b from:ana NOT +wip", &kinds);
        assert_eq!(filters.query(), "repo:a/b author:ana -label:wip");
    }

    #[test]
    fn search_keeps_phrases_and_leaves_out_words() {
        let search = Search::parse(r#"lease "audit log" -flaky NOT wip !"draft pr""#);
        assert_eq!(search.words, ["lease", "audit log"]);
        assert_eq!(search.excluded, ["flaky", "wip", "draft pr"]);
        assert!(search.matches("Lease the Audit Log"));
        assert!(!search.matches("lease the audit log, flaky"));
        assert!(!search.matches("lease audit"));
        assert!(Search::parse("  ").is_empty());
        assert_eq!(Search::parse("- -x").words, ["-"]);
    }

    /// The kinds an app like Microfiche reads its Queries with.
    fn notes() -> Vec<Kind> {
        vec![
            Kind::new("tag", "Tag").sigil('+').open(),
            Kind::new("due", "Due").ordered().open(),
            Kind::new("is", "State").words(["open", "overdue", "done"]),
            Kind::any("Field"),
        ]
    }

    #[test]
    fn words_being_typed_keep_an_open_quote_together() {
        assert_eq!(
            typed_words("todos due:\"10pm fri"),
            (vec!["todos"], "due:\"10pm fri")
        );
        assert_eq!(
            typed_words("todos due:\"10pm fri\" "),
            (vec!["todos", "due:\"10pm fri\""], "")
        );
        assert_eq!(words(" a  \"b c\" d"), ["a", "\"b c\"", "d"]);
    }

    #[test]
    fn an_ordered_kind_compares_and_keeps_the_value_as_written() {
        let kinds = notes();
        assert_eq!(
            parts("due:<fri due:>+1w due:2026-11-14", &kinds),
            [
                Part::Filter {
                    kind: &kinds[1],
                    key: "due".to_string(),
                    value: "fri",
                    op: Op::Before,
                    negated: false
                },
                Part::Filter {
                    kind: &kinds[1],
                    key: "due".to_string(),
                    value: "+1w",
                    op: Op::After,
                    negated: false
                },
                plain(&kinds[1], "2026-11-14", false),
            ]
        );
        // A kind that isn't ordered takes the sign as part of its value.
        assert_eq!(parts("+<b", &kinds), [plain(&kinds[0], "<b", false)]);
    }

    #[test]
    fn a_word_a_kind_lists_is_a_filter_on_its_own() {
        let kinds = notes();
        assert_eq!(
            parts("overdue -done opener", &kinds),
            [
                plain(&kinds[2], "overdue", false),
                plain(&kinds[2], "done", true),
                Part::Text("opener".to_string()),
            ]
        );
    }

    #[test]
    fn a_key_no_kind_has_goes_to_the_kind_for_any_keeping_its_key() {
        let kinds = notes();
        assert_eq!(
            parts("area:ops -team:web https://example.com Note:x", &kinds),
            [
                Part::Filter {
                    kind: &kinds[3],
                    key: "area".to_string(),
                    value: "ops",
                    op: Op::Is,
                    negated: false
                },
                Part::Filter {
                    kind: &kinds[3],
                    key: "team".to_string(),
                    value: "web",
                    op: Op::Is,
                    negated: true
                },
                Part::Text("https://example.com Note:x".to_string()),
            ]
        );
        // Without one, an unknown key is text as before.
        assert_eq!(
            parts("area:ops", &self::kinds()),
            [Part::Text("area:ops".to_string())]
        );
    }

    #[test]
    fn comparisons_words_and_any_key_are_written_back_as_they_read() {
        let kinds = notes();
        let text = "-due:<fri overdue area:ops +home pay rent";
        let filters = Filters::from_query(text, &kinds);
        assert_eq!(
            filters.pills,
            [
                Filter {
                    negated: true,
                    ..Filter::compared("due", Op::Before, "fri")
                },
                Filter::new("is", "overdue"),
                Filter::new("area", "ops"),
                Filter::new("tag", "home"),
            ]
        );
        assert_eq!(filters.text, "pay rent");
        let written = filters.query();
        assert_eq!(written, "-due:<fri is:overdue area:ops tag:home pay rent");
        assert_eq!(Filters::from_query(&written, &kinds), filters);
    }

    #[test]
    fn a_pills_id_keeps_its_comparison_and_a_value_that_starts_with_a_sign() {
        for filter in [
            Filter::compared("due", Op::After, "today"),
            Filter::new("tag", "<b"),
            Filter::not("due", "=x"),
        ] {
            assert_eq!(from_token_id(&token_id(&filter)), Some(filter));
        }
    }

    #[test]
    fn only_also_and_hide_narrow_a_kind_to_one_value_add_others_and_leave_one_out() {
        let kinds = kinds();
        let mut filters = Filters::from_query("label:bug author:sam", &kinds);
        filters.only(Filter::new("repo", "typecase"));
        assert_eq!(filters.query(), "label:bug author:sam repo:typecase");
        filters.only(Filter::new("label", "ui"));
        assert_eq!(
            filters.query(),
            "author:sam repo:typecase label:ui",
            "the kind's other values let go"
        );
        filters.also(Filter::new("label", "docs"));
        assert_eq!(
            filters.query(),
            "author:sam repo:typecase label:ui label:docs"
        );
        filters.also(Filter::new("label", "UI"));
        assert_eq!(
            filters.query(),
            "author:sam repo:typecase label:ui label:docs",
            "named already, whatever its case"
        );
        filters.hide(Filter::new("label", "docs"));
        assert_eq!(
            filters.query(),
            "author:sam repo:typecase label:ui -label:docs"
        );
    }

    #[test]
    fn also_with_nothing_of_its_kind_named_only_stops_leaving_it_out() {
        let kinds = kinds();
        let mut filters = Filters::from_query("-label:bug author:sam", &kinds);
        filters.also(Filter::new("label", "bug"));
        assert_eq!(
            filters.query(),
            "author:sam",
            "naming it would keep out every other label"
        );
    }

    #[test]
    fn filters_keep_a_value_not_left_out_and_named_if_its_kind_is() {
        let kinds = kinds();
        let keeps = |query: &str, value: &str| {
            Filters::from_query(query, &kinds).keeps(&Filter::new("label", value))
        };
        assert!(keeps("author:sam", "bug"), "no label named, so every label");
        assert!(keeps("label:bug label:ui", "Bug"));
        assert!(!keeps("label:ui", "bug"));
        assert!(!keeps("-label:bug", "bug"));
        assert!(keeps("-label:bug", "ui"));
    }
}
