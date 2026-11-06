// TYPECASE: this whole file is the patch's.
//! Text shown in place of part of a line, such as a Task's title over the id that names it. The text is unchanged:
//! only what's drawn differs. The line is shaped as it's shown, then each glyph is pointed back at the text, the
//! replacement's at the start of the range it replaces, and that layout is put in a line shaped from the text. So the
//! line keeps its highlighting, the replacement takes the highlighting of what it replaces, and positions on the line
//! still count in the text, which is what the caret, selections and the mouse use.

use std::ops::Range;
use std::sync::Arc;

use gpui::{LineLayout, Pixels, SharedString, ShapedLine, TextRun, Window};

/// A stretch of the line as it's shown: copied from the text, or a replacement for `source.start..source.end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub shown: Range<usize>,
    pub source: Range<usize>,
    pub replaced: bool,
}

/// What `text` shows with `replaced` (ranges in `text`, sorted, apart, on char boundaries) drawn in place, its runs,
/// and where each piece of it came from. `runs` cover `text`.
pub(crate) fn shown(
    text: &str,
    runs: &[TextRun],
    replaced: &[(Range<usize>, SharedString)],
) -> (String, Vec<TextRun>, Vec<Piece>) {
    let mut shown = String::with_capacity(text.len());
    let mut shown_runs: Vec<TextRun> = vec![];
    let mut pieces = vec![];
    let mut at = 0;
    let copy = |range: Range<usize>,
                shown: &mut String,
                shown_runs: &mut Vec<TextRun>,
                pieces: &mut Vec<Piece>| {
        if range.is_empty() {
            return;
        }
        let start = shown.len();
        shown.push_str(&text[range.clone()]);
        shown_runs.extend(slice_runs(runs, range.clone()));
        pieces.push(Piece {
            shown: start..shown.len(),
            source: range,
            replaced: false,
        });
    };
    for (range, with) in replaced {
        copy(at..range.start, &mut shown, &mut shown_runs, &mut pieces);
        // In the style of what it replaces, as it begins.
        if let Some(style) = slice_runs(runs, range.start..range.start + 1).first() {
            shown_runs.push(TextRun {
                len: with.len(),
                ..style.clone()
            });
        }
        let start = shown.len();
        shown.push_str(with);
        pieces.push(Piece {
            shown: start..shown.len(),
            source: range.clone(),
            replaced: true,
        });
        at = range.end;
    }
    copy(at..text.len(), &mut shown, &mut shown_runs, &mut pieces);
    (shown, shown_runs, pieces)
}

/// Points `layout`'s glyphs, shaped from the shown text, back at the text `pieces` came from, `len` bytes long. A
/// replacement's glyphs all point at the start of what it replaces, so it's one place to the caret and the mouse.
pub(crate) fn point_back(layout: &mut LineLayout, pieces: &[Piece], len: usize) {
    for glyph in layout.runs.iter_mut().flat_map(|run| run.glyphs.iter_mut()) {
        let Some(piece) = pieces
            .iter()
            .find(|piece| piece.shown.contains(&glyph.index))
        else {
            glyph.index = len;
            continue;
        };
        glyph.index = if piece.replaced {
            piece.source.start
        } else {
            piece.source.start + (glyph.index - piece.shown.start)
        };
    }
    layout.len = len;
}

/// `line`, shaped from `text` with `runs`, drawn with `replaced` in place.
pub(crate) fn draw_in_place(
    line: &mut ShapedLine,
    text: &str,
    runs: &[TextRun],
    replaced: &[(Range<usize>, SharedString)],
    font_size: Pixels,
    window: &mut Window,
) {
    if replaced.is_empty() {
        return;
    }
    let (shown, shown_runs, pieces) = shown(text, runs, replaced);
    let shaped = window
        .text_system()
        .shape_line(shown.into(), font_size, &shown_runs, None);
    let mut layout = LineLayout {
        font_size: shaped.font_size,
        width: shaped.width,
        ascent: shaped.ascent,
        descent: shaped.descent,
        runs: shaped.runs.clone(),
        len: shaped.len,
    };
    point_back(&mut layout, &pieces, text.len());
    **line = Arc::new(layout);
}

/// The parts of `runs` over `range`.
fn slice_runs(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut sliced = vec![];
    let mut at = 0;
    for run in runs {
        let (start, end) = (at, at + run.len);
        at = end;
        let from = start.max(range.start);
        let to = end.min(range.end);
        if from < to {
            sliced.push(TextRun {
                len: to - from,
                ..run.clone()
            });
        }
    }
    sliced
}

#[cfg(test)]
mod tests {
    use super::{Piece, point_back, shown};
    use gpui::{
        FontId, GlyphId, Hsla, LineLayout, Point, ShapedGlyph, ShapedRun, TextRun, font, px,
    };

    fn run(len: usize, color: Hsla) -> TextRun {
        TextRun {
            len,
            font: font("Helvetica"),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    #[test]
    fn a_replacement_is_shown_in_the_style_of_what_it_replaces() {
        let (red, blue) = (gpui::red(), gpui::blue());
        // `- [ ] Ship depends:k3f9`, the Field blue.
        let text = "- [ ] Ship depends:k3f9";
        let runs = [run(11, red), run(12, blue)];
        let replaced = [(19..23, "Get sign-off".into())];
        let (shown_text, shown_runs, pieces) = shown(text, &runs, &replaced);
        assert_eq!(shown_text, "- [ ] Ship depends:Get sign-off");
        let lens: Vec<(usize, Hsla)> = shown_runs.iter().map(|run| (run.len, run.color)).collect();
        assert_eq!(lens, [(11, red), (8, blue), (12, blue)]);
        assert_eq!(
            pieces,
            [
                Piece {
                    shown: 0..19,
                    source: 0..19,
                    replaced: false
                },
                Piece {
                    shown: 19..31,
                    source: 19..23,
                    replaced: true
                },
            ]
        );
    }

    #[test]
    fn glyphs_point_back_at_the_text_and_a_replacement_at_its_start() {
        // "ab" + "XYZ" in place of "cd" + "e": shown "abXYZe", text "abcde".
        let pieces = [
            Piece {
                shown: 0..2,
                source: 0..2,
                replaced: false,
            },
            Piece {
                shown: 2..5,
                source: 2..4,
                replaced: true,
            },
            Piece {
                shown: 5..6,
                source: 4..5,
                replaced: false,
            },
        ];
        let glyph = |index: usize| ShapedGlyph {
            id: GlyphId(0),
            position: Point::new(px(index as f32 * 10.), px(0.)),
            index,
            is_emoji: false,
        };
        let mut layout = LineLayout {
            len: 6,
            runs: vec![ShapedRun {
                font_id: FontId(0),
                glyphs: (0..6).map(glyph).collect(),
            }],
            ..LineLayout::default()
        };
        point_back(&mut layout, &pieces, 5);
        let indices: Vec<usize> = layout.runs[0].glyphs.iter().map(|glyph| glyph.index).collect();
        assert_eq!(indices, [0, 1, 2, 2, 2, 4]);
        assert_eq!(layout.len, 5);
    }
}
