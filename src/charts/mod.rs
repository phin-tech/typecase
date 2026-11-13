//! Charts drawn with GPUI's own elements, for a dashboard's glance at how things have gone: a [`Waffle`] of squares,
//! one for each thing counted; [`Bars`] stacked by kind, one for each day or bucket; a [`Strip`] of the last few
//! results of one thing, as a CI page shows a job's runs; and a [`Stat`], one count large. A [`ChartCard`] is the box
//! they sit in.
//!
//! Each chart is given its [`Series`], the kinds of thing it counts with their colours, and what it counts as
//! [`Mark`]s or [`Bar`]s that name a series by its index. A mark can have a tooltip and a click; what a click does is
//! the app's. The charts keep nothing between frames, so the app builds them from its state each time it draws.

mod bars;
mod strip;
mod waffle;

use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub use bars::{Bar, Bars};
pub use strip::Strip;
pub use waffle::Waffle;

/// A kind of thing a chart counts, such as `Succeeded` or `Failed`, and its colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    name: SharedString,
    color: Hsla,
}

impl Series {
    pub fn new(name: impl Into<SharedString>, color: Hsla) -> Self {
        Self {
            name: name.into(),
            color,
        }
    }

    pub fn name(&self) -> &SharedString {
        &self.name
    }

    pub fn color(&self) -> Hsla {
        self.color
    }
}

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One thing counted, a square of a [`Waffle`] or a mark of a [`Strip`], of the series at `series_ix`. Its id is the
/// thing's own, such as a run's number, so a hover stays on it as newer marks push it along.
#[derive(Clone)]
pub struct Mark {
    id: ElementId,
    series_ix: usize,
    tooltip: Option<SharedString>,
    on_click: Option<OnClick>,
}

impl Mark {
    pub fn new(id: impl Into<ElementId>, series_ix: usize) -> Self {
        Self {
            id: id.into(),
            series_ix,
            tooltip: None,
            on_click: None,
        }
    }

    /// What's shown while the pointer is over it, such as when it ran and how it went.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// What clicking it does, such as opening the run it stands for.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn series_ix(&self) -> usize {
        self.series_ix
    }

    /// The mark as an element of `width` by `height`, in its series' colour; a series that isn't there draws grey.
    fn element(
        self,
        series: &[Series],
        width: impl Into<Length>,
        height: impl Into<Length>,
        radius: Pixels,
        cx: &App,
    ) -> AnyElement {
        let color = series
            .get(self.series_ix)
            .map_or(cx.theme().muted_foreground, Series::color);
        let clickable = self.on_click.is_some();
        div()
            .id(self.id)
            .flex_none()
            .w(width.into())
            .h(height.into())
            .rounded(radius)
            .bg(color)
            .when(clickable, |mark| {
                mark.cursor_pointer().hover(|mark| mark.opacity(0.7))
            })
            .when_some(self.tooltip, |mark, text| {
                mark.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
            })
            .when_some(self.on_click, |mark, handler| {
                mark.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .into_any_element()
    }
}

/// How many marks there are of each series, by index.
fn counts(marks: &[Mark], series: usize) -> Vec<usize> {
    let mut counts = vec![0; series];
    for mark in marks {
        if let Some(count) = counts.get_mut(mark.series_ix) {
            *count += 1;
        }
    }
    counts
}

/// A share of a whole, out of 100, rounded; none of nothing is 0.
pub fn percent(part: usize, whole: usize) -> usize {
    (part * 100 + whole / 2).checked_div(whole).unwrap_or(0)
}

/// A box for a chart, with its title and perhaps a few words at the other end of its top line.
#[derive(IntoElement)]
pub struct ChartCard {
    title: Option<SharedString>,
    aside: Option<SharedString>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ChartCard {
    pub fn new() -> Self {
        Self {
            title: None,
            aside: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A few quiet words at the right of the title, such as the scale: `most 79`.
    pub fn aside(mut self, aside: impl Into<SharedString>) -> Self {
        self.aside = Some(aside.into());
        self
    }
}

impl Default for ChartCard {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for ChartCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for ChartCard {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ChartCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let top = self.title.is_some() || self.aside.is_some();
        v_flex()
            .gap_3()
            .p_4()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .refine_style(&self.style)
            .when(top, |card| {
                card.child(
                    h_flex()
                        .gap_2()
                        .justify_between()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .children(self.title.map(|title| div().truncate().child(title)))
                        .children(
                            self.aside
                                .map(|aside| div().flex_none().text_xs().child(aside)),
                        ),
                )
            })
            .children(self.children)
    }
}

/// One count, large, with what it is above it and a few words below; tinted when it wants noticing.
#[derive(IntoElement)]
pub struct Stat {
    label: SharedString,
    value: SharedString,
    note: Option<SharedString>,
    tint: Option<Hsla>,
    style: StyleRefinement,
}

impl Stat {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            note: None,
            tint: None,
            style: StyleRefinement::default(),
        }
    }

    /// A few words under the count, such as what it's out of: `1050 in 14 days`.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The count's colour, for one that wants noticing, such as failures in the theme's `danger`.
    pub fn tint(mut self, color: Hsla) -> Self {
        self.tint = Some(color);
        self
    }
}

impl Styled for Stat {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Stat {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        ChartCard::new()
            .flex_1()
            .min_w_0()
            .gap_1()
            .refine_style(&self.style)
            .title(self.label)
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.tint.unwrap_or(theme.foreground))
                    .child(self.value),
            )
            .children(self.note.map(|note| {
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(note)
            }))
    }
}

/// A line for each series that has any, with its swatch, its name and how many of `total` it has.
fn legend(series: &[Series], counts: &[usize], cx: &App) -> Div {
    let theme = cx.theme();
    let total: usize = counts.iter().sum();
    v_flex().gap_1p5().children(
        series
            .iter()
            .zip(counts)
            .filter(|(_, count)| **count > 0)
            .map(|(series, count)| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .child(
                        div()
                            .flex_none()
                            .size(rems(0.6))
                            .rounded(px(2.))
                            .bg(series.color),
                    )
                    .child(div().flex_1().child(series.name.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .child(format!("{count} · {}%", percent(*count, total))),
                    )
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::{Mark, counts, percent};

    #[test]
    fn a_share_is_rounded_and_a_share_of_nothing_is_none() {
        assert_eq!(percent(2, 3), 67);
        assert_eq!(percent(1, 3), 33);
        assert_eq!(percent(0, 0), 0);
    }

    #[test]
    fn marks_are_counted_by_their_series_and_one_of_no_series_is_left_out() {
        let marks = [
            Mark::new(1, 0),
            Mark::new(2, 1),
            Mark::new(3, 1),
            Mark::new(4, 7),
        ];
        assert_eq!(counts(&marks, 2), [1, 2]);
    }
}
