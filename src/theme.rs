//! The shared light and dark palette for Phin Tech's GPUI apps.

use gpui_kit::{
    App,
    component::{Theme, ThemeRegistry},
};

const THEMES: &str = include_str!("../assets/theme.json");

/// Installs both themes after `gpui_kit::init`, keeping the current appearance.
/// Apps remain responsible for choosing an appearance and scaling their text.
pub fn init(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    registry
        .load_themes_from_str(THEMES)
        .expect("the bundled themes are valid");
    let themes = registry.themes();
    let (light, dark) = (
        themes["Typecase Light"].clone(),
        themes["Typecase Dark"].clone(),
    );
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    // Registering the defaults does not apply their colours to the current mode.
    let mode = Theme::global(cx).mode;
    Theme::change(mode, None, cx);
}
