//! The shared light and dark palette for Phin Tech's GPUI apps.

use gpui_kit::{
    App,
    component::{Theme, ThemeConfig, ThemeRegistry},
};

const THEMES: &str = include_str!("../assets/theme.json");

/// Installs both themes after `gpui_kit::init`, keeping the current appearance.
/// Apps remain responsible for choosing an appearance and scaling their text.
pub fn init(cx: &mut App) {
    init_with(cx, |_| {});
}

/// Installs both themes as [`init`] does, letting the app add to each first: its fonts, say, or the
/// colours its syntax highlighting uses. `refine` sees each theme once, and can tell them apart by `mode`.
pub fn init_with(cx: &mut App, refine: impl Fn(&mut ThemeConfig)) {
    let registry = ThemeRegistry::global_mut(cx);
    registry
        .load_themes_from_str(THEMES)
        .expect("the bundled themes are valid");
    let themes = registry.themes();
    let refined = |name: &str| {
        let mut theme = (*themes[name]).clone();
        refine(&mut theme);
        std::rc::Rc::new(theme)
    };
    let (light, dark) = (refined("Typecase Light"), refined("Typecase Dark"));
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    // Registering the defaults does not apply their colours to the current mode.
    let mode = Theme::global(cx).mode;
    Theme::change(mode, None, cx);
}
