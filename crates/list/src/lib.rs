//! A keyboard list's selection, with no UI dependency, from Red Pen's and Corkboard's lists.
//!
//! The app keeps its rows; a [`Selection`] keeps which of them are chosen, by each row's key (an id, never a
//! position), so a refresh that reorders or removes rows leaves the cursor on the same item. Give it the keys in the
//! order shown whenever it's asked something.
//!
//! - The **cursor** is the row `j` and `k` move.
//! - A **range** (`V`) runs from where it was started to the cursor, and grows as the cursor moves.
//! - **Picked** rows (`v`) are chosen one at a time, and stay chosen as the cursor moves on.
//!
//! The two combine: what's chosen is the range and every picked row. With neither, what an action applies to is the
//! cursor's row alone, which is what [`Selection::chosen`] says.
//!
//! ```
//! use typecase_list::Selection;
//!
//! let rows = ["a", "b", "c", "d", "e"];
//! let mut selection = Selection::default();
//! selection.reconcile(&rows); // the cursor lands on "a"
//! selection.start_range();
//! selection.step(&rows, 2); // a range over a, b, c
//! selection.end_range(&rows); // kept as picked rows
//! selection.step(&rows, 2);
//! selection.toggle(); // and e too
//! assert_eq!(selection.chosen(&rows), ["a", "b", "c", "e"]);
//! ```

use std::collections::HashSet;
use std::hash::Hash;

#[derive(Debug, Clone)]
pub struct Selection<K> {
    cursor: Option<K>,
    /// Where the range was started, while there is one.
    anchor: Option<K>,
    picked: Vec<K>,
}

impl<K> Default for Selection<K> {
    fn default() -> Selection<K> {
        Selection {
            cursor: None,
            anchor: None,
            picked: Vec::new(),
        }
    }
}

impl<K: Clone + Eq + Hash> Selection<K> {
    /// Fits the selection to the rows as they are now: rows that are gone are no longer chosen, and a cursor whose
    /// row is gone moves to the first row. A range whose start is gone ends.
    pub fn reconcile(&mut self, keys: &[K]) {
        let here: HashSet<&K> = keys.iter().collect();
        if !self.cursor.as_ref().is_some_and(|key| here.contains(key)) {
            self.cursor = keys.first().cloned();
        }
        if !self.anchor.as_ref().is_some_and(|key| here.contains(key)) {
            self.anchor = None;
        }
        self.picked.retain(|key| here.contains(key));
    }

    /// The cursor's row.
    pub fn cursor(&self) -> Option<&K> {
        self.cursor.as_ref()
    }

    /// Where the cursor's row is in `keys`.
    pub fn cursor_index(&self, keys: &[K]) -> Option<usize> {
        let cursor = self.cursor.as_ref()?;
        keys.iter().position(|key| key == cursor)
    }

    /// Puts the cursor on `key`.
    pub fn set_cursor(&mut self, key: K) {
        self.cursor = Some(key);
    }

    /// Moves the cursor to row `to`, kept within the rows, and says where it landed, for scrolling to.
    pub fn go_to(&mut self, keys: &[K], to: isize) -> Option<usize> {
        if keys.is_empty() {
            return None;
        }
        let to = to.clamp(0, keys.len() as isize - 1) as usize;
        self.cursor = Some(keys[to].clone());
        Some(to)
    }

    /// Moves the cursor `by` rows, stopping at the ends. With no cursor yet, the first step lands on the end it's
    /// heading from: down onto the first row, up onto the last.
    pub fn step(&mut self, keys: &[K], by: isize) -> Option<usize> {
        match self.cursor_index(keys) {
            Some(at) => self.go_to(keys, at as isize + by),
            None if by > 0 => self.go_to(keys, 0),
            None => self.go_to(keys, isize::MAX),
        }
    }

    pub fn top(&mut self, keys: &[K]) -> Option<usize> {
        self.go_to(keys, 0)
    }

    pub fn bottom(&mut self, keys: &[K]) -> Option<usize> {
        self.go_to(keys, isize::MAX)
    }

    /// Whether a range is being made.
    pub fn in_range(&self) -> bool {
        self.anchor.is_some()
    }

    /// Starts a range at the cursor (`V`).
    pub fn start_range(&mut self) {
        self.anchor = self.cursor.clone();
    }

    /// Ends the range, keeping its rows as picked ones, so the cursor can move on without losing them.
    pub fn end_range(&mut self, keys: &[K]) {
        let range = self.range(keys);
        self.anchor = None;
        for key in range {
            if !self.picked.contains(&key) {
                self.picked.push(key);
            }
        }
    }

    /// `V`: starts a range, or ends the one being made.
    pub fn toggle_range(&mut self, keys: &[K]) {
        if self.in_range() {
            self.end_range(keys);
        } else {
            self.start_range();
        }
    }

    /// `v`: picks the cursor's row, or unpicks it.
    pub fn toggle(&mut self) {
        let Some(cursor) = self.cursor.clone() else {
            return;
        };
        match self.picked.iter().position(|key| *key == cursor) {
            Some(at) => {
                self.picked.remove(at);
            }
            None => self.picked.push(cursor),
        }
    }

    /// Unchooses everything, and ends any range (`esc`). The cursor stays.
    pub fn clear(&mut self) {
        self.anchor = None;
        self.picked.clear();
    }

    /// The range's rows, in the order shown.
    fn range(&self, keys: &[K]) -> Vec<K> {
        let (Some(anchor), Some(cursor)) = (&self.anchor, &self.cursor) else {
            return Vec::new();
        };
        let (Some(from), Some(to)) = (
            keys.iter().position(|key| key == anchor),
            keys.iter().position(|key| key == cursor),
        ) else {
            return Vec::new();
        };
        keys[from.min(to)..=from.max(to)].to_vec()
    }

    /// Whether anything is chosen beyond the cursor's row.
    pub fn has_chosen(&self) -> bool {
        self.anchor.is_some() || !self.picked.is_empty()
    }

    /// Whether `key`'s row is chosen, for drawing it so. The cursor's row alone isn't, though an action would apply
    /// to it.
    pub fn is_chosen(&self, key: &K, keys: &[K]) -> bool {
        self.picked.contains(key) || self.range(keys).contains(key)
    }

    /// What an action applies to, in the order shown: the range and the picked rows, or with neither, the cursor's
    /// row.
    pub fn chosen(&self, keys: &[K]) -> Vec<K> {
        if !self.has_chosen() {
            return self.cursor.iter().cloned().collect();
        }
        let range: HashSet<K> = self.range(keys).into_iter().collect();
        keys.iter()
            .filter(|key| range.contains(key) || self.picked.contains(key))
            .cloned()
            .collect()
    }

    /// How many rows are chosen beyond the cursor's alone, for the status bar to say: none when nothing is.
    pub fn count(&self, keys: &[K]) -> usize {
        if self.has_chosen() {
            self.chosen(keys).len()
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Selection;

    const ROWS: [&str; 5] = ["a", "b", "c", "d", "e"];

    fn fresh() -> Selection<&'static str> {
        let mut selection = Selection::default();
        selection.reconcile(&ROWS);
        selection
    }

    #[test]
    fn the_cursor_starts_on_the_first_row_and_stops_at_the_ends() {
        let mut selection = fresh();
        assert_eq!(selection.cursor(), Some(&"a"));
        assert_eq!(selection.step(&ROWS, -1), Some(0));
        assert_eq!(selection.step(&ROWS, 9), Some(4));
        assert_eq!(selection.top(&ROWS), Some(0));
        assert_eq!(selection.bottom(&ROWS), Some(4));
    }

    #[test]
    fn with_no_rows_nothing_moves() {
        let mut selection: Selection<&str> = Selection::default();
        selection.reconcile(&[]);
        assert_eq!(selection.step(&[], 1), None);
        assert!(selection.chosen(&[]).is_empty());
    }

    #[test]
    fn the_first_step_lands_on_the_end_its_heading_from() {
        let mut down: Selection<&str> = Selection::default();
        assert_eq!(down.step(&ROWS, 1), Some(0));
        let mut up: Selection<&str> = Selection::default();
        assert_eq!(up.step(&ROWS, -1), Some(4));
    }

    #[test]
    fn the_cursor_stays_on_its_row_when_the_list_changes() {
        let mut selection = fresh();
        selection.step(&ROWS, 2);
        let reordered = ["c", "a", "e", "b", "d"];
        selection.reconcile(&reordered);
        assert_eq!(selection.cursor(), Some(&"c"));
        assert_eq!(selection.cursor_index(&reordered), Some(0));
    }

    #[test]
    fn a_cursor_whose_row_goes_moves_to_the_first() {
        let mut selection = fresh();
        selection.step(&ROWS, 2);
        selection.reconcile(&["a", "b", "d"]);
        assert_eq!(selection.cursor(), Some(&"a"));
    }

    #[test]
    fn with_nothing_chosen_an_action_applies_to_the_cursors_row() {
        let mut selection = fresh();
        selection.step(&ROWS, 1);
        assert_eq!(selection.chosen(&ROWS), ["b"]);
        assert_eq!(selection.count(&ROWS), 0);
        assert!(!selection.is_chosen(&"b", &ROWS));
    }

    #[test]
    fn a_range_grows_with_the_cursor_either_way() {
        let mut selection = fresh();
        selection.step(&ROWS, 2);
        selection.start_range();
        selection.step(&ROWS, 1);
        assert_eq!(selection.chosen(&ROWS), ["c", "d"]);
        selection.step(&ROWS, -3);
        assert_eq!(selection.chosen(&ROWS), ["a", "b", "c"]);
        assert_eq!(selection.count(&ROWS), 3);
    }

    #[test]
    fn picked_rows_stay_as_the_cursor_moves_and_a_second_pick_unpicks() {
        let mut selection = fresh();
        selection.toggle();
        selection.step(&ROWS, 3);
        selection.toggle();
        assert_eq!(selection.chosen(&ROWS), ["a", "d"]);
        selection.toggle();
        assert_eq!(selection.chosen(&ROWS), ["a"]);
    }

    #[test]
    fn a_range_and_picked_rows_combine_in_the_order_shown() {
        let mut selection = fresh();
        selection.bottom(&ROWS);
        selection.toggle();
        selection.top(&ROWS);
        selection.toggle_range(&ROWS);
        selection.step(&ROWS, 1);
        assert_eq!(selection.chosen(&ROWS), ["a", "b", "e"]);
        // Ending the range keeps its rows, so the cursor can go on to pick another.
        selection.toggle_range(&ROWS);
        selection.step(&ROWS, 2);
        selection.toggle();
        assert_eq!(selection.chosen(&ROWS), ["a", "b", "d", "e"]);
    }

    #[test]
    fn clearing_unchooses_everything_but_keeps_the_cursor() {
        let mut selection = fresh();
        selection.start_range();
        selection.step(&ROWS, 2);
        selection.clear();
        assert!(!selection.in_range());
        assert_eq!(selection.chosen(&ROWS), ["c"]);
    }

    #[test]
    fn rows_that_go_are_no_longer_chosen() {
        let mut selection = fresh();
        selection.toggle();
        selection.step(&ROWS, 1);
        selection.toggle();
        selection.reconcile(&["b", "c"]);
        assert_eq!(selection.chosen(&["b", "c"]), ["b"]);
    }
}
