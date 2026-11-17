//! The shell Phin Tech's apps share, as Red Pen draws it: rounded panels standing on the window's colour, with
//! what's around and between them on that colour too.
//!
//! Each part is a styled element the app goes on building, with its own children, ids, sizes and handlers. None
//! holds state or says anything in words of its own. The colours each derives from the theme are functions too
//! ([`window_colour`], [`active_outline`], [`recessed_colour`], [`chip_fill`], [`raised`]), so an app that draws
//! something of its own in the shell's terms reaches for the same ones. Typecase's skill folder has the design
//! language they make (`DESIGN.md`), for when and why to use each.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, Theme, TitleBar, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[cfg(test)]
mod tests;

/// The window's colour between the panels and round them, in rems: 6 points.
pub const GUTTER: f32 = 6. / 13.;

/// How far something floating over a panel is kept in from its edges, in rems: 12 points, twice the gutter, so it
/// reads as over the panel rather than a part of it.
pub const FLOAT_INSET: f32 = 12. / 13.;

/// The window's own colour, under the panels: the theme's sidebar colour, so a sidebar on it is the window itself
/// rather than another surface.
pub fn window_colour(theme: &Theme) -> Hsla {
    theme.sidebar
}

/// A panel's corners: a step softer than the theme's large radius, as the containers of rounded controls are, so the
/// two read as nested. Ten points in a theme with gpui-kit's own radii.
pub fn panel_radius(theme: &Theme) -> Pixels {
    theme.radius_lg * 1.25
}

/// The edge of the panel that has the keys: the theme's focus ring, a little quieter, so it marks where typing goes
/// without shouting over the content.
pub fn active_outline(theme: &Theme) -> Hsla {
    theme.ring.opacity(0.7)
}

/// A list inside a panel set a step back from it toward the window's colour, as the changed files are beside a diff.
pub fn recessed_colour(theme: &Theme) -> Hsla {
    theme.background.blend(window_colour(theme).opacity(0.45))
}

/// The line between a recessed list and the panel beside it: the theme's border, lighter, since the step in colour
/// already says where one ends.
pub fn hairline(theme: &Theme) -> Hsla {
    theme.border.opacity(0.6)
}

/// The chip of the one tab or choice showing: the accent softly filled on the panel, outlined more firmly.
pub fn chip_fill(theme: &Theme) -> Hsla {
    theme.background.blend(theme.primary.opacity(0.16))
}

/// A shade raised off the panel, for what the pointer is over: darker in light and lighter in dark, where a panel near
/// black, as Nightbrew Cove's is, leaves no darker shade to see.
pub fn raised(theme: &Theme) -> Hsla {
    let shade = if theme.is_dark() {
        white().opacity(0.08)
    } else {
        black().opacity(0.06)
    };
    theme.background.blend(shade)
}

/// The whole window: a column on [`window_colour`], to hold [`title_bar`], [`columns`] and maybe a [`Footer`].
pub fn window(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .size_full()
        .bg(window_colour(theme))
        .text_color(theme.foreground)
}

/// The title bar on the window's colour with no line under it, so the sidebar and the gutters run up into it.
pub fn title_bar(cx: &App) -> TitleBar {
    TitleBar::new().bg(window_colour(cx.theme())).border_b_0()
}

/// What's on the left edge of [`columns`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Lead {
    /// A sidebar on the window's colour, which is its own margin.
    Sidebar,
    /// A panel, which keeps the gutter from the window's edge as it does from the others.
    Panel,
}

/// The row of panels under the title bar, the gutter between them and round the edges but the top, where the title
/// bar's own height is margin enough. It's `relative`, for what floats over the panels.
pub fn columns(lead: Lead) -> Div {
    h_flex()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .pb(rems(GUTTER))
        .pr(rems(GUTTER))
        .gap(rems(GUTTER))
        .when(lead == Lead::Panel, |row| row.pl(rems(GUTTER)))
}

/// A panel: rounded on the window's colour, with a soft shadow so it stands off it rather than being cut into it, and
/// outlined in [`active_outline`] while it has the keys. The app gives it its width or `flex_1`.
pub fn panel(active: bool, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .min_w_0()
        .h_full()
        .rounded(panel_radius(theme))
        .overflow_hidden()
        .bg(theme.background)
        .shadow_sm()
        .border_1()
        .border_color(if active {
            active_outline(theme)
        } else {
            theme.border
        })
}

/// A list set back in a panel, on [`recessed_colour`], its [`hairline`] edge on whichever side meets the content
/// (`.border_r_1()` for a list on the left).
pub fn recessed(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .bg(recessed_colour(theme))
        .border_color(hairline(theme))
}

/// A place for something floating over a panel, such as a floating Agent panel: down its right side, [`FLOAT_INSET`]
/// from the edges. Put it in a `relative` parent, the panel or [`columns`].
pub fn floating() -> Div {
    div()
        .absolute()
        .top(rems(FLOAT_INSET))
        .right(rems(FLOAT_INSET))
        .bottom(rems(FLOAT_INSET))
        .flex()
}

/// A place in a panel's bottom-right corner, [`FLOAT_INSET`] in, for something small that stands for what isn't
/// shown, as the Agent panel's pill does.
pub fn corner() -> Div {
    div()
        .absolute()
        .bottom(rems(FLOAT_INSET))
        .right(rems(FLOAT_INSET))
}

/// A tab or one of a row of choices as a chip: the one `showing` in [`chip_fill`] and the accent, the rest only their
/// words until the pointer is over them, when they're [`raised`]. The app gives it an id, its words and its click.
pub fn chip(showing: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let (foreground, muted, accent) = (theme.foreground, theme.muted_foreground, theme.primary);
    let raised = raised(theme);
    h_flex()
        .flex_none()
        .gap_1()
        .px_2p5()
        .py_0p5()
        .rounded(theme.radius_lg)
        .border_1()
        .text_sm()
        .cursor_pointer()
        .map(|chip| {
            if showing {
                chip.bg(chip_fill(theme))
                    .border_color(accent.opacity(0.6))
                    .text_color(foreground)
                    .font_medium()
            } else {
                chip.border_color(transparent_black())
                    .text_color(muted)
                    .hover(move |chip| chip.bg(raised.opacity(0.6)).text_color(foreground))
            }
        })
}

/// How many of something there are, small and quiet beside a tab's name, as the files are beside Changes.
pub fn count(count: usize, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex_none()
        .px_1p5()
        .rounded_full()
        .bg(theme.muted)
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(count.to_string())
}

/// A word about the state of something that should stand out from the text round it, such as Merge conflicts or
/// Draft: a gpui-kit `Tag` in its kind's colour (`Tag::danger()`, `Tag::warning()`, `Tag::secondary()`), outlined, as
/// the filled ones leave the words the colour of the fill, and round. Give it an icon and the words.
pub fn badge(tag: Tag) -> Tag {
    tag.outline().rounded_full().flex_none().gap_1()
}

/// A label someone else coloured, such as a Forge's: neutral, with a dot of its colour, so a row of them doesn't
/// outshout the title beside them.
pub fn label_chip(name: impl Into<SharedString>, color: Hsla) -> Tag {
    Tag::secondary()
        .rounded_full()
        .flex_none()
        .gap_1()
        .child(div().flex_none().size(rems(0.5)).rounded_full().bg(color))
        .child(name.into())
}

/// A name from code in running text, as a branch or a path is: monospaced on the theme's muted colour, and cut short
/// rather than wrapped.
pub fn code_chip(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .min_w_0()
        .truncate()
        .px_1p5()
        .rounded_md()
        .bg(theme.muted)
        .font_family(theme.mono_font_family.clone())
        .text_xs()
        .child(text.into())
}

/// A row of a sidebar on the window's colour, such as a place to go: the one `shown` in the list's own selection
/// colour, the rest muted until the pointer is over them. The app gives it an id, its icon (in the accent while shown),
/// its words and maybe a count.
pub fn sidebar_row(shown: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let (foreground, hover) = (theme.foreground, theme.list_hover);
    h_flex()
        .flex_none()
        .justify_between()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_color(if shown {
            theme.foreground
        } else {
            theme.muted_foreground
        })
        .when(shown, |row| row.bg(theme.list_active))
        .hover(move |row| row.bg(hover).text_color(foreground))
}

/// What the app says about itself at the foot of its window or sidebar: a line each, small and muted, wrapping rather
/// than cut off, since a sidebar is narrow, with what went wrong after them in the danger colour.
#[derive(IntoElement, Default)]
#[must_use = "a footer does nothing until it's drawn"]
pub struct Footer {
    lines: Vec<SharedString>,
    errors: Vec<SharedString>,
    busy: bool,
}

impl Footer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A thing to say, in the order they're added.
    pub fn line(mut self, said: impl Into<SharedString>) -> Self {
        self.lines.push(said.into());
        self
    }

    /// Something that went wrong, under the lines.
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.errors.push(error.into());
        self
    }

    /// The first line is a wait, such as Refreshing…, so a spinner turns beside it while the words say how far.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Whether there's anything to show, for an app that leaves out an empty footer, line and all.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.errors.is_empty()
    }
}

impl RenderOnce for Footer {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let busy = self.busy;
        v_flex()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .children(self.lines.into_iter().enumerate().map(move |(at, said)| {
                h_flex()
                    .items_start()
                    .gap_1p5()
                    .when(busy && at == 0, |line| {
                        line.child(
                            div()
                                .flex_none()
                                .mt(rems(0.1))
                                .child(Spinner::new().xsmall()),
                        )
                    })
                    .child(div().flex_1().min_w_0().child(said))
            }))
            .children(
                self.errors
                    .into_iter()
                    .map(|error| div().text_color(theme.danger).child(error)),
            )
    }
}
