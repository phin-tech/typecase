//! Dates and times as people type them, and the calendar arithmetic under them.
//!
//! A [`Moment`] is a day with an optional time, written `2026-11-14` or `2026-11-14T09:30`.
//! [`resolve_date`] works one out from shorthand such as `fri 3pm`, `+2w` or `in two weeks`,
//! and [`Moment::after`] moves one on by an interval such as `2w`. There's no time zone:
//! a Moment is wall-clock time wherever it's read.

use std::fmt;

const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// A calendar date with an optional time, written `2026-11-14` or `2026-11-14T09:30`.
/// Orders by when it falls, with a bare date ahead of any time that day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    /// Hour and minute.
    pub time: Option<(i64, i64)>,
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// How many days `month` has in `year`.
pub fn days_in_month(year: i64, month: i64) -> i64 {
    let next = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    days_from_civil(next.0, next.1, 1) - days_from_civil(year, month, 1)
}

/// The name of a month from 1 to 12, capitalised.
pub fn month_name(month: i64) -> String {
    let name = MONTHS[(month - 1).rem_euclid(12) as usize];
    let (first, rest) = name.split_at(1);
    format!("{}{rest}", first.to_uppercase())
}

impl Moment {
    /// The date, if it's a real one.
    pub fn new(year: i64, month: i64, day: i64) -> Option<Self> {
        ((0..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in_month(year, month)).contains(&day))
        .then_some(Self {
            year,
            month,
            day,
            time: None,
        })
    }

    pub fn parse(value: &str) -> Option<Self> {
        let (date, time) = match value.split_once('T') {
            Some((date, time)) => (date, Some(time)),
            None => (value, None),
        };
        let number = |part: &str, len| {
            (part.len() == len && part.bytes().all(|b| b.is_ascii_digit()))
                .then(|| part.parse::<i64>().ok())
                .flatten()
        };
        let parts: Vec<_> = date.split('-').collect();
        let [year, month, day] = parts[..] else {
            return None;
        };
        let moment = Self::new(number(year, 4)?, number(month, 2)?, number(day, 2)?)?;
        let Some(time) = time else {
            return Some(moment);
        };
        let (hour, minute) = time.split_once(':')?;
        let (hour, minute) = (number(hour, 2)?, number(minute, 2)?);
        (hour < 24 && minute < 60).then_some(moment.at(Some((hour, minute))))
    }

    /// The same day at `time`.
    pub fn at(self, time: Option<(i64, i64)>) -> Self {
        Self { time, ..self }
    }

    /// The day alone.
    pub fn date(self) -> Self {
        self.at(None)
    }

    /// Sunday is 0.
    pub fn weekday(self) -> i64 {
        (days_from_civil(self.year, self.month, self.day) + 4).rem_euclid(7)
    }

    pub fn add_days(self, days: i64) -> Self {
        let number = days_from_civil(self.year, self.month, self.day) + days;
        let (year, month, day) = civil_from_days(number);
        Self {
            year,
            month,
            day,
            ..self
        }
    }

    /// Keeps the day where it can, so January 31 plus a month is the last day of February.
    pub fn add_months(self, months: i64) -> Self {
        let total = self.year * 12 + (self.month - 1) + months;
        let (year, month) = (total.div_euclid(12), total.rem_euclid(12) + 1);
        Self {
            year,
            month,
            day: self.day.min(days_in_month(year, month)),
            ..self
        }
    }

    /// Moves the time on by `minutes`, into other days if it goes past midnight. A day with
    /// no time stays as it is.
    pub fn add_minutes(self, minutes: i64) -> Self {
        let Some((hour, minute)) = self.time else {
            return self;
        };
        let total = hour * 60 + minute + minutes;
        self.add_days(total.div_euclid(24 * 60))
            .at(Some((total.rem_euclid(24 * 60) / 60, total.rem_euclid(60))))
    }

    /// Itself, if its year can be written in four digits.
    pub fn in_range(self) -> Option<Self> {
        (0..=9999).contains(&self.year).then_some(self)
    }
}

impl Moment {
    /// The time on this machine's clock, to the minute, in its own time zone.
    #[cfg(feature = "clock")]
    pub fn now() -> Self {
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string();
        Self::parse(&now).expect("the clock writes a valid date")
    }

    /// Short enough for a chip or a line of a list: `Fri Nov 6`, or `Fri Nov 6 15:00`.
    pub fn short(self) -> String {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let month = month_name(self.month);
        let day = format!(
            "{} {} {}",
            DAYS[self.weekday() as usize],
            &month[..3],
            self.day
        );
        match self.time {
            Some((hour, minute)) => format!("{day} {hour:02}:{minute:02}"),
            None => day,
        }
    }

    /// One Repeat on: moved by an interval like `2w`, keeping any time it has. `None` if the
    /// interval isn't one, as [`is_interval`] says, or the result can't be written.
    pub fn after(self, interval: &str) -> Option<Self> {
        if !is_interval(interval) {
            return None;
        }
        let (count, unit) = interval.split_at(interval.len() - 1);
        let count: i64 = count.parse().ok()?;
        match unit {
            "d" => self.add_days(count),
            "w" => self.add_days(count * 7),
            "m" => self.add_months(count),
            _ => self.add_months(count * 12),
        }
        .in_range()
    }
}

/// Whether `value` is a Repeat interval: a count above nothing and a unit of `d`, `w`, `m`
/// or `y`, as in `1w`. Months, not minutes: a Repeat is never shorter than a day.
pub fn is_interval(value: &str) -> bool {
    let (count, unit) = value.split_at(value.len().saturating_sub(1));
    matches!(unit, "d" | "w" | "m" | "y")
        && !count.is_empty()
        && count.bytes().all(|b| b.is_ascii_digit())
        && count.parse::<u32>().is_ok_and(|n| n > 0)
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)?;
        if let Some((hour, minute)) = self.time {
            write!(f, "T{hour:02}:{minute:02}")?;
        }
        Ok(())
    }
}

/// Whether `value` is a real calendar date written `YYYY-MM-DD`, with or without a time
/// after it as in `YYYY-MM-DDTHH:MM`.
pub fn is_date(value: &str) -> bool {
    Moment::parse(value).is_some()
}

/// The start of a name, at least three letters of it, as an index into `names`.
fn named(token: &str, names: &[&str]) -> Option<i64> {
    let found = names
        .iter()
        .position(|name| token.len() >= 3 && name.starts_with(token));
    found.map(|index| index as i64)
}

/// `14:00`, `9:30`, `3pm`, `3:30pm`, `noon` or `midnight`.
fn parse_clock(token: &str) -> Option<(i64, i64)> {
    match token {
        "noon" => return Some((12, 0)),
        "midnight" => return Some((0, 0)),
        _ => {}
    }
    let (digits, meridiem) = match token.strip_suffix("am") {
        Some(digits) => (digits, Some(false)),
        None => match token.strip_suffix("pm") {
            Some(digits) => (digits, Some(true)),
            None => (token, None),
        },
    };
    let (hour, minute) = match digits.split_once(':') {
        Some((hour, minute)) if minute.len() == 2 => (hour, minute),
        None if meridiem.is_some() => (digits, "00"),
        _ => return None,
    };
    let digits_only = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits_only(hour) || !digits_only(minute) || hour.len() > 2 {
        return None;
    }
    let (hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
    let hour = match meridiem {
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(pm) => hour % 12 + if pm { 12 } else { 0 },
        None => hour,
    };
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// `+3`, `-2w`, `+1m` or `+1y` from today, or `+2h` or `+30min` from `now`. `m` is a month,
/// as in Org, so minutes are `min`.
fn parse_offset(token: &str, now: Moment) -> Option<Moment> {
    let today = now.date();
    let (sign, rest) = match token.split_at_checked(1)? {
        ("+", rest) => (1, rest),
        ("-", rest) => (-1, rest),
        _ => return None,
    };
    let digits = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let count = sign * i64::from(digits.parse::<u32>().ok()?);
    match &rest[digits.len()..] {
        "" | "d" => Some(today.add_days(count)),
        "w" => Some(today.add_days(count * 7)),
        "m" => Some(today.add_months(count)),
        "y" => Some(today.add_months(count * 12)),
        "h" => Some(now.add_minutes(count * 60)),
        "min" => Some(now.add_minutes(count)),
        _ => None,
    }
    .and_then(Moment::in_range)
}

/// The first `day` of a month, on or after `today`.
fn next_day_of_month(day: i64, today: Moment) -> Option<Moment> {
    let first = Moment { day: 1, ..today };
    (0..12)
        .filter_map(|months| {
            let month = first.add_months(months);
            Moment::new(month.year, month.month, day)
        })
        .find(|moment| *moment >= today)
}

/// The first `month` and `day`, on or after `today`.
fn next_date_in_year(month: i64, day: i64, today: Moment) -> Option<Moment> {
    (0..=8)
        .filter_map(|years| Moment::new(today.year + years, month, day))
        .find(|moment| *moment >= today)
}

fn parse_one(token: &str, now: Moment) -> Option<Moment> {
    let today = now.date();
    match token {
        "." | "today" => return Some(today),
        "tom" | "tomorrow" => return Some(today.add_days(1)),
        "yesterday" => return Some(today.add_days(-1)),
        _ => {}
    }
    if let Some(weekday) = named(token, &WEEKDAYS) {
        return Some(today.add_days((weekday - today.weekday()).rem_euclid(7)));
    }
    if let Some(offset) = parse_offset(token, now) {
        return Some(offset);
    }
    if let Some(moment) = Moment::parse(token) {
        return Some(moment.date());
    }
    if let Some((month, day)) = token.split_once(['-', '/']) {
        return next_date_in_year(month.parse().ok()?, day.parse().ok()?, today);
    }
    next_day_of_month(token.parse().ok()?, today)
}

/// `nov 15`, `15 nov` and either of those with a year after them.
fn parse_named_month(tokens: &[&str], today: Moment) -> Option<Moment> {
    let (first, second, year) = match *tokens {
        [first, second] => (first, second, None),
        [first, second, year] => (first, second, Some(year.parse().ok()?)),
        _ => return None,
    };
    let (month, day) = match named(first, &MONTHS) {
        Some(month) => (month, second),
        None => (named(second, &MONTHS)?, first),
    };
    let day = day.parse().ok()?;
    match year {
        Some(year) => Moment::new(year, month + 1, day),
        None => next_date_in_year(month + 1, day, today),
    }
}

/// `3`, `three`, or `a` as in `a week`.
fn parse_count(token: &str) -> Option<i64> {
    const WORDS: [&str; 12] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    if matches!(token, "a" | "an") {
        return Some(1);
    }
    match WORDS.iter().position(|word| *word == token) {
        Some(index) => Some(index as i64 + 1),
        None => token.parse::<u32>().ok().map(i64::from),
    }
}

/// `count` of a unit from `now`, such as 2 and `weeks`. Hours and minutes keep the time.
fn parse_span(count: i64, unit: &str, now: Moment) -> Option<Moment> {
    let today = now.date();
    match unit.strip_suffix('s').unwrap_or(unit) {
        "day" => Some(today.add_days(count)),
        "week" | "wk" => Some(today.add_days(count * 7)),
        "month" | "mo" => Some(today.add_months(count)),
        "year" | "yr" => Some(today.add_months(count * 12)),
        "hour" | "hr" => Some(now.add_minutes(count * 60)),
        "minute" | "min" => Some(now.add_minutes(count)),
        _ => None,
    }
    .and_then(Moment::in_range)
}

/// `in two weeks`, `3 days`, `a week ago`, `next week`, `next fri`, `last fri` and `this fri`.
/// A next or last weekday is never today: from a Friday, `next fri` is a week away.
fn parse_phrase(tokens: &[&str], now: Moment) -> Option<Moment> {
    let today = now.date();
    match *tokens {
        ["this", day] => {
            Some(today.add_days((named(day, &WEEKDAYS)? - today.weekday()).rem_euclid(7)))
        }
        ["next", word] | ["last", word] => {
            let sign = if tokens[0] == "next" { 1 } else { -1 };
            match named(word, &WEEKDAYS) {
                Some(day) => {
                    let gap = (sign * (day - today.weekday()) - 1).rem_euclid(7) + 1;
                    Some(today.add_days(sign * gap))
                }
                None => parse_span(sign, word, now),
            }
        }
        ["in", count, unit] => parse_span(parse_count(count)?, unit, now),
        [count, unit, "ago"] => parse_span(-parse_count(count)?, unit, now),
        [count, unit] => parse_span(parse_count(count)?, unit, now),
        _ => None,
    }
}

/// The most words a date can take, as in `in two weeks at 3pm`.
const LONGEST_DATE: usize = 6;

/// The date at the start of `words`, taking as many of them as still read as one, and how
/// many it took. For dates inside other text, as in `Pay rent fri 3pm +home`, read from
/// where one might start.
pub fn leading_date(words: &[&str], now: Moment) -> Option<(Moment, usize)> {
    (1..=words.len().min(LONGEST_DATE)).rev().find_map(|count| {
        let date = resolve_date(&words[..count].join(" "), now, now)?;
        Some((date, count))
    })
}

/// Works out the date someone typed, in the shorthand of Org's date prompt, or `None` if it
/// isn't one yet. Nothing, or only a time, keeps `base`; everything else is from today. A
/// name or a bare day means the next one, so `fri`, `14` and `nov 15` never land in the past.
///
/// Reads `today`, `tomorrow`, `yesterday`, `now`, `+3`, `-2w`, `+1m`, `+1y`, `+2h`, `+30min`,
/// `fri`, `14`,
/// `11-15`, `11/15`, `nov 15`, `15 nov 2027`, `2026-11-15`, `in two weeks`, `a week ago`,
/// `next week`, `next fri`, `last fri`, and any of them with `14:00`, `9:30`, `3pm`, `3 pm`,
/// `noon` or `midnight`, before or after the date, with or without `at`.
pub fn resolve_date(input: &str, now: Moment, base: Moment) -> Option<Moment> {
    let input = input.trim().to_ascii_lowercase();
    if input == "now" {
        return Some(now);
    }
    let today = now.date();
    let mut time = None;
    let mut date = Vec::new();
    let mut tokens = input
        .split_whitespace()
        .filter(|token| *token != "at")
        .peekable();
    while let Some(token) = tokens.next() {
        // `10 pm` is one time. Read apart, the 10 would be a day of the month.
        let spaced = tokens
            .peek()
            .filter(|next| matches!(**next, "am" | "pm"))
            .and_then(|next| parse_clock(&format!("{token}{next}")));
        if spaced.is_some() && time.is_none() {
            tokens.next();
            time = spaced;
            continue;
        }
        match parse_clock(token) {
            Some(clock) if time.is_none() => time = Some(clock),
            _ => date.push(token),
        }
    }
    let day = match date[..] {
        [] => return Some(base.at(time.or(base.time))),
        [one] => parse_one(one, now)?,
        _ => parse_phrase(&date, now).or_else(|| parse_named_month(&date, today))?,
    };
    Some(day.at(time.or(day.time)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Saturday.
    const NOW: &str = "2026-10-31T14:05";

    fn moment(value: &str) -> Moment {
        Moment::parse(value).unwrap()
    }

    #[test]
    fn a_time_reads_the_same_before_or_after_the_date_and_with_a_space() {
        let expected = resolve("tomorrow 10pm");
        assert!(expected.is_some());
        for input in [
            "10pm tomorrow",
            "10 pm tomorrow",
            "tomorrow 10 pm",
            "tomorrow at 10 PM",
        ] {
            assert_eq!(resolve(input), expected, "{input}");
        }
        assert_eq!(resolve("9:30 am tomorrow"), resolve("tomorrow 9:30am"));
    }

    fn resolve(input: &str) -> Option<String> {
        let now = moment(NOW);
        resolve_date(input, now, moment("2026-12-25")).map(|found| found.to_string())
    }

    #[test]
    fn dates_are_read_with_or_without_a_time() {
        assert!(is_date("2026-11-14"));
        assert!(is_date("2028-02-29"));
        assert!(is_date("2026-11-14T00:00"));
        assert!(is_date("2026-11-14T23:59"));
        for wrong in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "2026-11-14T",
            "2026-11-14T24:00",
            "2026-11-14T09:60",
            "2026-11-14T9:30",
            "2026-11-14 09:30",
            "soon",
        ] {
            assert!(!is_date(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_moment_writes_as_it_was_read() {
        for value in ["2026-11-14", "0999-01-02T03:04"] {
            assert_eq!(moment(value).to_string(), value);
        }
    }

    #[test]
    fn the_week_starts_from_a_known_day() {
        assert_eq!(moment("2026-10-31").weekday(), 6);
        assert_eq!(moment("2026-11-01").weekday(), 0);
        assert_eq!(moment("1969-12-31").weekday(), 3);
    }

    #[test]
    fn nothing_or_only_a_time_keeps_the_date_it_started_from() {
        assert_eq!(resolve("").unwrap(), "2026-12-25");
        assert_eq!(resolve("  ").unwrap(), "2026-12-25");
        assert_eq!(resolve("15:30").unwrap(), "2026-12-25T15:30");
        let timed = resolve_date("", moment(NOW), moment("2026-12-25T08:00"));
        assert_eq!(timed, Some(moment("2026-12-25T08:00")));
    }

    #[test]
    fn words_and_offsets_count_from_today() {
        for (input, expected) in [
            ("today", "2026-10-31"),
            (".", "2026-10-31"),
            ("now", "2026-10-31T14:05"),
            ("tomorrow", "2026-11-01"),
            ("tom", "2026-11-01"),
            ("yesterday", "2026-10-30"),
            ("+3", "2026-11-03"),
            ("+3d", "2026-11-03"),
            ("-2w", "2026-10-17"),
            ("+1m", "2026-11-30"),
            ("+1y", "2027-10-31"),
            ("+2w 9am", "2026-11-14T09:00"),
        ] {
            assert_eq!(resolve(input).unwrap(), expected, "{input}");
        }
    }

    #[test]
    fn hours_and_minutes_count_from_now_and_a_month_stays_a_month() {
        for (input, expected) in [
            ("+2h", "2026-10-31T16:05"),
            ("+30min", "2026-10-31T14:35"),
            ("-90min", "2026-10-31T12:35"),
            ("+10h", "2026-11-01T00:05"),
            ("+10m", "2027-08-31"),
        ] {
            assert_eq!(resolve(input).unwrap(), expected, "{input}");
        }
        assert_eq!(resolve("+2x"), None);
    }

    #[test]
    fn a_short_date_names_the_day() {
        assert_eq!(moment("2026-11-06").short(), "Fri Nov 6");
        assert_eq!(moment("2026-11-06T09:05").short(), "Fri Nov 6 09:05");
    }

    #[test]
    fn a_leading_date_takes_as_many_words_as_still_read_as_one() {
        let now = moment(NOW);
        let words = ["fri", "3pm", "+home", "rent"];
        assert_eq!(
            leading_date(&words, now),
            Some((moment("2026-11-06T15:00"), 2))
        );
        let words = ["in", "two", "weeks", "at", "3pm", "rent"];
        assert_eq!(
            leading_date(&words, now),
            Some((moment("2026-11-14T15:00"), 5))
        );
        assert_eq!(leading_date(&["rent", "fri"], now), None);
        assert_eq!(leading_date(&[], now), None);
    }

    #[test]
    fn a_repeat_moves_by_its_interval_and_keeps_the_time() {
        let after = |date: &str, interval| moment(date).after(interval).map(|m| m.to_string());
        assert_eq!(after("2026-11-14", "2w").as_deref(), Some("2026-11-28"));
        assert_eq!(
            after("2026-01-31T09:00", "1m").as_deref(),
            Some("2026-02-28T09:00")
        );
        assert_eq!(after("2028-02-29", "1y").as_deref(), Some("2029-02-28"));
        assert_eq!(after("2026-11-14", "3d").as_deref(), Some("2026-11-17"));
        for wrong in ["", "w", "0d", "2h", "-1d", "1.5w"] {
            assert!(!is_interval(wrong), "{wrong}");
            assert_eq!(after("2026-11-14", wrong), None, "{wrong}");
        }
    }

    #[test]
    fn names_and_bare_days_mean_the_next_one() {
        for (input, expected) in [
            ("sat", "2026-10-31"),
            ("sun", "2026-11-01"),
            ("fri", "2026-11-06"),
            ("Friday", "2026-11-06"),
            ("31", "2026-10-31"),
            ("30", "2026-11-30"),
            ("1", "2026-11-01"),
            ("11-15", "2026-11-15"),
            ("11/15", "2026-11-15"),
            ("1-15", "2027-01-15"),
            ("nov 15", "2026-11-15"),
            ("15 nov", "2026-11-15"),
            ("feb 29", "2028-02-29"),
            ("nov 15 2030", "2030-11-15"),
            ("2027-03-04", "2027-03-04"),
        ] {
            assert_eq!(resolve(input).unwrap(), expected, "{input}");
        }
    }

    #[test]
    fn a_day_of_the_month_that_some_months_lack_skips_them() {
        let now = moment("2027-01-31");
        assert_eq!(
            resolve_date("30", now, now),
            Some(moment("2027-03-30")),
            "February has no 30th"
        );
    }

    #[test]
    fn times_are_read_however_they_are_written() {
        for (input, expected) in [
            ("fri 3pm", "2026-11-06T15:00"),
            ("3pm fri", "2026-11-06T15:00"),
            ("fri 3:30pm", "2026-11-06T15:30"),
            ("fri 12am", "2026-11-06T00:00"),
            ("fri 12pm", "2026-11-06T12:00"),
            ("fri 9:05", "2026-11-06T09:05"),
            ("fri 23:59", "2026-11-06T23:59"),
            ("nov 15 8am", "2026-11-15T08:00"),
        ] {
            assert_eq!(resolve(input).unwrap(), expected, "{input}");
        }
    }

    #[test]
    fn plain_english_reads_too() {
        for (input, expected) in [
            ("tomorrow 10pm", "2026-11-01T22:00"),
            ("tomorrow at 10pm", "2026-11-01T22:00"),
            ("Tomorrow At Noon", "2026-11-01T12:00"),
            ("fri at midnight", "2026-11-06T00:00"),
            ("in two weeks", "2026-11-14"),
            ("in 2 weeks", "2026-11-14"),
            ("in two weeks at 3pm", "2026-11-14T15:00"),
            ("two weeks", "2026-11-14"),
            ("in a week", "2026-11-07"),
            ("in an hour", "2026-10-31T15:05"),
            ("in 3 days", "2026-11-03"),
            ("in twelve months", "2027-10-31"),
            ("in 1 year", "2027-10-31"),
            ("in 90 minutes", "2026-10-31T15:35"),
            ("in 12 hours", "2026-11-01T02:05"),
            ("2 days ago", "2026-10-29"),
            ("a week ago", "2026-10-24"),
            ("next week", "2026-11-07"),
            ("next month", "2026-11-30"),
            ("next year", "2027-10-31"),
            ("last month", "2026-09-30"),
            ("next sat", "2026-11-07"),
            ("next sun", "2026-11-01"),
            ("next friday 8pm", "2026-11-06T20:00"),
            ("last sat", "2026-10-24"),
            ("last fri", "2026-10-30"),
            ("this sat", "2026-10-31"),
            ("this fri", "2026-11-06"),
        ] {
            assert_eq!(resolve(input).unwrap(), expected, "{input}");
        }
    }

    #[test]
    fn half_typed_phrases_arent_dates_yet() {
        for input in [
            "in",
            "in two",
            "in two w",
            "next",
            "last",
            "this",
            "in in weeks",
            "two",
            "in weeks",
            "a",
            "in two weeks ago",
            "this week",
            "next soon",
            "in thirteen weeks",
        ] {
            assert_eq!(resolve(input), None, "{input}");
        }
        assert_eq!(resolve("in 4294967295 years"), None);
    }

    #[test]
    fn what_isnt_a_date_yet_is_refused() {
        for input in [
            "soon",
            "fr",
            "+",
            "+x",
            "+2q",
            "32",
            "0",
            "13-01",
            "2-30",
            "fri sat",
            "25:00",
            "13pm",
            "0pm",
            "fri 3pm 4pm",
            "nov",
            "nov 31",
            "nov nov",
            "日本語",
            "+99999999999",
            "-",
        ] {
            assert_eq!(resolve(input), None, "{input}");
        }
    }

    #[test]
    fn an_offset_past_the_last_writable_year_is_refused() {
        assert_eq!(resolve("+9000y"), None);
        assert_eq!(resolve("-3000y"), None);
    }
}
