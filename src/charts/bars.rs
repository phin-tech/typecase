//! Stacked bars: one for each day or bucket, its counts stacked by series, all to one scale.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Series;

/// One bar: its label under it, and how many of each series it has.
#[derive(Debug, Clone)]
pub struct Bar {
    id: ElementId,
    label: SharedString,
    counts: Vec<(usize, usize)>,
    tooltip: Option<SharedString>,
    is_current: bool,
}

impl Bar {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            counts: Vec::new(),
            tooltip: None,
            is_current: false,
        }
    }

    /// `count` of the series at `series_ix`, added to what it has of it already.
    pub fn count(mut self, series_ix: usize, count: usize) -> Self {
        match self.counts.iter_mut().find(|(ix, _)| *ix == series_ix) {
            Some((_, had)) => *had += count,
            None => self.counts.push((series_ix, count)),
        }
        self
    }

    /// What's shown while the pointer is over it. Without one, it's the label and each series' count.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Whether it's the one that's now, such as today, whose label stands out.
    pub fn is_current(mut self, is_current: bool) -> Self {
        self.is_current = is_current;
        self
    }

    pub fn total(&self) -> usize {
        self.counts.iter().map(|(_, count)| count).sum()
    }

    fn of(&self, series_ix: usize) -> usize {
        self.counts
            .iter()
            .find(|(ix, _)| *ix == series_ix)
            .map_or(0, |(_, count)| *count)
    }

    /// The label, then a line for each series it has, in the series' order.
    fn said(&self, series: &[Series]) -> SharedString {
        let mut lines = vec![self.label.to_string()];
        lines.extend(series.iter().enumerate().filter_map(|(ix, series)| {
            let count = self.of(ix);
            (count > 0).then(|| format!("{count} {}", series.name()))
        }));
        lines.join("\n").into()
    }
}

/// Bars side by side, each stacked with its series from the first at the bottom up, all to the scale of the tallest.
/// A bar with nothing is a line on the floor, so a quiet day still shows.
#[derive(IntoElement)]
pub struct Bars {
    series: Vec<Series>,
    bars: Vec<Bar>,
    height: Rems,
}

impl Bars {
    pub fn new(series: Vec<Series>) -> Self {
        Self {
            series,
            bars: Vec::new(),
            height: rems(9.),
        }
    }

    /// The bars, left to right.
    pub fn bars(mut self, bars: impl IntoIterator<Item = Bar>) -> Self {
        self.bars.extend(bars);
        self
    }

    /// How tall the tallest bar is.
    pub fn height(mut self, height: Rems) -> Self {
        self.height = height;
        self
    }

    /// The tallest bar's total, which the others are drawn to the scale of; at least one.
    pub fn most(&self) -> usize {
        self.bars.iter().map(Bar::total).max().unwrap_or(0).max(1)
    }
}

impl RenderOnce for Bars {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let most = self.most();
        let series = self.series;
        let bars = self.bars.into_iter().map(|bar| {
            let total = bar.total();
            let tip = bar.tooltip.clone().unwrap_or_else(|| bar.said(&series));
            // Drawn top to bottom, so the series go in the other way round from how they stack.
            let segments = series.iter().enumerate().rev().filter_map(|(ix, series)| {
                let count = bar.of(ix);
                (count > 0).then(|| {
                    div()
                        .w_full()
                        .h(relative(count as f32 / total as f32))
                        .bg(series.color())
                })
            });
            let segments: Vec<Div> = segments.collect();
            v_flex()
                .id(bar.id)
                .flex_1()
                .min_w_0()
                .gap_1()
                .items_center()
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(
                    v_flex()
                        .w_full()
                        .h(self.height)
                        .justify_end()
                        .child(
                            v_flex()
                                .w_full()
                                .h(relative(total as f32 / most as f32))
                                .rounded_t(px(3.))
                                .overflow_hidden()
                                .children(segments),
                        )
                        .when(total == 0, |bar| {
                            bar.child(div().w_full().h(px(1.)).bg(theme.border))
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if bar.is_current {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(bar.label),
                )
        });
        h_flex().gap_1().items_end().children(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Series;
    use super::{Bar, Bars};

    #[test]
    fn a_bar_adds_up_its_counts_and_says_them_in_the_series_order() {
        let series = [
            Series::new("Succeeded", gpui_kit::black()),
            Series::new("Failed", gpui_kit::black()),
        ];
        let bar = Bar::new("d", "Fri 13").count(1, 2).count(0, 5).count(1, 1);
        assert_eq!(bar.total(), 8);
        assert_eq!(bar.said(&series).as_ref(), "Fri 13\n5 Succeeded\n3 Failed");
    }

    #[test]
    fn the_scale_is_the_tallest_bar_and_never_nothing() {
        let bars = Bars::new(Vec::new()).bars([Bar::new(1, "a").count(0, 4), Bar::new(2, "b")]);
        assert_eq!(bars.most(), 4);
        assert_eq!(Bars::new(Vec::new()).most(), 1);
    }
}
