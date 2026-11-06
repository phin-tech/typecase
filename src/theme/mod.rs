//! The themes Phin Tech's GPUI apps share, and choosing between them.
//!
//! Three families are bundled: Typecase (cream and charcoal), Gruvppuccin (light and dark) and
//! Nightbrew Cove (dark only). [`init`] installs them all and shows Typecase. An app chooses an
//! [`Appearance`] (light, dark, or following the system) and a theme for each: its [`ThemeSettings`].
//! [`apply`] changes them while the app runs, and [`ThemePicker`] lets people change them.
//!
//! Themes an app loads into gpui-kit's `ThemeRegistry` itself are offered alongside the bundled ones.

mod picker;

use std::rc::Rc;

use gpui_kit::{
    App, Global, SharedString, Subscription, Window,
    component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry},
};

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

/// Whether the app is light, dark, or as the system is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
/// can save them as it likes; a theme name that isn't installed falls back to Typecase's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeSettings {
    pub appearance: Appearance,
    pub light: SharedString,
    pub dark: SharedString,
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
    refine: Refine,
    listeners: Vec<Listener>,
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
    let registry = ThemeRegistry::global_mut(cx);
    for themes in BUNDLED {
        registry
            .load_themes_from_str(themes)
            .expect("the bundled themes are valid");
    }
    let appearance = if Theme::global(cx).mode.is_dark() {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    let listeners = cx
        .try_global::<State>()
        .map(|state| state.listeners.clone())
        .unwrap_or_default();
    cx.set_global(State {
        settings: ThemeSettings {
            appearance,
            ..ThemeSettings::default()
        },
        refine: Rc::new(refine),
        listeners,
    });
    show(cx);
}

/// What's shown now. Before [`init`], Typecase's defaults.
pub fn settings(cx: &App) -> ThemeSettings {
    cx.try_global::<State>()
        .map(|state| state.settings.clone())
        .unwrap_or_default()
}

/// Shows `settings`, for every window.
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
/// once per window, and keep the subscription as long as the window.
pub fn follow_system(window: &Window, _cx: &mut App) -> Subscription {
    window.observe_window_appearance(|window, cx| {
        if settings(cx).appearance == Appearance::System {
            show_in(Some(window.appearance().into()), cx);
        }
    })
}

fn show(cx: &mut App) {
    show_in(None, cx);
}

/// Installs the chosen pair and shows the chosen mode. `system` is the system's mode, if known
/// better than the app's (a window's own appearance, say).
fn show_in(system: Option<ThemeMode>, cx: &mut App) {
    let settings = settings(cx);
    let pick = |mode: ThemeMode, fallback: &str, cx: &App| {
        config(settings.theme(mode), cx)
            .filter(|theme| theme.mode == mode)
            .or_else(|| config(fallback, cx))
            .expect("the Typecase themes are installed")
    };
    let light = pick(ThemeMode::Light, TYPECASE_LIGHT, cx);
    let dark = pick(ThemeMode::Dark, TYPECASE_DARK, cx);
    let system = system.unwrap_or_else(|| cx.window_appearance().into());
    let mode = settings.appearance.mode(system);
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(mode, None, cx);
}
