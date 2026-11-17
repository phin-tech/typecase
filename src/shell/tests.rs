use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{App, Hsla, SharedString, TestAppContext};

use super::{Footer, active_outline, chip_fill, raised, recessed_colour, window_colour};
use crate::theme;

/// Every bundled theme, each shown in turn, with what the test reads from it.
fn in_every_theme(cx: &mut App, mut each: impl FnMut(&SharedString, &Theme)) {
    gpui_kit::init(cx);
    theme::init(cx);
    let names: Vec<SharedString> = [ThemeMode::Light, ThemeMode::Dark]
        .into_iter()
        .flat_map(|mode| theme::themes(mode, cx))
        .collect();
    assert!(!names.is_empty());
    for name in names {
        theme::preview(Some(name.clone()), cx);
        each(&name, cx.theme());
    }
}

/// A colour as it's seen on the panel under it.
fn on(colour: Hsla, under: Hsla) -> Hsla {
    under.blend(colour)
}

#[gpui_kit::test]
fn the_panel_with_the_keys_is_outlined_more_plainly_than_the_rest(cx: &mut TestAppContext) {
    cx.update(|cx| {
        in_every_theme(cx, |name, theme| {
            let panel = theme.background;
            let resting = theme::contrast(on(theme.border, panel), panel);
            let active = theme::contrast(on(active_outline(theme), panel), panel);
            assert!(active > resting, "{name}: {active} against {resting}");
        });
    });
}

#[gpui_kit::test]
fn panels_stand_apart_from_the_window_and_recessed_lists_sit_between(cx: &mut TestAppContext) {
    cx.update(|cx| {
        in_every_theme(cx, |name, theme| {
            let (window, panel, recessed) = (
                window_colour(theme),
                theme.background,
                recessed_colour(theme),
            );
            assert_ne!(window, panel, "{name}: the panels are the window's colour");
            assert_ne!(
                recessed, panel,
                "{name}: the recessed list is the panel's colour"
            );
            assert_ne!(
                recessed, window,
                "{name}: the recessed list is the window's colour"
            );
        });
    });
}

#[gpui_kit::test]
fn words_read_on_every_surface_the_shell_draws(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut hard = Vec::new();
        in_every_theme(cx, |name, theme| {
            for (surface, colour) in [
                ("window", window_colour(theme)),
                ("recessed list", recessed_colour(theme)),
                ("chip showing", chip_fill(theme)),
                ("raised", raised(theme)),
                ("card", theme.group_box),
            ] {
                let ratio = theme::contrast(theme.foreground, colour);
                if ratio < 4.5 {
                    hard.push(format!("{name}: text on the {surface} is {ratio:.2}:1"));
                }
            }
            for (surface, colour) in [
                ("window", window_colour(theme)),
                ("recessed list", recessed_colour(theme)),
            ] {
                let ratio = theme::contrast(theme.muted_foreground, colour);
                if ratio < 4.5 {
                    hard.push(format!(
                        "{name}: muted text on the {surface} is {ratio:.2}:1"
                    ));
                }
            }
        });
        assert!(hard.is_empty(), "{hard:#?}");
    });
}

#[gpui_kit::test]
fn a_footer_with_nothing_to_say_is_empty(cx: &mut TestAppContext) {
    let _ = cx;
    assert!(Footer::new().busy(true).is_empty());
    assert!(!Footer::new().line("Refreshed just now").is_empty());
    assert!(!Footer::new().error("The token was refused").is_empty());
}
