use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{Hsla, Rgba, TestAppContext};

fn rgb(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u32;
    (channel(color.r) << 16) | (channel(color.g) << 8) | channel(color.b)
}

fn luminance(color: Hsla) -> f64 {
    let color = rgb(color);
    let channel = |shift: u32| {
        let value = f64::from((color >> shift) & 0xff) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

#[gpui_kit::test]
fn both_appearances_use_the_shared_archive_palette(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        typecase::theme::init(cx);
        for (mode, expected) in [
            (
                ThemeMode::Light,
                [
                    0xf2e9d9, 0x302722, 0x6b6460, 0x96501c, 0xeee5ef, 0x6e5a85, 0x476c65, 0xa63d2a,
                ],
            ),
            (
                ThemeMode::Dark,
                [
                    0x242225, 0xf2e4c8, 0xaaa2aa, 0xe4a136, 0x303244, 0xa08cb3, 0x99b5a0, 0xe07a5f,
                ],
            ),
        ] {
            Theme::change(mode, None, cx);
            let theme = cx.theme();
            assert_eq!(
                [
                    theme.background,
                    theme.foreground,
                    theme.muted_foreground,
                    theme.primary,
                    theme.list_active,
                    theme.list_active_border,
                    theme.success,
                    theme.danger,
                ]
                .map(rgb),
                expected,
                "{mode:?}",
            );
        }
    });
}

#[gpui_kit::test]
fn installing_the_theme_keeps_and_applies_the_current_appearance(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        for (mode, expected) in [(ThemeMode::Dark, 0x242225), (ThemeMode::Light, 0xf2e9d9)] {
            Theme::change(mode, None, cx);
            typecase::theme::init(cx);
            assert_eq!(cx.theme().mode, mode);
            assert_eq!(rgb(cx.theme().background), expected);
        }
    });
}

#[gpui_kit::test]
fn text_reads_at_four_and_a_half_to_one_on_pages_and_selected_rows(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        typecase::theme::init(cx);
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            Theme::change(mode, None, cx);
            let theme = cx.theme();
            for background in [theme.background, theme.list_active] {
                for foreground in [theme.foreground, theme.muted_foreground] {
                    let a = luminance(background);
                    let b = luminance(foreground);
                    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    assert!(ratio >= 4.5, "{mode:?}: text contrast is {ratio:.2}:1");
                }
            }
        }
    });
}

#[gpui_kit::test]
fn an_app_can_add_its_own_fonts_to_each_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        typecase::theme::init_with(cx, |theme| {
            theme.mono_font_family = Some(
                if theme.mode.is_dark() {
                    "Dark Mono"
                } else {
                    "Light Mono"
                }
                .into(),
            );
        });
        for (mode, font) in [
            (ThemeMode::Dark, "Dark Mono"),
            (ThemeMode::Light, "Light Mono"),
        ] {
            Theme::change(mode, None, cx);
            assert_eq!(cx.theme().mono_font_family.as_ref(), font);
            assert_eq!(
                rgb(cx.theme().list_active),
                if mode.is_dark() { 0x303244 } else { 0xeee5ef }
            );
        }
    });
}

#[gpui_kit::test]
fn links_are_the_palettes_green_not_the_accent(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        typecase::theme::init(cx);
        for (mode, expected) in [(ThemeMode::Light, 0x476c65), (ThemeMode::Dark, 0x99b5a0)] {
            Theme::change(mode, None, cx);
            assert_eq!(rgb(cx.theme().link), expected, "{mode:?}");
        }
    });
}
