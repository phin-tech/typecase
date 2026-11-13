//! Math and Mermaid diagrams in the Agent panel's answers, with the `rich-answers` feature: `$…$` in a line,
//! `$$…$$` as a block, and a code block in `mermaid`. Each is drawn by `typecase-rich` as an SVG whose text is paths,
//! and shown as an image in the theme's colours. One that can't be drawn shows as it was written.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::{Arc, LazyLock, Mutex};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, markdown_ast::Node,
};
use gpui_kit::*;

/// The extensions an answer's view is given.
pub(crate) fn extensions() -> MarkdownExtensions {
    MarkdownExtensions::default()
        .plugin(InlineMath)
        .plugin(BlockMath)
        .plugin(Mermaid)
}

/// What a node holds: its source, and what kind of drawing it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Source {
    Math { tex: String, display: bool },
    Mermaid(String),
}

const INLINE_MATH: &str = "typecase-inline-math";
const BLOCK_MATH: &str = "typecase-block-math";
const MERMAID: &str = "typecase-mermaid";

struct InlineMath;
struct BlockMath;
struct Mermaid;

impl MarkdownPlugin for InlineMath {
    fn name(&self) -> &str {
        INLINE_MATH
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::InlineMath(math) = node else {
            return None;
        };
        // Copied, and shown if it can't be drawn, as it was written.
        let written = cx.node_source(node).unwrap_or(&math.value).to_string();
        // `$$…$$` on one line is read as inline math, but it's written to be display math, as KaTeX takes it.
        let source = Source::Math {
            tex: math.value.clone(),
            display: written.starts_with("$$"),
        };
        Some(MarkdownNode::new(INLINE_MATH, source).text(written))
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let source = node.data::<Source>()?;
        let color = hex(context.text_style().color);
        // Without a drawing, the view shows the node's text: the formula as written.
        let drawing = drawn(source, f32::from(context.font_size()), &color, cx)?;
        // A formula with nothing below the line has its baseline at its bottom, and the text drops a drawing whose
        // baseline is past its bottom, as rounding to the pixel put it. In a box a whole number of pixels tall, at its
        // top, it stays within.
        let image = img(drawing.image.clone())
            .w(px(drawing.width))
            .h(px(drawing.height));
        let line = div()
            .flex_none()
            .w(px(drawing.width))
            .h(px(drawing.height.ceil()))
            .child(image);
        Some(InlineElement::new(line).with_baseline(px(drawing.baseline.min(drawing.height))))
    }
}

impl MarkdownPlugin for BlockMath {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        BLOCK_MATH
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Math(math) = node else {
            return None;
        };
        let written = cx.node_source(node).unwrap_or(&math.value).to_string();
        let source = Source::Math {
            tex: math.value.clone(),
            display: true,
        };
        Some(MarkdownNode::new(BLOCK_MATH, source).text(written))
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        block(node, window.rem_size(), cx)
    }
}

impl MarkdownPlugin for Mermaid {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        MERMAID
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::Code(code) = node else {
            return None;
        };
        if code.lang.as_deref() != Some("mermaid") {
            return None;
        }
        let written = cx.node_source(node).unwrap_or(&code.value).to_string();
        Some(MarkdownNode::new(MERMAID, Source::Mermaid(code.value.clone())).text(written))
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // A diagram's labels a little smaller than the text, as a figure's are.
        block(node, window.rem_size() * 0.9, cx)
    }
}

/// A formula or diagram on its own lines, made smaller to fit a narrow panel; as written, in the code font, if it
/// can't be drawn.
fn block(node: &MarkdownNode, size: Pixels, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let (foreground, muted, mono) = (
        theme.foreground,
        theme.muted_foreground,
        theme.mono_font_family.clone(),
    );
    let drawing = node
        .data::<Source>()
        .and_then(|source| drawn(source, f32::from(size), &hex(foreground), cx));
    // Named for what it shows, so it keeps its scroll while the answer around it grows.
    let id = SharedString::from(format!("rich-{:x}", digest(node.as_text())));
    match drawing {
        // As wide as the panel lets it be, up to its own size, and as tall as that makes it.
        Some(drawing) => div()
            .id(id)
            .w_full()
            .my_2()
            .child(
                img(drawing.image.clone())
                    .w_full()
                    .max_w(px(drawing.width))
                    .aspect_ratio(drawing.width / drawing.height),
            )
            .into_any_element(),
        None => div()
            .my_2()
            .font_family(mono)
            .text_sm()
            .text_color(muted)
            .whitespace_normal()
            .child(node.as_text().to_string())
            .into_any_element(),
    }
}

/// A drawing, ready to show.
#[derive(Clone)]
struct Drawn {
    image: Arc<Image>,
    width: f32,
    height: f32,
    baseline: f32,
}

/// The most drawings kept. An answer still coming in draws a diagram again with each line, so they're let go of
/// once there are this many.
const KEPT: usize = 256;

/// Drawings by what they show and how, `None` for one that couldn't be drawn, so a view that's drawn every frame
/// lays out each formula and diagram once.
static DRAWN: LazyLock<Mutex<HashMap<u64, Option<Drawn>>>> = LazyLock::new(Default::default);

/// `source` drawn at `size` pixels in `color`, the theme's colours for a diagram; `None` if it can't be drawn.
fn drawn(source: &Source, size: f32, color: &str, cx: &App) -> Option<Drawn> {
    let theme = cx.theme();
    let colors = typecase_rich::Colors::new(
        color,
        hex(theme.secondary),
        hex(theme.border),
        theme.mode.is_dark(),
    );
    let mut hasher = DefaultHasher::new();
    (
        source,
        size.to_bits(),
        color,
        &colors.fill,
        &colors.border,
        colors.is_dark,
    )
        .hash(&mut hasher);
    let key = hasher.finish();
    let mut kept = DRAWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(drawn) = kept.get(&key) {
        return drawn.clone();
    }
    let drawing = match source {
        Source::Math { tex, display } => typecase_rich::math(tex, *display, size, color),
        Source::Mermaid(source) => typecase_rich::mermaid(source, size, &colors),
    };
    let drawn = drawing.ok().map(|drawing| Drawn {
        image: Arc::new(Image::from_bytes(ImageFormat::Svg, drawing.svg)),
        width: drawing.width,
        height: drawing.height,
        baseline: drawing.baseline,
    });
    if kept.len() >= KEPT {
        kept.clear();
    }
    kept.insert(key, drawn.clone());
    drawn
}

/// `color` as CSS, `#rrggbb`.
fn hex(color: Hsla) -> String {
    let rgba = color.to_rgb();
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(rgba.r),
        byte(rgba.g),
        byte(rgba.b)
    )
}

fn digest(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::hex;
    use gpui_kit::{Hsla, Rgba};

    #[test]
    fn a_colour_is_written_as_css_hex() {
        let color: Hsla = Rgba {
            r: 1.,
            g: 0.5,
            b: 0.,
            a: 1.,
        }
        .into();
        assert_eq!(hex(color), "#ff8000");
    }
}
