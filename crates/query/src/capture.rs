//! Reading a line typed to add something, as `Pay rent fri 3pm +home due:+2w`: the title, a date written at its
//! start or end, dates under a key such as `due:`, and filters read the way the filter bar reads them. From
//! Microfiche's Capture, made general.

use typecase_dates::{Moment, leading_date, resolve_date};

use crate::{Filter, Kind, named, words};

/// What a quick-add line says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Capture {
    /// The words that are neither a date nor a filter: `Pay rent`.
    pub title: String,
    /// The date written alone at the start or end of the line: `fri 3pm` in `Pay rent fri 3pm`.
    pub date: Option<Moment>,
    /// Dates under a key the app reads as dates, in the order written: `due:+2w`, or `due:fri 3pm` with the words
    /// after it. A key given twice keeps its last.
    pub dates: Vec<(String, Moment)>,
    /// Every other `key:value`, and `+home` for a kind with that sigil, under the kind's own key. A value under a
    /// date key that isn't a date stays here as typed, for the app to point out.
    pub filters: Vec<Filter>,
}

/// A word with the sign of an offset and a number after it, as `+2w` is: a date, even with a `+` tag kind.
fn offset(word: &str, now: Moment) -> bool {
    word.strip_prefix(['+', '-'])
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        && resolve_date(word, now, now).is_some()
}

/// Words that are only numbers, such as `2` or `-5`, which are too often not a date to read as one alone.
fn only_numbers(words: &[&str]) -> bool {
    words.iter().all(|word| {
        let digits = word.trim_start_matches(['+', '-']);
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The filter `word` is, its kind, key and value, if it names a kind by a key or a sigil.
fn filter<'a, 'k>(
    word: &'a str,
    kinds: &'k [Kind],
    now: Moment,
) -> Option<(&'k Kind, String, &'a str)> {
    if offset(word, now) {
        return None;
    }
    let (kind, key, value) = named(word, kinds)?;
    let sigil = kind.sigil.is_some_and(|sigil| word.starts_with(sigil));
    (sigil || word.contains(':')).then_some((kind, key, unquoted(value)))
}

fn unquoted(word: &str) -> &str {
    word.strip_prefix('"')
        .map_or(word, |inner| inner.strip_suffix('"').unwrap_or(inner))
}

impl Capture {
    /// Reads `text`. A word naming one of `kinds` is a filter as in a filter bar, except that a kind's words
    /// written alone, such as `open`, stay in the title, since a title is made of words like them. A kind whose key
    /// is in `date_keys` takes a date, read with `typecase-dates` from its value and the words after it up to the
    /// next filter, so `due:fri 3pm` and `due:"fri 3pm"` are one date. Of the other words, as many at the start as
    /// read as a date, or else at the end, are [`Capture::date`]; numbers alone, such as `2`, aren't. Words in
    /// quotes stay in the title, without their quotes, so `"Sun cream"` is no Sunday.
    pub fn read(text: &str, kinds: &[Kind], date_keys: &[&str], now: Moment) -> Capture {
        let filter = |word| filter(word, kinds, now);
        let dated = |kind: &Kind| {
            date_keys
                .iter()
                .any(|key| kind.key.eq_ignore_ascii_case(key))
        };
        let words = words(text);
        let mut capture = Capture::default();
        let mut title: Vec<&str> = vec![];
        let mut at = 0;
        while at < words.len() {
            let word = words[at];
            at += 1;
            let Some((kind, key, value)) = filter(word) else {
                title.push(word);
                continue;
            };
            if dated(kind) {
                let mut value_words: Vec<&str> = value.split_whitespace().collect();
                let held = value_words.len();
                let stop = words[at..]
                    .iter()
                    .position(|word| filter(word).is_some())
                    .map_or(words.len(), |offset| at + offset);
                value_words.extend(&words[at..stop]);
                if let Some((date, count)) = leading_date(&value_words, now)
                    && count >= held
                {
                    capture.dates.retain(|(had, _)| *had != key);
                    capture.dates.push((key, date));
                    at += count - held;
                    continue;
                }
            }
            if value.is_empty() {
                title.push(word);
            } else {
                capture.filters.push(Filter::new(key, value));
            }
        }
        let loose = |words: &[&str]| {
            leading_date(words, now).filter(|(_, count)| !only_numbers(&words[..*count]))
        };
        if let Some((date, count)) = loose(&title) {
            capture.date = Some(date);
            title.drain(..count);
        } else if let Some((start, date)) = (title.len().saturating_sub(6).max(1)..title.len())
            .find_map(|start| {
                let rest = &title[start..];
                loose(rest)
                    .filter(|(_, count)| *count == rest.len())
                    .map(|(date, _)| (start, date))
            })
        {
            capture.date = Some(date);
            title.truncate(start);
        }
        let title: Vec<&str> = title.into_iter().map(unquoted).collect();
        capture.title = title.join(" ");
        capture
    }

    /// The values of the filters under `key`, in the order written: the tags, for `tag`.
    pub fn values<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.filters
            .iter()
            .filter(move |filter| filter.key == key)
            .map(|filter| filter.value.as_str())
    }

    /// The date under `key`: `due`'s.
    pub fn date_for(&self, key: &str) -> Option<Moment> {
        self.dates
            .iter()
            .find_map(|(had, date)| (had == key).then_some(*date))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Saturday.
    const NOW: &str = "2026-10-31T14:05";

    fn moment(value: &str) -> Moment {
        Moment::parse(value).unwrap()
    }

    fn kinds() -> Vec<Kind> {
        vec![
            Kind::new("tag", "Tag").sigil('+').open(),
            Kind::new("due", "Due").ordered().open(),
            Kind::new("on", "Scheduled").alias("scheduled").open(),
            Kind::new("is", "State").words(["open", "done"]),
            Kind::any("Field"),
        ]
    }

    fn read(text: &str) -> Capture {
        Capture::read(text, &kinds(), &["due", "on"], moment(NOW))
    }

    #[test]
    fn a_line_gives_its_title_date_dates_and_tags() {
        for text in [
            "Pay rent fri 3pm +home due:+2w",
            "+home Pay rent due:+2w fri 3pm",
            "fri 3pm Pay rent due:+2w +home",
        ] {
            let capture = read(text);
            assert_eq!(capture.title, "Pay rent", "{text}");
            assert_eq!(capture.date, Some(moment("2026-11-06T15:00")), "{text}");
            assert_eq!(
                capture.date_for("due"),
                Some(moment("2026-11-14")),
                "{text}"
            );
            assert_eq!(
                capture.values("tag").collect::<Vec<_>>(),
                ["home"],
                "{text}"
            );
        }
    }

    #[test]
    fn a_date_at_the_start_or_the_end_is_the_lines_own() {
        for (text, title, date) in [
            ("fri 3pm pay rent", "pay rent", "2026-11-06T15:00"),
            ("pay rent tomorrow", "pay rent", "2026-11-01"),
            ("call the bank in two weeks", "call the bank", "2026-11-14"),
            ("call Kim at 4pm", "call Kim", "2026-10-31T16:00"),
            ("pay rent +2w", "pay rent", "2026-11-14"),
            ("pay rent nov 15", "pay rent", "2026-11-15"),
        ] {
            let capture = read(text);
            assert_eq!(capture.title, title, "{text}");
            assert_eq!(capture.date, Some(moment(date)), "{text}");
        }
    }

    #[test]
    fn numbers_alone_and_quoted_words_arent_dates() {
        for (text, title) in [
            ("read chapter 12", "read chapter 12"),
            ("-5 degrees out", "-5 degrees out"),
            (r#""Sun cream" buy"#, "Sun cream buy"),
            ("plan the day", "plan the day"),
        ] {
            let capture = read(text);
            assert_eq!(capture.title, title, "{text}");
            assert_eq!(capture.date, None, "{text}");
        }
    }

    #[test]
    fn a_date_key_takes_the_words_after_it_up_to_the_next_filter() {
        let capture = read("due:fri 3pm call the bank on:mon +work");
        assert_eq!(capture.title, "call the bank");
        assert_eq!(
            capture.dates,
            [
                ("due".to_string(), moment("2026-11-06T15:00")),
                ("on".to_string(), moment("2026-11-02")),
            ]
        );
        assert_eq!(
            read("x due: tomorrow").date_for("due"),
            Some(moment("2026-11-01"))
        );
        assert_eq!(
            read(r#"x scheduled:"in two weeks""#).date_for("on"),
            Some(moment("2026-11-14"))
        );
        assert_eq!(
            read("x due:fri due:sat").date_for("due"),
            Some(moment("2026-10-31"))
        );
    }

    #[test]
    fn a_date_that_makes_no_sense_stays_a_filter_as_typed() {
        let capture = read("x due:someday");
        assert_eq!(capture.title, "x");
        assert!(capture.dates.is_empty());
        assert_eq!(capture.filters, [Filter::new("due", "someday")]);
        assert_eq!(read("x due:").title, "x due:");
    }

    #[test]
    fn filters_read_as_the_bar_reads_them_but_words_alone_stay_words() {
        let capture = read(r#"open the door is:done +"long tag" area:ops https://example.com"#);
        assert_eq!(capture.title, "open the door https://example.com");
        assert_eq!(
            capture.filters,
            [
                Filter::new("is", "done"),
                Filter::new("tag", "long tag"),
                Filter::new("area", "ops"),
            ]
        );
    }

    #[test]
    fn nothing_typed_is_nothing_read() {
        assert_eq!(read("  "), Capture::default());
    }
}
