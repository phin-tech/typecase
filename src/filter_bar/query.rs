//! Reading what's typed in a filter bar, free of UI so tests reach it. A word `key:value` (or `+value`, for a kind
//! with that sigil) is a filter; every other word is text to search for.

/// One kind of filter an app offers: `repo:`, `author:`, `is:`…
#[derive(Clone, Debug, PartialEq, Eq)]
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
}

impl Kind {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Kind {
        Kind {
            key: key.into(),
            aliases: vec![],
            sigil: None,
            label: label.into(),
            open: false,
        }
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

/// One filter: a kind's key and the value it's set to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Filter {
    pub key: String,
    pub value: String,
}

impl Filter {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Filter {
        Filter {
            key: key.into(),
            value: value.into(),
        }
    }
}

/// The key of the pill that holds searched-for text, which no kind may use.
pub const TEXT: &str = "text";

/// Everything a filter bar says: its filters, and the text to search for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub pills: Vec<Filter>,
    pub text: String,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self.pills.is_empty() && self.text.is_empty()
    }

    /// The values chosen for `key`, in the order they were added.
    pub fn values<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.pills
            .iter()
            .filter(move |filter| filter.key == key)
            .map(|filter| filter.value.as_str())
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

    /// Every pill's id, the text's last.
    pub fn token_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.pills.iter().map(token_id).collect();
        if !self.text.is_empty() {
            ids.push(token_id(&Filter::new(TEXT, self.text.clone())));
        }
        ids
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

/// A pill's id, which names its filter whatever its label says: `repo:phin-tech/redpen`.
pub fn token_id(filter: &Filter) -> String {
    format!("{}:{}", filter.key, filter.value)
}

pub fn from_token_id(id: &str) -> Option<Filter> {
    let (key, value) = id.split_once(':')?;
    Some(Filter::new(key, value))
}

/// The kind a word names, and the value after its colon or sigil.
pub fn named<'a, 'k>(word: &'a str, kinds: &'k [Kind]) -> Option<(&'k Kind, &'a str)> {
    let mut chars = word.chars();
    if let Some(first) = chars.next()
        && let Some(kind) = kinds.iter().find(|kind| kind.sigil == Some(first))
    {
        return Some((kind, chars.as_str()));
    }
    let (name, value) = word.split_once(':')?;
    let kind = kinds.iter().find(|kind| kind.named(name))?;
    Some((kind, value))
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
    /// The start of a value for a kind.
    Value(&'k Kind, &'a str),
}

pub fn typing<'a, 'k>(word: &'a str, kinds: &'k [Kind]) -> Typing<'a, 'k> {
    match named(word, kinds) {
        Some((kind, value)) => Typing::Value(kind, value),
        None => Typing::Key(word),
    }
}

/// One part of what was typed when Return was pressed.
#[derive(Debug, PartialEq)]
pub enum Part<'a, 'k> {
    Filter(&'k Kind, &'a str),
    Text(String),
}

/// `key:value` words become filters, and the rest, together, the text to search for.
pub fn parts<'a, 'k>(text: &'a str, kinds: &'k [Kind]) -> Vec<Part<'a, 'k>> {
    let mut found = vec![];
    let mut words = vec![];
    for word in text.split_whitespace() {
        match named(word, kinds) {
            Some((kind, value)) if !value.is_empty() => found.push(Part::Filter(kind, value)),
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
            named("repo:a/b", &kinds).map(|(k, v)| (k.key.as_str(), v)),
            Some(("repo", "a/b"))
        );
        assert_eq!(
            named("IN:a/b", &kinds).map(|(k, v)| (k.key.as_str(), v)),
            Some(("repo", "a/b"))
        );
        assert_eq!(
            named("+bug", &kinds).map(|(k, v)| (k.key.as_str(), v)),
            Some(("label", "bug"))
        );
        assert_eq!(named("nope:x", &kinds), None);
        assert_eq!(named("plain", &kinds), None);
    }

    #[test]
    fn typing_is_a_key_until_its_colon() {
        let kinds = kinds();
        assert_eq!(typing("rep", &kinds), Typing::Key("rep"));
        assert_eq!(typing("from:an", &kinds), Typing::Value(&kinds[1], "an"));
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
                Part::Filter(&kinds[0], "a/b"),
                Part::Filter(&kinds[2], "bug"),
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
}
