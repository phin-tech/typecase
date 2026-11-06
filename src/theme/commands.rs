//! The themes as leader menu commands.

use gpui_kit::App;
use gpui_kit::component::{ActiveTheme as _, ThemeMode};
use typecase_leader::Binding;

use super::{Appearance, set_appearance, set_theme, settings, themes};

/// The theme commands as a group for an app's leader menu, to put under a key of its choosing:
///
/// - `n` and `p`: the next and previous theme for the mode shown.
/// - `t`: light if dark is shown, dark if light is.
/// - `l`, `d` and `s`: light, dark, or as the system is.
///
/// [`run`] does each by the name it's given here.
pub fn leader_bindings() -> Binding {
    Binding::group(
        "theme",
        vec![
            ('n', Binding::action("next theme", "theme.next")),
            ('p', Binding::action("previous theme", "theme.previous")),
            ('t', Binding::action("light or dark", "theme.toggle")),
            ('l', Binding::action("light", "theme.light")),
            ('d', Binding::action("dark", "theme.dark")),
            ('s', Binding::action("as the system is", "theme.system")),
        ],
    )
}

/// Does the theme command called `action`, from [`leader_bindings`]. Says whether it was one.
pub fn run(action: &str, cx: &mut App) -> bool {
    match action {
        "theme.next" => step(1, cx),
        "theme.previous" => step(-1, cx),
        "theme.toggle" => set_appearance(
            if cx.theme().mode.is_dark() {
                Appearance::Light
            } else {
                Appearance::Dark
            },
            cx,
        ),
        "theme.light" => set_appearance(Appearance::Light, cx),
        "theme.dark" => set_appearance(Appearance::Dark, cx),
        "theme.system" => set_appearance(Appearance::System, cx),
        _ => return false,
    }
    true
}

/// Chooses the theme `by` places on from the chosen one for the mode shown, going round.
fn step(by: isize, cx: &mut App) {
    let mode: ThemeMode = cx.theme().mode;
    let names = themes(mode, cx);
    if names.is_empty() {
        return;
    }
    let chosen = settings(cx).theme(mode).clone();
    let len = names.len() as isize;
    let next = names
        .iter()
        .position(|name| name == &chosen)
        .map_or(0, |ix| (ix as isize + by).rem_euclid(len));
    set_theme(mode, names[next as usize].clone(), cx);
}
