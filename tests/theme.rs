use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{Hsla, Rgba, TestAppContext};

fn rgb(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u32;
    (channel(color.r) << 16) | (channel(color.g) << 8) | channel(color.b)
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
                    let ratio = theme::contrast(background, foreground);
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

/// Every installed theme apart from gpui-kit's own.
fn every_theme(cx: &gpui_kit::App) -> Vec<gpui_kit::SharedString> {
    [ThemeMode::Light, ThemeMode::Dark]
        .into_iter()
        .flat_map(|mode| theme::themes(mode, cx))
        .collect()
}

#[gpui_kit::test]
fn text_and_code_read_well_in_every_bundled_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let names = every_theme(cx);
        assert_eq!(names.len(), 5);
        for name in names {
            let problems: Vec<String> = theme::check(&name, cx)
                .iter()
                .map(ToString::to_string)
                .collect();
            assert!(problems.is_empty(), "{problems:#?}");
        }
    });
}

#[gpui_kit::test]
fn contrast_runs_from_one_to_twenty_one(cx: &mut TestAppContext) {
    let _ = cx;
    let black = gpui_kit::black();
    let white = gpui_kit::white();
    assert!((theme::contrast(black, white) - 21.).abs() < 0.01);
    assert!((theme::contrast(white, black) - 21.).abs() < 0.01);
    assert!((theme::contrast(white, white) - 1.).abs() < 0.01);
}

#[gpui_kit::test]
fn check_finds_what_an_app_made_hard_to_read(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init_with(cx, |theme| {
            if theme.name.as_ref() == "Typecase Light" {
                theme.colors.muted_foreground = Some("#E7DDCE".into());
                if let Some(highlight) = theme.highlight.as_mut() {
                    highlight.syntax = serde_json::from_str(
                        r##"{"keyword": {"color": "#F2E9D9"}, "comment": {"color": "#8A827C"}}"##,
                    )
                    .unwrap();
                }
            }
        });
        let problems = theme::check("Typecase Light", cx);
        let what: Vec<&str> = problems
            .iter()
            .map(|problem| problem.what.as_str())
            .collect();
        assert!(what.contains(&"muted text on pages"), "{what:?}");
        assert!(what.contains(&"syntax `keyword`"), "{what:?}");
        // Comments only want 3:1; this one is about 3.4:1.
        assert!(!what.contains(&"syntax `comment`"), "{what:?}");
        let keyword = problems
            .iter()
            .find(|problem| problem.what == "syntax `keyword`")
            .unwrap();
        assert_eq!(keyword.theme.as_ref(), "Typecase Light");
        assert!(keyword.ratio < 1.01);
        assert_eq!(keyword.needed, 4.5);
        assert!(
            keyword
                .to_string()
                .starts_with("Typecase Light: syntax `keyword` is 1.00:1")
        );
        assert!(theme::check("Typecase Dark", cx).is_empty());
        assert_eq!(theme::check("Nope", cx).len(), 1);
    });
}

/// The colour the shown theme gives a kind of code.
fn syntax(name: &str, cx: &gpui_kit::App) -> Option<u32> {
    cx.theme()
        .highlight_theme
        .style
        .syntax
        .style(name)
        .and_then(|style| style.color)
        .map(rgb)
}

#[gpui_kit::test]
fn each_theme_brings_its_own_syntax_colours(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        for (light, dark, keyword, string, background) in [
            // Typecase's are Microfiche's.
            (
                "Typecase Light",
                "Typecase Dark",
                0x6e5a85,
                0x476c65,
                0xf2e9d9,
            ),
            (
                "Gruvppuccin Light",
                "Typecase Dark",
                0x8f3f71,
                0x5b570a,
                0xf2e5bc,
            ),
        ] {
            theme::apply(settings(Appearance::Light, light, dark), cx);
            assert_eq!(syntax("keyword", cx), Some(keyword), "{light}");
            assert_eq!(syntax("string", cx), Some(string), "{light}");
            let editor = cx.theme().highlight_theme.style.editor_background;
            assert_eq!(editor.map(rgb), Some(background), "{light}");
        }
        for (dark, keyword, comment) in [
            ("Typecase Dark", 0xa08cb3, 0xaaa2aa),
            ("Gruvppuccin Dark", 0xc28fd6, 0x6e655a),
            ("Nightbrew Cove", 0xff7ab6, 0x6b7385),
        ] {
            theme::apply(settings(Appearance::Dark, "Typecase Light", dark), cx);
            assert_eq!(syntax("keyword", cx), Some(keyword), "{dark}");
            assert_eq!(syntax("comment", cx), Some(comment), "{dark}");
            // A doc comment is a comment.
            assert_eq!(syntax("comment.doc", cx), Some(comment), "{dark}");
        }
        assert_eq!(syntax("function", cx), Some(0x6cb6ff));
        assert_eq!(syntax("variable.special", cx), Some(0xf5e29a));
    });
}

#[gpui_kit::test]
fn an_apps_own_syntax_colours_still_win(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init_with(cx, |theme| {
            theme.highlight = Some(
                serde_json::from_str(
                    r##"{"editor.background": "#101010",
                        "syntax": {"keyword": {"color": "#010203"}}}"##,
                )
                .unwrap(),
            );
        });
        for name in ["Typecase Dark", "Gruvppuccin Dark", "Nightbrew Cove"] {
            theme::apply(settings(Appearance::Dark, "Typecase Light", name), cx);
            assert_eq!(syntax("keyword", cx), Some(0x010203), "{name}");
            assert_eq!(syntax("string", cx), None, "{name}");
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

#[gpui_kit::test]
fn a_later_change_to_the_registry_keeps_the_apps_refinements(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init_with(cx, |theme| theme.colors.link = Some("#010203".into()));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        ThemeRegistry::global_mut(cx)
            .load_themes_from_str(
                r##"{"name": "Mine", "themes": [{"name": "Mine Light", "mode": "light",
                    "colors": {"background": "#ffffff"}}]}"##,
            )
            .unwrap();
    });
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(rgb(cx.theme().link), 0x010203));
}

/// What the on_change listeners have heard, by the dark theme chosen.
fn listen(cx: &mut gpui_kit::App) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
    let heard = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
    let hearing = heard.clone();
    theme::on_change(cx, move |settings, _| {
        hearing.borrow_mut().push(settings.dark.to_string())
    });
    heard
}

#[gpui_kit::test]
fn a_preview_shows_a_theme_without_choosing_it(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        theme::set_appearance(Appearance::Dark, cx);
        let heard = listen(cx);
        theme::preview(Some("Nightbrew Cove".into()), cx);
        assert_eq!(rgb(cx.theme().background), 0x16181e);
        assert_eq!(theme::previewing(cx).as_deref(), Some("Nightbrew Cove"));
        // A light theme is previewed in light, though the app is dark.
        theme::preview(Some("Gruvppuccin Light".into()), cx);
        assert_eq!(cx.theme().mode, ThemeMode::Light);
        assert_eq!(rgb(cx.theme().background), 0xf2e5bc);
        theme::preview(None, cx);
        assert_eq!(cx.theme().mode, ThemeMode::Dark);
        assert_eq!(rgb(cx.theme().background), 0x242225);
        assert_eq!(theme::settings(cx).dark.as_ref(), "Typecase Dark");
        assert!(heard.borrow().is_empty());
    });
}

/// A window showing the picker, after `setup`.
fn picker(
    cx: &mut TestAppContext,
    setup: impl FnOnce(&mut gpui_kit::App),
) -> &mut gpui_kit::VisualTestContext {
    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    };

    struct Settings;
    impl Render for Settings {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui_kit::div()
                .w(gpui_kit::px(800.))
                .child(theme::ThemePicker::new("themes"))
        }
    }

    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        setup(cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
        let view = cx.new(|_| Settings);
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    cx
}

#[gpui_kit::test]
fn hovering_a_swatch_previews_it_and_leaving_puts_the_choice_back(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, point, px};

    let mut heard = None;
    let cx = picker(cx, |cx| {
        theme::set_appearance(Appearance::Dark, cx);
        heard = Some(listen(cx));
    });
    let heard = heard.unwrap();
    let swatch = |selector: &'static str, cx: &mut gpui_kit::VisualTestContext| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("the picker shows {selector}"))
            .center()
    };
    let nightbrew = swatch("theme-swatch-Nightbrew Cove", cx);
    cx.simulate_mouse_move(nightbrew, None, Modifiers::none());
    cx.update(|_, cx| assert_eq!(rgb(cx.theme().background), 0x16181e));
    let gruvppuccin = swatch("theme-swatch-Gruvppuccin Light", cx);
    cx.simulate_mouse_move(gruvppuccin, None, Modifiers::none());
    cx.update(|_, cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Light);
        assert_eq!(rgb(cx.theme().background), 0xf2e5bc);
    });
    cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::none());
    cx.update(|_, cx| {
        assert_eq!(theme::previewing(cx), None);
        assert_eq!(cx.theme().mode, ThemeMode::Dark);
        assert_eq!(rgb(cx.theme().background), 0x242225);
        assert_eq!(theme::settings(cx).light.as_ref(), "Typecase Light");
    });
    assert!(heard.borrow().is_empty());
}

#[gpui_kit::test]
fn the_keyboard_moves_between_swatches_and_chooses_one(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, point, px};

    let cx = picker(cx, |cx| theme::set_appearance(Appearance::Dark, cx));
    // A click gives the swatch the keyboard; the pointer then goes elsewhere, so nothing's previewed.
    let start = cx
        .debug_bounds("theme-swatch-Typecase Dark")
        .expect("the picker shows Typecase Dark")
        .center();
    cx.simulate_click(start, Modifiers::none());
    cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::none());
    cx.simulate_keystrokes("right enter");
    cx.update(|_, cx| assert_eq!(theme::settings(cx).dark.as_ref(), "Gruvppuccin Dark"));
    cx.simulate_keystrokes("right right space");
    cx.update(|_, cx| {
        // Right stops at the end of the row.
        assert_eq!(theme::settings(cx).dark.as_ref(), "Nightbrew Cove");
        assert_eq!(rgb(cx.theme().background), 0x16181e);
    });
    // Up goes to the light row, as near the same place as it has.
    cx.simulate_keystrokes("up enter");
    cx.update(|_, cx| assert_eq!(theme::settings(cx).light.as_ref(), "Gruvppuccin Light"));
    cx.simulate_keystrokes("left enter down enter");
    cx.update(|_, cx| {
        assert_eq!(theme::settings(cx).light.as_ref(), "Typecase Light");
        assert_eq!(theme::settings(cx).dark.as_ref(), "Typecase Dark");
    });
}

#[gpui_kit::test]
fn a_swatch_on_its_own_takes_the_keyboard(cx: &mut TestAppContext) {
    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Render};

    struct Toolbar;
    impl Render for Toolbar {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui_kit::div()
                .child(theme::ThemeSwatch::new("Typecase Dark"))
                .child(theme::ThemeSwatch::new("Nightbrew Cove"))
        }
    }

    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        theme::set_appearance(Appearance::Dark, cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
        let view = cx.new(|_| Toolbar);
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let first = cx.debug_bounds("theme-swatch-Typecase Dark").unwrap();
    cx.simulate_click(first.center(), Modifiers::none());
    cx.simulate_keystrokes("tab enter");
    cx.update(|_, cx| assert_eq!(theme::settings(cx).dark.as_ref(), "Nightbrew Cove"));
}

#[gpui_kit::test]
fn themes_come_in_families(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let families = theme::families(cx);
        let summary: Vec<(&str, Option<&str>, Option<&str>)> = families
            .iter()
            .map(|family| {
                (
                    family.name.as_ref(),
                    family.light.as_deref(),
                    family.dark.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Typecase", Some("Typecase Light"), Some("Typecase Dark")),
                (
                    "Gruvppuccin",
                    Some("Gruvppuccin Light"),
                    Some("Gruvppuccin Dark")
                ),
                ("Nightbrew Cove", None, Some("Nightbrew Cove")),
            ]
        );
        assert!(families[0].is_pair() && !families[2].is_pair());
        assert_eq!(theme::family_of("Solarized Dark"), "Solarized");

        let heard = listen(cx);
        assert!(theme::set_family("Gruvppuccin", cx));
        assert_eq!(
            theme::settings(cx),
            settings(
                theme::settings(cx).appearance,
                "Gruvppuccin Light",
                "Gruvppuccin Dark"
            )
        );
        assert!(families[1].is_chosen(&theme::settings(cx)));
        // A family with one mode changes that mode alone.
        assert!(theme::set_family("Nightbrew Cove", cx));
        assert_eq!(theme::settings(cx).light.as_ref(), "Gruvppuccin Light");
        assert_eq!(theme::settings(cx).dark.as_ref(), "Nightbrew Cove");
        assert!(!theme::set_family("Nope", cx));
        // One change each, heard once.
        assert_eq!(*heard.borrow(), ["Gruvppuccin Dark", "Nightbrew Cove"]);
    });
}

#[gpui_kit::test]
fn the_picker_chooses_a_family_for_both_modes_in_one_click(cx: &mut TestAppContext) {
    use gpui_kit::Modifiers;

    let cx = picker(cx, |cx| {
        theme::apply(
            settings(Appearance::Dark, "Typecase Light", "Nightbrew Cove"),
            cx,
        )
    });
    // Only families with both modes are offered.
    assert!(cx.debug_bounds("theme-family-Nightbrew Cove").is_none());
    let button = cx
        .debug_bounds("theme-family-Gruvppuccin")
        .expect("the picker offers Gruvppuccin for both");
    cx.simulate_click(button.center(), Modifiers::none());
    cx.update(|_, cx| {
        assert_eq!(
            theme::settings(cx),
            settings(Appearance::Dark, "Gruvppuccin Light", "Gruvppuccin Dark")
        );
    });
}

#[gpui_kit::test]
fn themes_in_a_folder_are_offered_and_reload_when_changed(cx: &mut TestAppContext) {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("typecase-theme-folder");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let write = |background: &str| {
        std::fs::write(
            folder.join("folder.json"),
            format!(
                r##"{{"name": "Folder", "themes": [{{"name": "Folder Dark", "mode": "dark",
                    "colors": {{"background": "{background}"}}}}]}}"##
            ),
        )
        .unwrap();
    };
    write("#000000");
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init_with(cx, |theme| theme.colors.link = Some("#010203".into()));
        theme::set_appearance(Appearance::Dark, cx);
        theme::load_folder(folder.clone(), cx).unwrap();
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let dark = theme::themes(ThemeMode::Dark, cx);
        assert_eq!(
            dark,
            [
                "Typecase Dark",
                "Folder Dark",
                "Gruvppuccin Dark",
                "Nightbrew Cove"
            ]
        );
        assert_eq!(theme::themes(ThemeMode::Light, cx).len(), 2);
        assert_eq!(rgb(cx.theme().link), 0x010203);
        theme::set_theme(ThemeMode::Dark, "Folder Dark", cx);
        assert_eq!(rgb(cx.theme().background), 0x000000);
        assert_eq!(rgb(cx.theme().link), 0x010203);
    });

    // The folder is watched on another thread, so wait for the change to arrive.
    write("#202020");
    cx.executor().allow_parking();
    let mut reloaded = false;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        if cx.update(|cx| rgb(cx.theme().background)) == 0x202020 {
            reloaded = true;
            break;
        }
    }
    assert!(reloaded, "the changed theme was reloaded");
    cx.update(|cx| {
        assert_eq!(rgb(cx.theme().link), 0x010203);
        assert_eq!(theme::themes(ThemeMode::Dark, cx).len(), 4);
    });
}

#[gpui_kit::test]
fn leader_commands_change_the_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let bindings = theme::leader_bindings();
        assert!(bindings.is_group());
        let names = bindings.action_names();
        assert_eq!(names.len(), 6);
        assert!(!theme::run("theme.nope", cx));

        assert!(theme::run("theme.dark", cx));
        assert_eq!(theme::settings(cx).appearance, Appearance::Dark);
        let mut seen = vec![];
        for _ in 0..3 {
            assert!(theme::run("theme.next", cx));
            seen.push(cx.theme().theme_name().to_string());
        }
        assert_eq!(
            seen,
            ["Gruvppuccin Dark", "Nightbrew Cove", "Typecase Dark"]
        );
        assert!(theme::run("theme.previous", cx));
        assert_eq!(cx.theme().theme_name().as_ref(), "Nightbrew Cove");

        assert!(theme::run("theme.toggle", cx));
        assert_eq!(theme::settings(cx).appearance, Appearance::Light);
        assert!(theme::run("theme.next", cx));
        assert_eq!(cx.theme().theme_name().as_ref(), "Gruvppuccin Light");
        assert!(theme::run("theme.toggle", cx));
        assert_eq!(theme::settings(cx).appearance, Appearance::Dark);
        assert!(theme::run("theme.light", cx));
        assert_eq!(theme::settings(cx).appearance, Appearance::Light);
        assert!(theme::run("theme.system", cx));
        assert_eq!(theme::settings(cx).appearance, Appearance::System);

        // Every command in the group is one `run` knows.
        for name in names {
            assert!(theme::run(&name, cx), "{name}");
        }
    });
}

#[cfg(feature = "serde")]
#[gpui_kit::test]
fn settings_save_and_read_back_with_serde(cx: &mut TestAppContext) {
    let _ = cx;
    let saved = settings(Appearance::Dark, "Gruvppuccin Light", "Nightbrew Cove");
    let text = serde_json::to_string(&saved).unwrap();
    assert_eq!(
        text,
        r#"{"appearance":"dark","light":"Gruvppuccin Light","dark":"Nightbrew Cove"}"#
    );
    assert_eq!(serde_json::from_str::<ThemeSettings>(&text).unwrap(), saved);
    for appearance in Appearance::ALL {
        let text = serde_json::to_string(&appearance).unwrap();
        assert_eq!(text, format!("\"{}\"", appearance.name()));
        assert_eq!(
            serde_json::from_str::<Appearance>(&text).unwrap(),
            appearance
        );
    }
    // What's left out is the default.
    assert_eq!(
        serde_json::from_str::<ThemeSettings>(r#"{"dark":"Nightbrew Cove"}"#).unwrap(),
        settings(Appearance::System, "Typecase Light", "Nightbrew Cove")
    );
    assert!(serde_json::from_str::<Appearance>(r#""sepia""#).is_err());
}
