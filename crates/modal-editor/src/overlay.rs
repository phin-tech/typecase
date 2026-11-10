use std::sync::Arc;

use gpui_kit::base::input::{EditorState, RopeExt};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// A row of text in an overlay, drawn in place of one line.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct OverlayRow {
    pub text: SharedString,
    pub color: Hsla,
    pub bold: bool,
    /// Drawn behind the row, as for the cursor's line.
    pub background: Option<Hsla>,
}

impl OverlayRow {
    /// `text` in `color`, regular, with nothing behind it.
    pub fn new(text: impl Into<SharedString>, color: Hsla) -> Self {
        Self {
            text: text.into(),
            color,
            bold: false,
            background: None,
        }
    }

    pub fn bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn background(mut self, background: Hsla) -> Self {
        self.background = Some(background);
        self
    }
}

/// What an overlay shows.
#[derive(Clone, Debug)]
pub enum OverlayContent {
    Image(Arc<Image>),
    Rows(Vec<OverlayRow>),
}

impl PartialEq for OverlayContent {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Image(a), Self::Image(b)) => Arc::ptr_eq(a, b),
            (Self::Rows(a), Self::Rows(b)) => a == b,
            _ => false,
        }
    }
}

/// Something drawn over whole lines of the text. The lines keep their place, so it takes
/// up exactly the rows they do.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Overlay {
    pub first_line: usize,
    pub last_line: usize,
    pub content: OverlayContent,
    /// Hides the lines beneath, where the content doesn't reach.
    pub background: Hsla,
}

impl Overlay {
    /// `content` over the lines `first_line..=last_line`, on `background`.
    pub fn new(
        first_line: usize,
        last_line: usize,
        content: OverlayContent,
        background: Hsla,
    ) -> Self {
        Self {
            first_line,
            last_line,
            content,
            background,
        }
    }
}

fn drawn_row(row: &OverlayRow, height: Pixels) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .w_full()
        .h(height)
        // Undoes the overlay's reach past the text's edge.
        .pl(px(2.))
        .flex_shrink_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(row.color)
        .when(row.bold, |this| this.font_weight(FontWeight::BOLD))
        .when_some(row.background, |this, background| this.bg(background))
        .child(row.text.clone())
}

/// Paints over the editor, after it has laid out this frame's rows.
pub(crate) fn overlays(state: Entity<EditorState>, overlays: Vec<Overlay>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let mut elements = Vec::new();
            for overlay in &overlays {
                let Some((origin, width, height)) = placed(&state, overlay, bounds, cx) else {
                    continue;
                };
                // Centred like this it fits the box, and the clip keeps it off the lines
                // around it whatever size it comes out.
                let base = div()
                    .flex()
                    .w(width)
                    .h(height)
                    .overflow_hidden()
                    .bg(overlay.background);
                let mut element = match &overlay.content {
                    OverlayContent::Image(image) => base
                        .items_center()
                        .justify_center()
                        .child(
                            img(image.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element(),
                    OverlayContent::Rows(rows) => {
                        let row_height = height / rows.len().max(1) as f32;
                        base.flex_col()
                            .children(rows.iter().map(|row| drawn_row(row, row_height)))
                            .into_any_element()
                    }
                };
                let space = size(width.into(), height.into());
                let _ = element.prepaint_as_root(origin, space, window, cx);
                elements.push(element);
            }
            elements
        },
        move |bounds, mut elements, window, cx| {
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                for element in &mut elements {
                    element.paint(window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Where an overlay goes, as `(origin, width, height)`. Rows are all one height, and a
/// line that soft-wraps inside the overlay would make it a row short.
fn placed(
    state: &Entity<EditorState>,
    overlay: &Overlay,
    bounds: Bounds<Pixels>,
    cx: &App,
) -> Option<(Point<Pixels>, Pixels, Pixels)> {
    let state = state.read(cx);
    if (overlay.first_line + 1..=overlay.last_line).any(|line| state.is_line_hidden(line)) {
        return None;
    }
    let row_of = |line: usize| {
        if line >= state.text().lines_len() {
            return None;
        }
        let start = state.text().line_start_offset(line);
        state.range_to_bounds(&(start..start))
    };
    let (line, row) = anchor(overlay.first_line, overlay.last_line, |line| {
        row_of(line).map(|row| row.origin.y)
    })?;
    let row = row_of(line).filter(|found| found.origin.y == row)?;
    let row_height = row.size.height;
    let lines = overlay.last_line - overlay.first_line + 1;
    // A little past the text's edge, where the editor draws its indent guides.
    let origin = point(
        row.origin.x - px(2.),
        row.origin.y - row_height * (line - overlay.first_line) as f32,
    );
    Some((origin, bounds.right() - origin.x, row_height * lines as f32))
}

/// The lowest line of `first..=last` that's laid out, with its row. The kit reports lines
/// below the view as nothing, but lines above it as the view's top row, so only the
/// lowest can be trusted, and a next line on that same row means all of them are above.
pub(crate) fn anchor(
    first: usize,
    last: usize,
    row_of: impl Fn(usize) -> Option<Pixels>,
) -> Option<(usize, Pixels)> {
    let (line, row) = (first..=last)
        .rev()
        .find_map(|line| row_of(line).map(|row| (line, row)))?;
    (line < last || row_of(last + 1) != Some(row)).then_some((line, row))
}

#[cfg(test)]
mod tests {
    use super::anchor;
    use gpui_kit::{Pixels, px};

    /// A view showing `top..bottom`, reporting rows as the kit does.
    fn view(top: usize, bottom: usize) -> impl Fn(usize) -> Option<Pixels> {
        move |line| (line < bottom).then(|| px(line.saturating_sub(top) as f32 * 20.))
    }

    #[test]
    fn anchors_on_the_lowest_line_showing() {
        assert_eq!(anchor(5, 8, view(0, 30)), Some((8, px(160.))));
    }

    #[test]
    fn a_block_cut_off_at_the_top_is_measured_from_a_true_row() {
        assert_eq!(anchor(5, 8, view(7, 30)), Some((8, px(20.))));
        assert_eq!(anchor(5, 8, view(8, 30)), Some((8, px(0.))));
    }

    #[test]
    fn a_block_cut_off_at_the_bottom_uses_what_shows() {
        assert_eq!(anchor(5, 8, view(0, 7)), Some((6, px(120.))));
    }

    #[test]
    fn a_block_out_of_view_has_no_anchor() {
        assert_eq!(anchor(5, 8, view(9, 30)), None);
        assert_eq!(anchor(5, 8, view(20, 30)), None);
        assert_eq!(anchor(5, 8, view(0, 5)), None);
    }
}
