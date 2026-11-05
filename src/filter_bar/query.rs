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

/// One filter: a kind's key and the value it's set to, or with `negated`, the value it mustn't be.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Filter {
    pub key: String,
    pub value: String,
    pub negated: bool,
}

impl Filter {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Filter {
        Filter {
            key: key.into(),
            value: value.into(),
            negated: false,
        }
    }

    /// A filter that leaves out what has this value: `-repo:x`.
    pub fn not(key: impl Into<String>, value: impl Into<String>) -> Filter {
        Filter {
            negated: true,
            ..Filter::new(key, value)
        }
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
                format!("{not}{}:{}", filter.key, quoted(&filter.value))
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
                Part::Filter(kind, value, negated) => {
                    let filter = Filter {
                        negated,
                        ..Filter::new(&kind.key, value)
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

/// A pill's id, which names its filter whatever its label says: `repo:phin-tech/redpen`, `-label:wip`.
pub fn token_id(filter: &Filter) -> String {
    let not = if filter.negated { "-" } else { "" };
    format!("{not}{}:{}", filter.key, filter.value)
}

pub fn from_token_id(id: &str) -> Option<Filter> {
    let (negated, id) = match id.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, id),
    };
    let (key, value) = id.split_once(':')?;
    Some(Filter {
        negated,
        ..Filter::new(key, value)
    })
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
    /// The start of a value for a kind, and whether it's one to leave out.
    Value(&'k Kind, &'a str, bool),
}

pub fn typing<'a, 'k>(word: &'a str, kinds: &'k [Kind]) -> Typing<'a, 'k> {
    let (negated, bare) = negation(word);
    match named(bare, kinds) {
        Some((kind, value)) => Typing::Value(kind, value, negated),
        None => Typing::Key(bare),
    }
}

/// One part of what was typed when Return was pressed.
#[derive(Debug, PartialEq)]
pub enum Part<'a, 'k> {
    /// A kind, the value typed, and whether it's one to leave out.
    Filter(&'k Kind, &'a str, bool),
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
fn words(text: &str) -> Vec<&str> {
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
    if let Some(from) = start {
        found.push(&text[from..]);
    }
    found
}

/// `key:value` words become filters (`-key:value`, `!key:value` or `NOT key:value` ones that leave things out),
/// and the rest, together, the text to search for, which [`Search`] reads. A value in quotes, as in
/// `label:"good first issue"`, may have spaces.
pub fn parts<'a, 'k>(text: &'a str, kinds: &'k [Kind]) -> Vec<Part<'a, 'k>> {
    let mut found = vec![];
    let mut words: Vec<&str> = vec![];
    for word in self::words(text) {
        let (negated, bare) = negation(word);
        let named = named(bare, kinds).map(|(kind, value)| {
            let value = value
                .strip_prefix('"')
                .map_or(value, |inner| inner.strip_suffix('"').unwrap_or(inner));
            (kind, value)
        });
        match named {
            Some((kind, value)) if !value.is_empty() => {
                // `NOT` before a filter belongs to it, not to the text.
                let not = words.last() == Some(&"NOT");
                if not {
                    words.pop();
                }
                found.push(Part::Filter(kind, value, negated || not));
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
        assert_eq!(
            typing("from:an", &kinds),
            Typing::Value(&kinds[1], "an", false)
        );
        assert_eq!(
            typing("-from:an", &kinds),
            Typing::Value(&kinds[1], "an", true)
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
                Part::Filter(&kinds[0], "a/b", false),
                Part::Filter(&kinds[2], "bug", false),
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
                Part::Filter(&kinds[0], "a/b", true),
                Part::Filter(&kinds[2], "bug", true),
                Part::Filter(&kinds[1], "bo", true),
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
                Part::Filter(&kinds[2], "good first issue", false),
                Part::Filter(&kinds[2], "won't fix", true),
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
}
