//! The themes Phin Tech's GPUI apps share, and choosing between them.
//!
//! Three families are bundled: Typecase (cream and charcoal), Gruvppuccin (light and dark) and
//! Nightbrew Cove (dark only), each with syntax colours for code. [`init`] installs them all and
//! shows Typecase. An app chooses an [`Appearance`] (light, dark, or following the system) and a
//! theme for each: its [`ThemeSettings`]. [`apply`] changes them while the app runs, and
//! [`ThemePicker`] lets people change them.
//!
//! Themes an app loads into gpui-kit's `ThemeRegistry` itself are offered alongside the bundled ones,
//! and so are themes in a folder given to [`load_folder`].

mod check;
mod commands;
mod picker;

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{
    App, Global, SharedString, Subscription, Window,
    component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry},
};

pub use check::{Problem, check, contrast};
pub use commands::{leader_bindings, run};
pub use picker::{AppearanceSwitch, ThemePicker, ThemeSwatch};

/// The bundled theme files, each a gpui-kit theme set.
const BUNDLED: [&str; 3] = [
    include_str!("../../assets/themes/typecase.json"),
    include_str!("../../assets/themes/gruvppuccin.json"),
    include_str!("../../assets/themes/nightbrew.json"),
];

pub const TYPECASE_LIGHT: &str = "Typecase Light";
pub const TYPECASE_DARK: &str = "Typecase Dark";
pub const GRUVPPUCCIN_LIGHT: &str = "Gruvppuccin Light";
pub const GRUVPPUCCIN_DARK: &str = "Gruvppuccin Dark";
pub const NIGHTBREW_COVE: &str = "Nightbrew Cove";

/// Every bundled theme's name.
const BUNDLED_NAMES: [&str; 5] = [
    TYPECASE_LIGHT,
    TYPECASE_DARK,
    GRUVPPUCCIN_LIGHT,
    GRUVPPUCCIN_DARK,
    NIGHTBREW_COVE,
];

/// Whether the app is light, dark, or as the system is. With the `serde` feature it saves as
/// `"light"`, `"dark"` or `"system"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::Light, Appearance::Dark, Appearance::System];

    /// `light`, `dark` or `system`, for saving; [`Appearance::from_name`] reads it back.
    pub fn name(self) -> &'static str {
        match self {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
            Appearance::System => "system",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|appearance| appearance.name() == name)
    }

    pub fn label(self) -> &'static str {
        match self {
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
            Appearance::System => "System",
        }
    }

    /// The mode this shows in, given what the system is showing.
    pub fn mode(self, system: ThemeMode) -> ThemeMode {
        match self {
            Appearance::Light => ThemeMode::Light,
            Appearance::Dark => ThemeMode::Dark,
            Appearance::System => system,
        }
    }
}

/// What an app shows: an appearance, and the theme for each mode. Its fields are plain so an app
/// can save them as it likes; a theme name that isn't installed falls back to Typecase's. With the
/// `serde` feature it saves and reads as `{"appearance": "system", "light": "…", "dark": "…"}`, any
/// part left out being the default.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
#[non_exhaustive]
pub struct ThemeSettings {
    pub appearance: Appearance,
    pub light: SharedString,
    pub dark: SharedString,
}

impl ThemeSettings {
    /// Shows `light` or `dark` as `appearance` says.
    pub fn new(
        appearance: Appearance,
        light: impl Into<SharedString>,
        dark: impl Into<SharedString>,
    ) -> Self {
        Self {
            appearance,
            light: light.into(),
            dark: dark.into(),
        }
    }
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            light: TYPECASE_LIGHT.into(),
            dark: TYPECASE_DARK.into(),
        }
    }
}

impl ThemeSettings {
    /// The theme chosen for `mode`.
    pub fn theme(&self, mode: ThemeMode) -> &SharedString {
        if mode.is_dark() {
            &self.dark
        } else {
            &self.light
        }
    }
}

type Refine = Rc<dyn Fn(&mut ThemeConfig)>;
type Listener = Rc<dyn Fn(&ThemeSettings, &mut App)>;

struct State {
    settings: ThemeSettings,
    /// A theme shown for a moment over the chosen one, as while a swatch is hovered.
    preview: Option<SharedString>,
    refine: Refine,
    listeners: Vec<Listener>,
    /// Whether Typecase is watching the registry yet; it's done once, however often `init` runs.
    observing: bool,
}

impl Global for State {}

/// Installs the bundled themes after `gpui_kit::init`, showing Typecase in the current appearance.
/// Apps manage their text scaling; views use `cx.theme()`.
pub fn init(cx: &mut App) {
    init_with(cx, |_| {});
}

/// Installs the themes as [`init`] does, letting the app add to every theme it shows: its fonts, say,
/// or the colours its syntax highlighting uses. `refine` sees each theme as it's shown, and can tell
/// them apart by `name` and `mode`.
pub fn init_with(cx: &mut App, refine: impl Fn(&mut ThemeConfig) + 'static) {
    install_bundled(cx);
    let appearance = if Theme::global(cx).mode.is_dark() {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    let (listeners, observing) = cx
        .try_global::<State>()
        .map(|state| (state.listeners.clone(), state.observing))
        .unwrap_or_default();
    cx.set_global(State {
        settings: ThemeSettings {
            appearance,
            ..ThemeSettings::default()
        },
        preview: None,
        refine: Rc::new(refine),
        listeners,
        observing: true,
    });
    if !observing {
        // Whenever the registry changes, gpui-kit puts its own copy of the shown themes back, without
        // the app's refinements, and a folder's reload drops the bundled themes. This runs after it,
        // so what's shown is always the chosen theme as the app refines it.
        cx.observe_global::<ThemeRegistry>(|cx| {
            install_bundled(cx);
            show(cx);
        })
        .detach();
    }
    show(cx);
}

/// Adds any bundled theme the registry is missing. It touches the registry only then, since
/// touching it is a change that's heard.
fn install_bundled(cx: &mut App) {
    let themes = ThemeRegistry::global(cx).themes();
    if BUNDLED_NAMES.iter().all(|name| themes.contains_key(*name)) {
        return;
    }
    let registry = ThemeRegistry::global_mut(cx);
    for themes in BUNDLED {
        registry
            .load_themes_from_str(themes)
            .expect("the bundled themes are valid");
    }
}

/// Offers every theme in `folder` (gpui-kit theme files, `*.json`) alongside the bundled ones, and
/// reloads them whenever a file there is added, changed or removed. The app's refinements reach
/// them as they reach the bundled themes. The folder is made if it isn't there.
///
/// gpui-kit watches one folder, so this is for one folder only, and a reload drops any theme the
/// app loaded into the registry another way (the bundled ones stay). The themes arrive when the
/// app next runs its tasks, not straight away.
pub fn load_folder(folder: impl Into<PathBuf>, cx: &mut App) -> gpui_kit::Result<()> {
    assert!(
        cx.has_global::<State>(),
        "typecase::theme::init must run before typecase::theme::load_folder"
    );
    ThemeRegistry::watch_dir(folder.into(), cx, |cx| {
        install_bundled(cx);
        show(cx);
    })
}

/// What's shown now. Before [`init`], Typecase's defaults.
pub fn settings(cx: &App) -> ThemeSettings {
    cx.try_global::<State>()
        .map(|state| state.settings.clone())
        .unwrap_or_default()
}

/// Shows `settings`, for every window.
#[expect(
    clippy::needless_pass_by_value,
    reason = "public; taking a reference would break the apps"
)]
pub fn apply(settings: ThemeSettings, cx: &mut App) {
    let Some(state) = cx.try_global::<State>() else {
        panic!("typecase::theme::init must run before typecase::theme::apply");
    };
    if state.settings == settings {
        return;
    }
    cx.global_mut::<State>().settings = settings.clone();
    show(cx);
    for listener in cx.global::<State>().listeners.clone() {
        listener(&settings, cx);
    }
}

/// Shows `name` for a moment, over the chosen theme, as while a swatch is hovered; `None` puts the
/// chosen theme back. It's shown in its own mode, whatever the appearance. A preview isn't a change
/// of settings, so [`on_change`] doesn't hear it. A name that isn't installed shows the chosen theme.
pub fn preview(name: Option<SharedString>, cx: &mut App) {
    let Some(state) = cx.try_global::<State>() else {
        return;
    };
    if state.preview == name {
        return;
    }
    cx.global_mut::<State>().preview = name;
    show(cx);
}

/// The theme being previewed, if any.
pub fn previewing(cx: &App) -> Option<SharedString> {
    cx.try_global::<State>()
        .and_then(|state| state.preview.clone())
}

/// Calls `listener` with the new settings whenever they change, by [`apply`] or a control such as
/// [`ThemePicker`]: where an app saves them. It's kept for as long as the app runs.
pub fn on_change(cx: &mut App, listener: impl Fn(&ThemeSettings, &mut App) + 'static) {
    assert!(
        cx.has_global::<State>(),
        "typecase::theme::init must run before typecase::theme::on_change"
    );
    cx.global_mut::<State>().listeners.push(Rc::new(listener));
}

pub fn set_appearance(appearance: Appearance, cx: &mut App) {
    apply(
        ThemeSettings {
            appearance,
            ..settings(cx)
        },
        cx,
    );
}

/// Chooses the theme for `mode`, showing it if that's the mode shown.
pub fn set_theme(mode: ThemeMode, name: impl Into<SharedString>, cx: &mut App) {
    let mut settings = settings(cx);
    if mode.is_dark() {
        settings.dark = name.into();
    } else {
        settings.light = name.into();
    }
    apply(settings, cx);
}

/// A family of themes: one name, with a theme for light, dark, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Family {
    pub name: SharedString,
    pub light: Option<SharedString>,
    pub dark: Option<SharedString>,
}

impl Family {
    /// Whether it has a theme for each mode.
    pub fn is_pair(&self) -> bool {
        self.light.is_some() && self.dark.is_some()
    }

    /// Whether `settings` use this family for every mode it has a theme for.
    pub fn is_chosen(&self, settings: &ThemeSettings) -> bool {
        self.light
            .as_ref()
            .is_none_or(|light| light == &settings.light)
            && self.dark.as_ref().is_none_or(|dark| dark == &settings.dark)
    }
}

/// The family a theme belongs to: its name without a last word of `Light` or `Dark`, so
/// `Gruvppuccin Light` is `Gruvppuccin`'s. A name with neither, such as `Nightbrew Cove`, is a
/// family of its own.
pub fn family_of(name: &str) -> &str {
    name.strip_suffix(" Light")
        .or_else(|| name.strip_suffix(" Dark"))
        .unwrap_or(name)
}

/// The installed themes by family: Typecase's first, then the rest by name.
pub fn families(cx: &App) -> Vec<Family> {
    let mut families: Vec<Family> = vec![];
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        for name in themes(mode, cx) {
            let family = family_of(&name).to_string();
            let ix = families
                .iter()
                .position(|known| known.name == family)
                .unwrap_or_else(|| {
                    families.push(Family {
                        name: family.into(),
                        light: None,
                        dark: None,
                    });
                    families.len() - 1
                });
            let slot = if mode.is_dark() {
                &mut families[ix].dark
            } else {
                &mut families[ix].light
            };
            slot.get_or_insert(name);
        }
    }
    families.sort_by_key(|family| (family.name != "Typecase", family.name.to_lowercase()));
    families
}

/// Chooses the family called `name` for both modes, or for its one mode if it has only one. Says
/// whether there is such a family.
pub fn set_family(name: &str, cx: &mut App) -> bool {
    let Some(family) = families(cx).into_iter().find(|family| family.name == name) else {
        return false;
    };
    let mut settings = settings(cx);
    if let Some(light) = family.light {
        settings.light = light;
    }
    if let Some(dark) = family.dark {
        settings.dark = dark;
    }
    apply(settings, cx);
    true
}

/// The installed themes for `mode`: Typecase's first, then the rest by name. gpui-kit's own
/// defaults are left out.
pub fn themes(mode: ThemeMode, cx: &App) -> Vec<SharedString> {
    let mut names: Vec<SharedString> = ThemeRegistry::global(cx)
        .themes()
        .values()
        .filter(|theme| theme.mode == mode && !theme.is_default)
        .map(|theme| theme.name.clone())
        .collect();
    names.sort_by_key(|name| (!name.starts_with("Typecase"), name.to_lowercase()));
    names
}

/// The installed theme called `name`, as the app has refined it.
pub fn config(name: &str, cx: &App) -> Option<Rc<ThemeConfig>> {
    let theme = ThemeRegistry::global(cx).themes().get(name)?;
    let Some(state) = cx.try_global::<State>() else {
        return Some(theme.clone());
    };
    let mut theme = (**theme).clone();
    (state.refine)(&mut theme);
    Some(Rc::new(theme))
}

/// Keeps `window` in step with the system while the appearance is [`Appearance::System`]. Call it
/// once per window, and keep the subscription as long as the window. In an app with themes of its own, which hasn't
/// called [`init`], it does nothing, so the settings and welcome frames can be used there.
pub fn follow_system(window: &Window, _cx: &mut App) -> Subscription {
    window.observe_window_appearance(system_changed)
}

/// The system's appearance changed under `window`: the Typecase themes follow it, if they're the app's.
fn system_changed(window: &mut Window, cx: &mut App) {
    if cx.try_global::<State>().is_none() {
        return;
    }
    if settings(cx).appearance == Appearance::System {
        show_in(Some(window.appearance().into()), cx);
    }
}

fn show(cx: &mut App) {
    show_in(None, cx);
}

/// Installs the chosen pair and shows the chosen mode, or the previewed theme in its own mode.
/// `system` is the system's mode, if known better than the app's (a window's own appearance, say).
fn show_in(system: Option<ThemeMode>, cx: &mut App) {
    let mut settings = settings(cx);
    let preview = previewing(cx)
        .and_then(|name| config(&name, cx))
        .map(|theme| (theme.name.clone(), theme.mode));
    if let Some((name, mode)) = &preview {
        if mode.is_dark() {
            settings.dark = name.clone();
        } else {
            settings.light = name.clone();
        }
    }
    let pick = |mode: ThemeMode, fallback: &str, cx: &App| {
        config(settings.theme(mode), cx)
            .filter(|theme| theme.mode == mode)
            .or_else(|| config(fallback, cx))
            .expect("the Typecase themes are installed")
    };
    let light = pick(ThemeMode::Light, TYPECASE_LIGHT, cx);
    let dark = pick(ThemeMode::Dark, TYPECASE_DARK, cx);
    let system = system.unwrap_or_else(|| cx.window_appearance().into());
    let mode = preview.map_or_else(|| settings.appearance.mode(system), |(_, mode)| mode);
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(mode, None, cx);
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use gpui_kit::component::Theme;

    use super::system_changed;

    #[gpui_kit::test]
    fn an_app_with_themes_of_its_own_keeps_them_when_the_system_changes(cx: &mut TestAppContext) {
        // No `init`: the app's themes are its own, as Corkboard's are.
        cx.update(gpui_kit::init);
        let before = cx.update(|cx| Theme::global(cx).theme_name().clone());
        let cx = cx.add_empty_window();
        cx.update(system_changed);
        let after = cx.update(|_, cx| Theme::global(cx).theme_name().clone());
        assert_eq!(after, before);
    }
}
