//! Controls for choosing the appearance and themes. They read and change the global
//! [`ThemeSettings`](super::ThemeSettings), so they hold no state: render them where they're wanted,
//! and hear about changes with [`on_change`](super::on_change).

use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, ThemeConfig, ThemeMode,
    button::{Button, ButtonGroup},
    h_flex, try_parse_color, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Appearance, set_appearance, set_theme, settings, themes};

/// Lucide's sun, moon and monitor (ISC; see `assets/icons/LICENSE-LUCIDE`), carried here so an app
/// needn't add them to its own assets.
const SUN: &[u8] = include_bytes!("../../assets/icons/sun.svg");
const MOON: &[u8] = include_bytes!("../../assets/icons/moon.svg");
const MONITOR: &[u8] = include_bytes!("../../assets/icons/monitor.svg");

impl Appearance {
    /// A sun, a moon, or a monitor for the system's.
    pub fn icon(self) -> Icon {
        Icon::default().data(match self {
            Appearance::Light => SUN,
            Appearance::Dark => MOON,
            Appearance::System => MONITOR,
        })
    }
}

/// Light, Dark and System, as one segmented control: each a sun, moon or monitor with its name, or
/// the icon alone, with the name as its tooltip, after [`AppearanceSwitch::icons_only`].
#[derive(IntoElement)]
pub struct AppearanceSwitch {
    id: ElementId,
    icons_only: bool,
}

impl AppearanceSwitch {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            icons_only: false,
        }
    }

    /// Just the icons, for a toolbar.
    pub fn icons_only(mut self) -> Self {
        self.icons_only = true;
        self
    }
}

impl RenderOnce for AppearanceSwitch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let current = settings(cx).appearance;
        ButtonGroup::new(self.id)
            .small()
            .outline()
            .children(Appearance::ALL.map(|appearance| {
                let button = Button::new(appearance.name())
                    .icon(appearance.icon())
                    .selected(appearance == current);
                if self.icons_only {
                    button.tooltip(appearance.label())
                } else {
                    button.label(appearance.label())
                }
            }))
            .on_click(|clicked: &Vec<usize>, _, cx| {
                if let Some(&ix) = clicked.first() {
                    set_appearance(Appearance::ALL[ix], cx);
                }
            })
    }
}

/// A small card painted in a theme's own colours, with its name under it. Clicking it chooses the
/// theme for its mode.
#[derive(IntoElement)]
pub struct ThemeSwatch {
    name: SharedString,
    selected: bool,
}

impl ThemeSwatch {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            selected: false,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

/// A colour from a theme file, or `fallback` when the file doesn't give one.
fn color(value: &Option<SharedString>, fallback: Hsla) -> Hsla {
    value
        .as_ref()
        .and_then(|value| try_parse_color(value).ok())
        .unwrap_or(fallback)
}

fn dot(color: Hsla) -> Div {
    div().size(px(10.)).rounded_full().bg(color)
}

impl RenderOnce for ThemeSwatch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = cx.theme().clone();
        let config: Option<std::rc::Rc<ThemeConfig>> = super::config(&self.name, cx);
        let mode = config.as_ref().map_or(ThemeMode::Light, |theme| theme.mode);
        let colors = config.as_ref().map(|theme| &theme.colors);
        let pick = |field: fn(&gpui_kit::component::ThemeConfigColors) -> &Option<SharedString>,
                    fallback: Hsla| {
            colors.map_or(fallback, |colors| color(field(colors), fallback))
        };
        let background = pick(|c| &c.background, shown.background);
        let foreground = pick(|c| &c.foreground, shown.foreground);
        let muted = pick(|c| &c.muted_foreground, shown.muted_foreground);
        let border = pick(|c| &c.border, shown.border);
        let accents = [
            pick(|c| &c.primary, shown.primary),
            pick(|c| &c.success, shown.success),
            pick(|c| &c.warning, shown.warning),
            pick(|c| &c.danger, shown.danger),
            pick(|c| &c.link, shown.link),
        ];
        let name = self.name.clone();
        let outline = if self.selected {
            shown.ring
        } else {
            shown.border
        };

        let selector = format!("theme-swatch-{}", self.name);
        v_flex()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(move || selector)
            .gap_1()
            .w(px(132.))
            .cursor_pointer()
            .on_click(move |_, _, cx| set_theme(mode, name.clone(), cx))
            .child(
                v_flex()
                    .p_2()
                    .gap_2()
                    .h(px(72.))
                    .justify_between()
                    .rounded(shown.radius_lg)
                    .bg(background)
                    .border_2()
                    .border_color(outline)
                    .child(
                        h_flex()
                            .gap_1()
                            .items_baseline()
                            .child(div().text_color(foreground).text_lg().child("Aa"))
                            .child(div().text_color(muted).text_xs().child("text")),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .children(accents.map(dot))
                            .child(div().flex_1().h(px(1.)).bg(border)),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if self.selected {
                        shown.foreground
                    } else {
                        shown.muted_foreground
                    })
                    .when(self.selected, |this| this.font_weight(FontWeight::SEMIBOLD))
                    .child(self.name),
            )
    }
}

/// The appearance, then a row of swatches for each mode's theme: a settings section on its own.
#[derive(IntoElement)]
pub struct ThemePicker {
    id: ElementId,
}

impl ThemePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into() }
    }
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .child(text)
}

impl RenderOnce for ThemePicker {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let chosen = settings(cx);
        let row = |mode: ThemeMode, cx: &App| {
            h_flex().flex_wrap().gap_3().children(
                themes(mode, cx)
                    .into_iter()
                    .map(|name| {
                        let selected = &name == chosen.theme(mode);
                        ThemeSwatch::new(name).selected(selected)
                    })
                    .collect::<Vec<_>>(),
            )
        };
        v_flex()
            .id(self.id.clone())
            .gap_4()
            .child(
                v_flex()
                    .gap_2()
                    .child(heading("Appearance", cx))
                    .child(AppearanceSwitch::new((self.id.clone(), "appearance"))),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(heading("Light theme", cx))
                    .child(row(ThemeMode::Light, cx)),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(heading("Dark theme", cx))
                    .child(row(ThemeMode::Dark, cx)),
            )
    }
}
