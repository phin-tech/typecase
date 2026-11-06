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

use gpui_kit::component::ThemeRegistry;
use typecase::theme::{self, Appearance, ThemeSettings};

fn contrast(a: Hsla, b: Hsla) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn settings(appearance: Appearance, light: &str, dark: &str) -> ThemeSettings {
    ThemeSettings {
        appearance,
        light: light.to_string().into(),
        dark: dark.to_string().into(),
    }
}

#[gpui_kit::test]
fn every_bundled_theme_is_offered_for_its_mode(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let names = |mode, cx: &gpui_kit::App| -> Vec<String> {
            theme::themes(mode, cx)
                .iter()
                .map(|name| name.to_string())
                .collect()
        };
        assert_eq!(
            names(ThemeMode::Light, cx),
            ["Typecase Light", "Gruvppuccin Light"]
        );
        assert_eq!(
            names(ThemeMode::Dark, cx),
            ["Typecase Dark", "Gruvppuccin Dark", "Nightbrew Cove"]
        );
    });
}

#[gpui_kit::test]
fn text_reads_at_four_and_a_half_to_one_in_every_bundled_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            for name in theme::themes(mode, cx) {
                theme::apply(settings(Appearance::Light, "", ""), cx);
                let chosen = if mode.is_dark() {
                    settings(Appearance::Dark, "", &name)
                } else {
                    settings(Appearance::Light, &name, "")
                };
                theme::apply(chosen, cx);
                let theme = cx.theme();
                assert_eq!(theme.theme_name(), &name);
                for background in [theme.background, theme.list_active, theme.popover] {
                    for foreground in [theme.foreground, theme.muted_foreground] {
                        let ratio = contrast(background, foreground);
                        assert!(ratio >= 4.5, "{name}: text contrast is {ratio:.2}:1");
                    }
                }
                for colour in [theme.link, theme.success, theme.warning, theme.danger] {
                    let ratio = contrast(theme.background, colour);
                    assert!(ratio >= 4.5, "{name}: status contrast is {ratio:.2}:1");
                }
                let ratio = contrast(theme.primary, theme.primary_foreground);
                assert!(
                    ratio >= 4.5,
                    "{name}: primary button contrast is {ratio:.2}:1"
                );
            }
        }
    });
}

#[gpui_kit::test]
fn each_mode_shows_its_own_theme_and_switching_mode_keeps_both(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        theme::apply(
            settings(Appearance::Light, "Gruvppuccin Light", "Nightbrew Cove"),
            cx,
        );
        assert_eq!(rgb(cx.theme().background), 0xf2e5bc);
        theme::set_appearance(Appearance::Dark, cx);
        assert!(cx.theme().is_dark());
        assert_eq!(rgb(cx.theme().background), 0x16181e);
        theme::set_theme(ThemeMode::Dark, "Gruvppuccin Dark", cx);
        assert_eq!(rgb(cx.theme().background), 0x181a1b);
        // Choosing for the mode that isn't shown waits until it is.
        theme::set_theme(ThemeMode::Light, "Typecase Light", cx);
        assert_eq!(rgb(cx.theme().background), 0x181a1b);
        theme::set_appearance(Appearance::Light, cx);
        assert_eq!(rgb(cx.theme().background), 0xf2e9d9);
        assert_eq!(
            theme::settings(cx),
            settings(Appearance::Light, "Typecase Light", "Gruvppuccin Dark")
        );
    });
}

#[gpui_kit::test]
fn system_follows_the_platforms_appearance(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        theme::init(cx);
        assert_eq!(theme::settings(cx).appearance, Appearance::Dark);
        theme::set_appearance(Appearance::System, cx);
        // The test platform is light.
        assert_eq!(cx.theme().mode, ThemeMode::Light);
    });
}

#[gpui_kit::test]
fn a_theme_that_isnt_installed_or_is_for_the_other_mode_falls_back_to_typecase(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        theme::apply(settings(Appearance::Dark, "Nope", "Gruvppuccin Light"), cx);
        assert_eq!(cx.theme().theme_name().as_ref(), "Typecase Dark");
        theme::set_appearance(Appearance::Light, cx);
        assert_eq!(cx.theme().theme_name().as_ref(), "Typecase Light");
    });
}

#[gpui_kit::test]
fn appearances_save_by_name(cx: &mut TestAppContext) {
    let _ = cx;
    for appearance in Appearance::ALL {
        assert_eq!(Appearance::from_name(appearance.name()), Some(appearance));
    }
    assert_eq!(Appearance::from_name("sepia"), None);
}

#[gpui_kit::test]
fn the_apps_refinements_reach_every_theme_it_switches_to(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init_with(cx, |theme| theme.mono_font_family = Some("App Mono".into()));
    });
    for name in ["Gruvppuccin Dark", "Nightbrew Cove"] {
        cx.update(|cx| {
            theme::apply(settings(Appearance::Dark, "Typecase Light", name), cx);
            assert_eq!(cx.theme().mono_font_family.as_ref(), "App Mono", "{name}");
        });
    }
}

#[gpui_kit::test]
fn a_theme_the_app_loads_is_offered_and_keeps_its_refinements(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init_with(cx, |theme| theme.colors.link = Some("#010203".into()));
        theme::apply(
            settings(Appearance::Dark, "Typecase Light", "Typecase Dark"),
            cx,
        );
        assert_eq!(rgb(cx.theme().link), 0x010203);
        ThemeRegistry::global_mut(cx)
            .load_themes_from_str(
                r##"{"name": "Mine", "themes": [{"name": "Mine Dark", "mode": "dark",
                    "colors": {"background": "#000000"}}]}"##,
            )
            .unwrap();
    });
    cx.update(|cx| {
        assert!(
            theme::themes(ThemeMode::Dark, cx)
                .iter()
                .any(|name| name == "Mine Dark")
        );
        // Loading a theme doesn't put the shown one back without the app's refinements.
        assert_eq!(rgb(cx.theme().link), 0x010203);
        theme::set_theme(ThemeMode::Dark, "Mine Dark", cx);
        assert_eq!(rgb(cx.theme().background), 0x000000);
        assert_eq!(rgb(cx.theme().link), 0x010203);
    });
}

#[gpui_kit::test]
fn clicking_a_swatch_in_the_picker_chooses_it(cx: &mut TestAppContext) {
    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Render, Styled as _,
    };

    struct Settings;
    impl Render for Settings {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui_kit::div()
                .w(gpui_kit::px(800.))
                .child(theme::ThemePicker::new("themes"))
        }
    }

    let heard = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        theme::set_appearance(Appearance::Dark, cx);
        let heard = heard.clone();
        theme::on_change(cx, move |settings, _| {
            heard.borrow_mut().push(settings.dark.to_string())
        });
    });
    let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
        let view = cx.new(|_| Settings);
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let swatch = cx
        .debug_bounds("theme-swatch-Nightbrew Cove")
        .expect("the picker shows Nightbrew Cove");
    cx.simulate_click(swatch.center(), Modifiers::none());
    cx.update(|_, cx| {
        assert_eq!(theme::settings(cx).dark.as_ref(), "Nightbrew Cove");
        assert_eq!(rgb(cx.theme().background), 0x16181e);
    });
    assert_eq!(*heard.borrow(), ["Nightbrew Cove"]);
}

#[gpui_kit::test]
fn the_appearance_switch_draws_with_and_without_its_labels(cx: &mut TestAppContext) {
    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, IntoElement, ParentElement as _, Render};

    struct Toolbar;
    impl Render for Toolbar {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui_kit::div()
                .child(theme::AppearanceSwitch::new("labelled"))
                .child(theme::AppearanceSwitch::new("icons").icons_only())
        }
    }

    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
        let view = cx.new(|_| Toolbar);
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
}
