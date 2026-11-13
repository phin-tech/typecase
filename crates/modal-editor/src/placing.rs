use gpui_kit::base::input::{EditorState, RopeExt};
use gpui_kit::*;
use typecase_vim::Placement;

use crate::overlay::anchor;

/// How thick the insertion line is.
const THICKNESS: Pixels = px(2.);

/// How wide the bar beside the lines being placed is.
const BAR: Pixels = px(3.);

/// Tints the lines being placed and draws the insertion line across the editor. It's painted
/// here rather than as a selection because the kit scrolls to its selection, and the view has
/// to follow the line instead.
pub(crate) fn placing_marks(
    state: Entity<EditorState>,
    placement: Placement,
    tint: Hsla,
    line: Hsla,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let state = state.read(cx);
            let count = state.text().lines_len();
            let row_of = |line: usize| {
                if line >= count {
                    return None;
                }
                let start = state.text().line_start_offset(line);
                state.range_to_bounds(&(start..start))
            };
            let top_of = |line: usize| row_of(line).map(|row| row.origin.y);
            // The top of a line's row, or the foot of the last line for the end of the text.
            let edge = |gap: usize| {
                top_of(gap).or_else(|| {
                    (gap >= count)
                        .then(|| row_of(count - 1).map(|row| row.origin.y + row.size.height))
                        .flatten()
                })
            };
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if let Some(top) = top_of(placement.first) {
                    let bottom = edge(placement.last + 1).unwrap_or_else(|| bounds.bottom());
                    let tinted = Bounds::from_corners(
                        point(bounds.left(), top),
                        point(bounds.right(), bottom.max(top)),
                    );
                    window.paint_quad(fill(tinted, tint));
                    // The tint has to stay faint to keep the text readable under it.
                    let edge = Bounds::new(tinted.origin, size(BAR, tinted.size.height));
                    window.paint_quad(fill(edge, line));
                }
                let shown = placement.gap >= count
                    || anchor(placement.gap, placement.gap, top_of).is_some();
                if let Some(y) = edge(placement.gap).filter(|_| shown) {
                    let at = Bounds::new(
                        point(bounds.left(), y - THICKNESS / 2.),
                        size(bounds.size.width, THICKNESS),
                    );
                    window.paint_quad(fill(at, line));
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
