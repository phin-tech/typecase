//! Fuzzy matching, as a command palette or a picker does it: the letters typed, in order, anywhere in the text.
//! From Microfiche's pickers, with where each letter matched added so a list can show it.

use std::ops::Range;

const MATCH: i64 = 1;
const WORD_START: i64 = 8;
const RUN: i64 = 9;

/// A score with a char of the query matched somewhere, and where the char before it matched.
type Step = (i64, Option<usize>);

/// How well some text matched, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fuzzy {
    /// Higher is better.
    pub score: i64,
    /// Which of the text's chars matched, counted in chars, in order.
    pub positions: Vec<usize>,
}

impl Fuzzy {
    /// The matched chars as byte ranges of `text`, with neighbours joined, for highlighting.
    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        let mut ranges: Vec<Range<usize>> = Vec::new();
        let mut wanted = self.positions.iter().peekable();
        for (at, (start, c)) in text.char_indices().enumerate() {
            if wanted.peek() != Some(&&at) {
                continue;
            }
            wanted.next();
            let end = start + c.len_utf8();
            match ranges.last_mut() {
                Some(last) if last.end == start => last.end = end,
                _ => ranges.push(start..end),
            }
        }
        ranges
    }
}

/// Scores `text` against `query`, a case-insensitive subsequence match. Higher is better; `None` means it doesn't
/// match. Runs of letters and matches at word starts score more, so `sp` prefers `ship-plan` over `misprint`. Every
/// placement of the query is considered, so an early match can't block a better later one.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i64> {
    fuzzy_match(query, text).map(|found| found.score)
}

/// [`fuzzy_score`], with which chars it matched.
pub fn fuzzy_match(query: &str, text: &str) -> Option<Fuzzy> {
    let chars: Vec<char> = text.chars().collect();
    let wanted: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    // For each char of the query, the best score with it ending on each char of `text`, and where the char before
    // it in the query matched.
    let mut rows: Vec<Vec<Option<Step>>> = Vec::with_capacity(wanted.len());
    for (index, &letter) in wanted.iter().enumerate() {
        let previous = rows.last();
        let mut row = vec![None; chars.len()];
        let mut earlier = if index == 0 { Some((0, None)) } else { None };
        for (at, &c) in chars.iter().enumerate() {
            if c.to_lowercase().eq(std::iter::once(letter)) {
                let word_start = at == 0 || !chars[at - 1].is_alphanumeric();
                let gain = MATCH + i64::from(word_start) * WORD_START;
                let run = previous
                    .filter(|_| at > 0)
                    .and_then(|previous| previous[at - 1])
                    .map(|(score, _)| (score + RUN, Some(at - 1)));
                row[at] = better(run, earlier).map(|(score, from)| (score + gain, from));
            }
            if let Some((score, _)) = previous.and_then(|previous| previous[at]) {
                earlier = better(earlier, Some((score, Some(at))));
            }
        }
        rows.push(row);
    }
    let (score, positions) = match rows.last() {
        None => (0, Vec::new()),
        Some(last) => {
            let (mut at, (score, _)) = last
                .iter()
                .enumerate()
                .filter_map(|(at, cell)| cell.map(|cell| (at, cell)))
                .fold(None, |best: Option<(usize, Step)>, cell| match best {
                    Some(best) if best.1.0 >= cell.1.0 => Some(best),
                    _ => Some(cell),
                })?;
            let mut positions = vec![at];
            for row in rows.iter().rev() {
                match row[at].and_then(|(_, from)| from) {
                    Some(from) => {
                        positions.push(from);
                        at = from;
                    }
                    None => break,
                }
            }
            positions.reverse();
            (score, positions)
        }
    };
    // Between equal matches, the shorter text is the closer one.
    Some(Fuzzy {
        score: score * 1000 - chars.len() as i64,
        positions,
    })
}

/// The higher-scoring of two ways to get somewhere, keeping the first when they tie.
fn better(first: Option<Step>, second: Option<Step>) -> Option<Step> {
    match (first, second) {
        (Some(a), Some(b)) if b.0 > a.0 => Some(b),
        (Some(a), _) => Some(a),
        (None, b) => b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_every_letter_in_order() {
        assert!(fuzzy_score("rd", "roadmap").is_some());
        assert!(fuzzy_score("dr", "roadmap").is_none());
        assert!(fuzzy_score("x", "roadmap").is_none());
        assert!(fuzzy_score("", "roadmap").is_some());
    }

    #[test]
    fn ignores_case_and_handles_non_ascii() {
        assert!(fuzzy_score("ROAD", "roadmap").is_some());
        assert!(fuzzy_score("日語", "日本語").is_some());
    }

    #[test]
    fn word_starts_and_runs_rank_higher() {
        let word_start = fuzzy_score("sp", "ship-plan").unwrap();
        let middle = fuzzy_score("sp", "misprint").unwrap();
        assert!(word_start > middle);
        assert!(fuzzy_score("road", "roadmap") > fuzzy_score("road", "rotund ad"));
    }

    #[test]
    fn the_shorter_of_two_equal_matches_ranks_higher() {
        assert!(fuzzy_score("save", "save") > fuzzy_score("save", "save all"));
    }

    #[test]
    fn positions_are_where_the_best_match_is() {
        assert_eq!(fuzzy_match("sp", "ship-plan").unwrap().positions, [0, 5]);
        // The run at the end beats the letters scattered at the start, even at word starts.
        assert_eq!(
            fuzzy_match("plan", "p l a n plan").unwrap().positions,
            [8, 9, 10, 11]
        );
        assert_eq!(fuzzy_match("pa", "pxa").unwrap().positions, [0, 2]);
        assert_eq!(
            fuzzy_match("", "roadmap").unwrap().positions,
            Vec::<usize>::new()
        );
    }

    #[test]
    fn ranges_join_neighbours_and_count_bytes() {
        let text = "file: save";
        let found = fuzzy_match("fsav", text).unwrap();
        assert_eq!(found.ranges(text), [0..1, 6..9]);
        let text = "日本語 notes";
        let found = fuzzy_match("語n", text).unwrap();
        assert_eq!(found.ranges(text), [6..9, 10..11]);
    }
}
