//! Whether a theme's text can be read: WCAG contrast, for an app to test its own themes with.

use std::fmt;

use gpui_kit::component::Theme;
use gpui_kit::{App, Hsla, Rgba, SharedString};

/// The syntax colours a code view uses, by the names gpui-kit's highlighter gives them.
const SYNTAX: [&str; 41] = [
    "attribute",
    "boolean",
    "comment",
    "comment.doc",
    "constant",
    "constructor",
    "embedded",
    "emphasis",
    "emphasis.strong",
    "enum",
    "function",
    "hint",
    "keyword",
    "label",
    "link_text",
    "link_uri",
    "number",
    "operator",
    "predictive",
    "preproc",
    "primary",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.list_marker",
    "punctuation.special",
    "string",
    "string.escape",
    "string.regex",
    "string.special",
    "string.special.symbol",
    "tag",
    "tag.doctype",
    "text.code.span",
    "text.literal",
    "title",
    "type",
    "variable",
    "variable.special",
    "variant",
];

/// What text needs: 4.5:1, WCAG's AA for body text.
const TEXT: f32 = 4.5;
/// What comments need: 3:1, as they're meant to sit back.
const COMMENT: f32 = 3.;

/// The WCAG contrast ratio between two colours, from 1 (the same) to 21 (black on white). Body text
/// wants 4.5 or more. Each colour is taken as the 8-bit colour it's drawn as, and transparency is
/// ignored.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    ((a.max(b) + 0.05) / (a.min(b) + 0.05)) as f32
}

fn luminance(color: Hsla) -> f64 {
    let color = Rgba::from(color);
    let channel = |value: f32| {
        let value = f64::from((value.clamp(0., 1.) * 255.).round()) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// A pair of a theme's colours that reads at less than it needs, from [`check`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Problem {
    pub theme: SharedString,
    /// Which colours, such as `muted text on selected rows`.
    pub what: String,
    pub ratio: f32,
    pub needed: f32,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.needed == 0. {
            return write!(f, "{}: {}", self.theme, self.what);
        }
        write!(
            f,
            "{}: {} is {:.2}:1, wanting {}:1",
            self.theme, self.what, self.ratio, self.needed
        )
    }
}

/// Checks the installed theme called `name`, as the app refines it, for colours that are hard to
/// read. Text and muted text on pages, sidebars, selected rows and popovers, links and the status
/// colours on pages, and a primary button's text all want 4.5:1. So does each syntax colour on the code view's
/// background, except comments, which want 3:1. Nothing wrong is an empty list; a theme that isn't
/// installed is one problem.
pub fn check(name: &str, cx: &App) -> Vec<Problem> {
    let theme_name: SharedString = name.to_string().into();
    let Some(config) = super::config(name, cx) else {
        return vec![Problem {
            theme: theme_name,
            what: "isn't installed".into(),
            ratio: 0.,
            needed: 0.,
        }];
    };
    let mut theme = Theme::default();
    theme.apply_config(&config);

    let mut problems = vec![];
    let mut want = |what: String, foreground: Hsla, background: Hsla, needed: f32| {
        let ratio = contrast(foreground, background);
        if ratio < needed {
            problems.push(Problem {
                theme: theme_name.clone(),
                what,
                ratio,
                needed,
            });
        }
    };

    for (place, background) in [
        ("pages", theme.background),
        // The window's own colour in an app drawn as panels on it, with a sidebar and a footer on it too.
        ("sidebars", theme.sidebar),
        ("selected rows", theme.list_active),
        ("popovers", theme.popover),
    ] {
        want(
            format!("text on {place}"),
            theme.foreground,
            background,
            TEXT,
        );
        want(
            format!("muted text on {place}"),
            theme.muted_foreground,
            background,
            TEXT,
        );
    }
    for (what, colour) in [
        ("links", theme.link),
        ("success", theme.success),
        ("warning", theme.warning),
        ("danger", theme.danger),
    ] {
        want(format!("{what} on pages"), colour, theme.background, TEXT);
    }
    want(
        "a primary button's text".into(),
        theme.primary_foreground,
        theme.primary,
        TEXT,
    );

    if let Some(highlight) = &config.highlight {
        let background = highlight.editor_background.unwrap_or(theme.background);
        let syntax = &highlight.syntax;
        for name in SYNTAX {
            let Some(style) = syntax.style(name) else {
                continue;
            };
            // A dotted name with no colour of its own uses its first part's, checked already.
            if let Some((first, _)) = name.split_once('.')
                && syntax.style(first) == Some(style)
            {
                continue;
            }
            let Some(colour) = style.color else {
                continue;
            };
            let needed = if name.starts_with("comment") {
                COMMENT
            } else {
                TEXT
            };
            want(format!("syntax `{name}`"), colour, background, needed);
        }
    }
    problems
}
