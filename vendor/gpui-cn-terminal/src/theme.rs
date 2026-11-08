//! TYPECASE: gpui-cn's theme tokens, as far as the terminal reads them, filled from gpui-kit's theme.

use gpui_kit::{App, Hsla, Pixels, SharedString, px};

/// What the terminal takes from the theme.
pub(crate) struct ThemeTokens {
    pub mono_font_family: SharedString,
    pub mono_font_size: Pixels,
    /// gpui-cn's `metrics.terminal_padding`.
    pub terminal_padding: Pixels,
    /// gpui-cn's `metrics.terminal_cursor_thickness`.
    pub terminal_cursor_thickness: Pixels,
    pub terminal_cursor_opacity: f32,
    /// The status pill's, gpui-cn's `tooltip`: gpui-kit's popover.
    pub tooltip: Hsla,
    pub tooltip_foreground: Hsla,
    pub radius_sm: Pixels,
    /// gpui-cn's `text_control.size`.
    pub text_control_size: Pixels,
}

pub(crate) trait ActiveTheme {
    fn theme(&self) -> ThemeTokens;
}

impl ActiveTheme for App {
    fn theme(&self) -> ThemeTokens {
        let theme = gpui_kit::component::ActiveTheme::theme(self);
        ThemeTokens {
            mono_font_family: theme.mono_font_family.clone(),
            mono_font_size: theme.mono_font_size,
            terminal_padding: px(2.),
            terminal_cursor_thickness: px(2.),
            terminal_cursor_opacity: 0.55,
            tooltip: theme.popover,
            tooltip_foreground: theme.popover_foreground,
            radius_sm: theme.radius,
            text_control_size: px(12.),
        }
    }
}
