//! A strip: one thing's last few results as a row of thin marks, as a CI page shows a job's runs.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;

use super::{Mark, Series};

/// A row of thin marks, oldest at the left, holding the newest `length` of them (24 unless it's told). Fewer marks
/// leave faint places at the left, so the newest line up from one strip to the next.
#[derive(IntoElement)]
pub struct Strip {
    series: Vec<Series>,
    marks: Vec<Mark>,
    length: usize,
}

impl Strip {
    pub fn new(series: Vec<Series>) -> Self {
        Self {
            series,
            marks: Vec::new(),
            length: 24,
        }
    }

    /// The marks, oldest first.
    pub fn marks(mut self, marks: impl IntoIterator<Item = Mark>) -> Self {
        self.marks.extend(marks);
        self
    }

    /// How many places it has.
    pub fn length(mut self, length: usize) -> Self {
        self.length = length;
        self
    }
}

impl RenderOnce for Strip {
    fn render(mut self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let over = self.marks.len().saturating_sub(self.length);
        self.marks.drain(..over);
        let empty = self.length - self.marks.len();
        let (width, height, radius) = (px(6.), rems(1.1), px(1.5));
        let faint = cx.theme().border.opacity(0.5);
        h_flex()
            .flex_none()
            .gap(px(2.))
            .children((0..empty).map(|_| {
                div()
                    .flex_none()
                    .w(width)
                    .h(height)
                    .rounded(radius)
                    .bg(faint)
            }))
            .children(
                self.marks
                    .into_iter()
                    .map(|mark| mark.element(&self.series, width, height, radius, cx)),
            )
    }
}
