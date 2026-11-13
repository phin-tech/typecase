//! A waffle chart: a grid of squares, one for each thing counted, coloured by its series, so both the share of each
//! kind and the order they came in show at once.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Mark, Series, counts, legend};

/// A grid of squares, ten by ten unless it's told otherwise, filled from the top left in the order the marks are
/// given, oldest first. With more marks than squares, the newest fill it; with fewer, the rest are outlines, so the
/// grid keeps its shape. A legend beside it gives each series' count and share.
#[derive(IntoElement)]
pub struct Waffle {
    series: Vec<Series>,
    marks: Vec<Mark>,
    columns: usize,
    rows: usize,
    has_legend: bool,
}

impl Waffle {
    pub fn new(series: Vec<Series>) -> Self {
        Self {
            series,
            marks: Vec::new(),
            columns: 10,
            rows: 10,
            has_legend: true,
        }
    }

    /// The marks, oldest first.
    pub fn marks(mut self, marks: impl IntoIterator<Item = Mark>) -> Self {
        self.marks.extend(marks);
        self
    }

    /// How many squares across and down.
    pub fn grid(mut self, columns: usize, rows: usize) -> Self {
        self.columns = columns.max(1);
        self.rows = rows.max(1);
        self
    }

    /// Whether the legend shows beside the grid.
    pub fn has_legend(mut self, has_legend: bool) -> Self {
        self.has_legend = has_legend;
        self
    }

    /// Keeps only the marks that fit, the newest of them.
    fn trim(&mut self) {
        let over = self.marks.len().saturating_sub(self.columns * self.rows);
        self.marks.drain(..over);
    }
}

impl RenderOnce for Waffle {
    fn render(mut self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.trim();
        let Self {
            series,
            marks,
            columns,
            rows,
            has_legend,
        } = self;
        let theme = cx.theme();
        let counted = counts(&marks, series.len());
        let size = rems(0.95);
        let radius = px(2.5);
        let mut squares: Vec<AnyElement> = marks
            .into_iter()
            .map(|mark| mark.element(&series, size, size, radius, cx))
            .collect();
        while squares.len() < columns * rows {
            squares.push(
                div()
                    .flex_none()
                    .size(size)
                    .rounded(radius)
                    .border_1()
                    .border_color(theme.border)
                    .into_any_element(),
            );
        }
        let mut squares = squares.into_iter();
        let grid = v_flex()
            .flex_none()
            .gap(px(3.))
            .children((0..rows).map(|_| {
                h_flex()
                    .gap(px(3.))
                    .children(squares.by_ref().take(columns))
            }));
        h_flex()
            .gap_5()
            .items_start()
            .child(grid)
            .when(has_legend, |waffle| {
                waffle.child(legend(&series, &counted, cx).w(rems(9.)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Mark, Series};
    use super::Waffle;

    #[test]
    fn a_full_waffle_shows_the_newest_marks() {
        let series = vec![Series::new("Done", gpui_kit::black())];
        let mut waffle = Waffle::new(series)
            .grid(2, 2)
            .marks((1..=6).map(|id| Mark::new(id, 0)));
        waffle.trim();
        let ids: Vec<String> = waffle
            .marks
            .iter()
            .map(|mark| mark.id.to_string())
            .collect();
        assert_eq!(ids, ["3", "4", "5", "6"]);
    }
}
