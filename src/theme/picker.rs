//! Controls for choosing the appearance and themes. They read and change the global
//! [`ThemeSettings`](super::ThemeSettings), so they hold no settings of their own: render them where
//! they're wanted, and hear about changes with [`on_change`](super::on_change). The only thing they
//! keep is which swatch has the keyboard, in the window.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, ThemeConfig, ThemeMode,
    button::{Button, ButtonGroup},
    h_flex, try_parse_color, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Appearance, families, preview, previewing, set_appearance, set_family, set_theme, settings,
    themes,
};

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

/// A small card painted in a theme's own colours, with its name under it. Clicking it, or Return
/// or Space while it has the keyboard, chooses the theme for its mode; hovering it shows the theme
/// everywhere until the pointer leaves. It takes the keyboard with Tab, and shows a ring while it
/// has it.
#[derive(IntoElement)]
pub struct ThemeSwatch {
    name: SharedString,
    selected: bool,
    focus: Option<FocusHandle>,
}

impl ThemeSwatch {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            selected: false,
            focus: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The handle it takes the keyboard with, for a view that moves the keyboard between swatches
    /// itself. Without one, it keeps its own in the window, by its theme's name.
    pub fn focus_handle(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }
}

/// A focus handle kept in the window under `key`, which Tab stops at.
fn kept_focus(key: String, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(ElementId::Name(key.into()), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone()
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let selector = format!("theme-swatch-{}", self.name);
        let focus = self
            .focus
            .unwrap_or_else(|| kept_focus(format!("{selector}-focus"), window, cx));
        let focused = focus.is_focused(window);
        let shown = cx.theme().clone();
        let config: Option<Rc<ThemeConfig>> = super::config(&self.name, cx);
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
        let outline = if self.selected {
            shown.ring
        } else {
            shown.border
        };

        let clicked = self.name.clone();
        let pressed = self.name.clone();
        let hovered = self.name.clone();
        v_flex()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(move || selector)
            .track_focus(&focus)
            .gap_1()
            .w(px(140.))
            .cursor_pointer()
            .on_click(move |_, _, cx| set_theme(mode, clicked.clone(), cx))
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    set_theme(mode, pressed.clone(), cx);
                    cx.stop_propagation();
                }
            })
            .on_hover(move |inside, _, cx| {
                if *inside {
                    preview(Some(hovered.clone()), cx);
                } else if previewing(cx).as_ref() == Some(&hovered) {
                    preview(None, cx);
                }
            })
            .child(
                // The focus ring, a step outside the card so it isn't mistaken for the chosen one's.
                div()
                    .p(px(2.))
                    .rounded(shown.radius_lg + px(4.))
                    .border_2()
                    .border_color(if focused {
                        shown.ring
                    } else {
                        shown.transparent
                    })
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
                    ),
            )
            .child(
                div()
                    .px(px(4.))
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

/// The appearance, a button for each family to choose it for both modes at once, then a row of
/// swatches for each mode's theme: a settings section on its own. The arrow keys move between the
/// swatches, and Return or Space chooses one.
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

/// Where an arrow key takes the keyboard from `(row, column)` in `grid`, if anywhere.
fn step(
    grid: &[Vec<FocusHandle>],
    (row, column): (usize, usize),
    key: &str,
) -> Option<(usize, usize)> {
    let (row, column) = match key {
        "left" => (row, column.checked_sub(1)?),
        "right" => (row, column + 1),
        "up" => (row.checked_sub(1)?, column),
        "down" => (row + 1, column),
        _ => return None,
    };
    let len = grid.get(row)?.len();
    if len == 0 || (key == "right" && column >= len) {
        return None;
    }
    Some((row, column.min(len - 1)))
}

impl RenderOnce for ThemePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let chosen = settings(cx);
        let modes = [ThemeMode::Light, ThemeMode::Dark];
        let names = modes.map(|mode| themes(mode, cx));
        let grid: Rc<Vec<Vec<FocusHandle>>> = Rc::new(
            names
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|name| kept_focus(format!("{}-{name}", self.id), window, cx))
                        .collect()
                })
                .collect(),
        );
        let row = |ix: usize| {
            let mode = modes[ix];
            h_flex().flex_wrap().gap_2().children(
                names[ix]
                    .iter()
                    .zip(&grid[ix])
                    .map(|(name, focus)| {
                        ThemeSwatch::new(name.clone())
                            .selected(name == chosen.theme(mode))
                            .focus_handle(focus.clone())
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let (light, dark) = (row(0), row(1));
        let pairs: Vec<_> = families(cx)
            .into_iter()
            .filter(|family| family.is_pair())
            .collect();

        v_flex()
            .id(self.id.clone())
            .gap_4()
            .child(
                v_flex()
                    .gap_2()
                    .child(heading("Appearance", cx))
                    .child(AppearanceSwitch::new((self.id.clone(), "appearance"))),
            )
            .when(!pairs.is_empty(), |this| {
                this.child(
                    v_flex().gap_2().child(heading("Both modes", cx)).child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .children(pairs.into_iter().map(|family| {
                                let selector = format!("theme-family-{}", family.name);
                                let name = family.name.clone();
                                div().debug_selector(move || selector.clone()).child(
                                    Button::new(ElementId::Name(
                                        format!("{}-family-{}", self.id, family.name).into(),
                                    ))
                                    .small()
                                    .outline()
                                    .label(family.name.clone())
                                    .selected(family.is_chosen(&chosen))
                                    .on_click(
                                        move |_, _, cx| {
                                            set_family(&name, cx);
                                        },
                                    ),
                                )
                            })),
                    ),
                )
            })
            .child(
                v_flex()
                    .gap_4()
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let Some(at) = grid.iter().enumerate().find_map(|(row, handles)| {
                            let column = handles.iter().position(|h| h.is_focused(window))?;
                            Some((row, column))
                        }) else {
                            return;
                        };
                        if let Some((row, column)) = step(&grid, at, &event.keystroke.key) {
                            grid[row][column].focus(window, cx);
                            cx.stop_propagation();
                        }
                    })
                    .child(
                        v_flex()
                            .gap_2()
                            .child(heading("Light theme", cx))
                            .child(light),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(heading("Dark theme", cx))
                            .child(dark),
                    ),
            )
    }
}
