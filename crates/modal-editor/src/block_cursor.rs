use gpui_kit::base::input::{EditorState, RopeExt};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// The Normal mode block and the character drawn on it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct CursorColors {
    pub background: Hsla,
    pub foreground: Hsla,
}

impl CursorColors {
    pub fn new(background: Hsla, foreground: Hsla) -> Self {
        Self {
            background,
            foreground,
        }
    }

    /// The theme's caret colour for the block, and its background for the character on it, as the editor draws it
    /// unless the app chooses others.
    pub fn from_theme(cx: &App) -> Self {
        let theme = cx.theme();
        Self::new(theme.caret, theme.background)
    }
}

/// Paints the Normal mode block over the editor, which has no block style of its own.
/// Runs after the editor so it uses this frame's layout, including wrapping and scroll.
/// `head` places it while the editor's own cursor is at the far end of a selection.
pub(crate) fn block_cursor(
    state: Entity<EditorState>,
    head: Option<usize>,
    colors: CursorColors,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let state = state.read(cx);
            let offset = head.unwrap_or_else(|| state.cursor());
            let Some(caret) = state.range_to_bounds(&(offset..offset)) else {
                return;
            };
            let glyph = match state.text().char_at(offset) {
                None | Some('\n' | '\r' | '\t') => " ".to_string(),
                Some(c) => c.to_string(),
            };
            let style = window.text_style();
            let run = TextRun {
                len: glyph.len(),
                font: style.font(),
                color: colors.foreground,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let font_size = style.font_size.to_pixels(window.rem_size());
            let line = window
                .text_system()
                .shape_line(glyph.into(), font_size, &[run], None);
            let block = Bounds::new(caret.origin, size(line.width, caret.size.height));
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                window.paint_quad(fill(block, colors.background));
                let _ = line.paint(
                    block.origin,
                    block.size.height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
