//! The panel's words, the app's and its own, translated.

use super::*;

/// What the panel says that's about the app, and how its own words are translated.
#[non_exhaustive]
pub struct Wording {
    /// The input's placeholder, such as "Ask about this pull request…".
    pub placeholder: String,
    /// The title of the conversation about nothing in particular, such as "All pull requests".
    pub general: String,
    /// Shown in an empty conversation, with `%{agent}` the agent's name and `%{topic}` what it's about.
    pub empty_topic: String,
    /// Shown in the empty conversation about nothing in particular, with `%{agent}`.
    pub empty_general: String,
    /// The header while the agent answers, naming the app's key to stop it, such as "Answering… ⌘. stops".
    pub answering: String,
    /// Translates the panel's own words, given in English with `%{name}` where something goes, which the panel fills
    /// after. [`Wording::english`] leaves them as they are.
    pub translate: Rc<dyn Fn(&str) -> String>,
}

impl Wording {
    /// Translates the panel's own words with `translate`, given each in English with `%{name}` where something goes.
    pub fn translated(mut self, translate: impl Fn(&str) -> String + 'static) -> Self {
        self.translate = Rc::new(translate);
        self
    }

    /// The panel's words in English, with the app's.
    pub fn english(
        placeholder: impl Into<String>,
        general: impl Into<String>,
        empty_topic: impl Into<String>,
        empty_general: impl Into<String>,
        answering: impl Into<String>,
    ) -> Wording {
        Wording {
            placeholder: placeholder.into(),
            general: general.into(),
            empty_topic: empty_topic.into(),
            empty_general: empty_general.into(),
            answering: answering.into(),
            translate: Rc::new(str::to_string),
        }
    }

    /// `english`, translated, with each `(name, value)` put in.
    pub(super) fn say(&self, english: &str, values: &[(&str, &str)]) -> String {
        fill(&(self.translate)(english), values)
    }
}

/// `text` as Markdown that shows it as it was written, for what's drawn with the kit's text view only so it can be
/// selected: every punctuation mark escaped, and each line break kept.
pub(super) fn literally(text: &str) -> String {
    text.lines()
        .map(|line| {
            line.chars().fold(String::new(), |mut out, c| {
                if c.is_ascii_punctuation() {
                    out.push('\\');
                }
                out.push(c);
                out
            })
        })
        .collect::<Vec<_>>()
        .join("  \n")
}

pub(super) fn fill(text: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(text.to_string(), |text, (name, value)| {
        text.replace(&format!("%{{{name}}}"), value)
    })
}
