//! Math and Mermaid diagrams as SVG that a GPUI image can show as it is.
//!
//! GPUI draws an SVG with the system's fonts, and KaTeX's aren't among them, so each drawing's text is turned into
//! paths here, with the fonts it was laid out in. What comes back needs no font to show.

use std::sync::{Arc, OnceLock};

/// A formula or diagram, ready to show.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Drawing {
    /// SVG whose text is paths.
    pub svg: Vec<u8>,
    /// Its size in pixels at the size it was asked for.
    pub width: f32,
    pub height: f32,
    /// How far down from its top the baseline is, for a formula in a line of text to sit on it. A diagram's is its
    /// height.
    pub baseline: f32,
}

/// The colours a diagram is drawn in, as CSS colours (`#rrggbb`), so it matches the app's theme.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Colors {
    /// Text and lines.
    pub foreground: String,
    /// Inside boxes.
    pub fill: String,
    /// Boxes' edges.
    pub border: String,
    /// Whether the theme is dark, which picks the diagram's other colours.
    pub is_dark: bool,
}

impl Colors {
    pub fn new(
        foreground: impl Into<String>,
        fill: impl Into<String>,
        border: impl Into<String>,
        is_dark: bool,
    ) -> Self {
        Self {
            foreground: foreground.into(),
            fill: fill.into(),
            border: border.into(),
            is_dark,
        }
    }
}

/// `tex` laid out by KaTeX, `size` pixels to the em, in `color` wherever the formula doesn't choose one. `display`
/// lays it out as a block of its own, `$$…$$`, rather than in a line of text.
pub fn math(tex: &str, display: bool, size: f32, color: &str) -> Result<Drawing, String> {
    let context = katex_native::katex::KatexContext::default();
    let layout = katex_native::layout(&context, tex, display).map_err(|error| error.to_string())?;
    let svg = katex_native::svg::to_svg(&layout, f64::from(size), color);
    let height = layout
        .height
        .max(layout.tag.as_ref().map_or(0., |tag| tag.height));
    flatten(&svg, katex_native::raster::svg_options()).map(|(svg, width, full)| Drawing {
        svg,
        width,
        height: full,
        baseline: (height * f64::from(size)) as f32,
    })
}

/// A Mermaid diagram, drawn in `colors` with the system's sans-serif at `size` pixels.
pub fn mermaid(source: &str, size: f32, colors: &Colors) -> Result<Drawing, String> {
    let mut theme = if colors.is_dark {
        mermaid_rs_renderer::Theme::dark()
    } else {
        mermaid_rs_renderer::Theme::modern()
    };
    theme.font_family = "Helvetica Neue, Helvetica, Arial, sans-serif".into();
    theme.font_size = size;
    // The panel's own background shows through.
    theme.background = "transparent".into();
    theme.primary_color.clone_from(&colors.fill);
    theme.primary_border_color.clone_from(&colors.border);
    theme.primary_text_color.clone_from(&colors.foreground);
    theme.text_color.clone_from(&colors.foreground);
    theme.line_color.clone_from(&colors.foreground);
    // An edge's label sits on the panel, not in a box of Mermaid's own white.
    theme.edge_label_background = "transparent".into();
    let options = mermaid_rs_renderer::RenderOptions {
        theme,
        ..Default::default()
    };
    let svg = mermaid_rs_renderer::render_with_options(source, options)
        .map_err(|error| error.to_string())?;
    flatten(&svg, system_fonts()).map(|(svg, width, height)| Drawing {
        svg,
        width,
        height,
        baseline: height,
    })
}

/// `svg` with its text as paths in the fonts `options` has, and its size.
fn flatten(svg: &str, options: &usvg::Options<'_>) -> Result<(Vec<u8>, f32, f32), String> {
    let tree = usvg::Tree::from_str(svg, options).map_err(|error| error.to_string())?;
    let size = tree.size();
    let written = tree.to_string(&usvg::WriteOptions::default());
    Ok((written.into_bytes(), size.width(), size.height()))
}

/// Options for a diagram, whose text is in the system's fonts. Loading them is slow, so it's done once.
fn system_fonts() -> &'static usvg::Options<'static> {
    static OPTIONS: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        usvg::Options {
            fontdb: Arc::new(fonts),
            ..Default::default()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Colors, math, mermaid};

    fn has_no_text(svg: &[u8]) -> bool {
        !String::from_utf8_lossy(svg).contains("<text")
    }

    #[test]
    fn a_formula_is_drawn_as_paths_with_its_baseline_inside_it() {
        let drawing = math(r"\frac{1}{3} + x^2", false, 16., "#112233").unwrap();
        assert!(has_no_text(&drawing.svg));
        assert!(String::from_utf8_lossy(&drawing.svg).contains("<path"));
        assert!(drawing.width > 16.);
        assert!(drawing.baseline > 0. && drawing.baseline < drawing.height);
    }

    #[test]
    fn a_formula_with_nothing_below_the_line_has_its_baseline_within_it() {
        // GPUI's text drops an inline drawing whose baseline is past its bottom, and float rounding put these there.
        for tex in ["z", "x", "E = mc^2", "a + b = c"] {
            let drawing = math(tex, false, 15., "black").unwrap();
            assert!(
                drawing.baseline <= drawing.height,
                "{tex}: {} > {}",
                drawing.baseline,
                drawing.height
            );
        }
    }

    #[test]
    fn a_formula_is_drawn_in_the_colour_asked_for() {
        let drawing = math("x", false, 16., "#112233").unwrap();
        assert!(String::from_utf8_lossy(&drawing.svg).contains("#112233"));
    }

    #[test]
    fn a_formula_that_doesnt_parse_says_why() {
        assert!(math(r"\frac{1}", false, 16., "black").is_err());
    }

    #[test]
    fn a_diagram_is_drawn_as_paths_in_the_themes_colours() {
        let colors = Colors::new("#101010", "#eeeeee", "#999999", false);
        let drawing = mermaid("flowchart LR\n  A[Ask] --> B[Answer]", 13., &colors).unwrap();
        assert!(has_no_text(&drawing.svg));
        let svg = String::from_utf8_lossy(&drawing.svg).to_lowercase();
        assert!(
            svg.contains("#eeeeee"),
            "the boxes are filled with the theme's fill"
        );
        assert!(drawing.width > 0. && drawing.height > 0.);
        assert_eq!(drawing.baseline, drawing.height);
    }

    #[test]
    fn a_diagram_that_doesnt_parse_says_why() {
        let colors = Colors::new("#101010", "#eeeeee", "#999999", false);
        assert!(mermaid("this is not a diagram", 13., &colors).is_err());
    }
}
