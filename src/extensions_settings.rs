//! The Extensions part of an app's Settings: the Extensions in a folder, each with a switch to turn it on and off, a
//! button to trust it with what it asks for, and a details dialog saying what it asks, its Commands and their keys,
//! its Hooks and its README, where it can be trusted or revoked. It gives the app a [`SettingGroup`] to put on a page
//! of its own, and says each change through the app's closure, keeping the Extensions and what's been allowed the
//! app's, as [`crate::apps_settings::AppsSettings`] does with its apps.
//!
//! What it shows is read as it draws, so a change made elsewhere, such as trusting one from the app's command list,
//! shows at once.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogClose, DialogFooter};
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::*;

/// Whether an Extension needs the person's trust before it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// It asks for nothing beyond what it's handed, so it needs none.
    NotNeeded,
    /// It asks for more, and the person has allowed exactly that.
    Trusted,
    /// It asks for more than it's been allowed, so it doesn't run yet.
    Asks,
}

/// One Command an Extension offers the person, with the key bound to it, if any.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionCommand {
    pub name: String,
    pub description: String,
    /// The key that runs it, as the app writes keys, such as `ctrl-i`.
    pub key: Option<String>,
}

impl ExtensionCommand {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
}

/// One Extension as the app describes it.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extension {
    pub name: String,
    pub description: String,
    pub is_on: bool,
    /// Whether it has a switch. Without one it can't be turned off, only trusted and revoked.
    pub has_switch: bool,
    pub trust: Trust,
    /// What it asks for beyond what it's handed, each a phrase that follows "It asks to", such as
    /// `fetch from api.linear.app`.
    pub asks: Vec<String>,
    pub commands: Vec<ExtensionCommand>,
    /// When the app calls it by itself, each in words, such as `when a Task changes state`.
    pub hooks: Vec<String>,
    /// Its README, shown as it's written.
    pub readme: Option<String>,
    /// Why it can't be read or run, such as a mistake in its manifest. One with a problem can't be switched or trusted.
    pub problem: Option<String>,
}

impl Extension {
    /// An Extension that's on and needs no trust, until the builders say otherwise.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            is_on: true,
            has_switch: true,
            trust: Trust::NotNeeded,
            asks: Vec::new(),
            commands: Vec::new(),
            hooks: Vec::new(),
            readme: None,
            problem: None,
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn on(mut self, is_on: bool) -> Self {
        self.is_on = is_on;
        self
    }

    /// Whether it has a switch, which it does until told otherwise. For what an app can't turn off, such as one that
    /// is always on and only has to be trusted: it keeps Trust… and Details…, and `ExtensionChange::SetOn` is never
    /// sent for it.
    pub fn switchable(mut self, has_switch: bool) -> Self {
        self.has_switch = has_switch;
        self
    }

    pub fn trust(mut self, trust: Trust) -> Self {
        self.trust = trust;
        self
    }

    pub fn asks(mut self, asks: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.asks = asks.into_iter().map(Into::into).collect();
        self
    }

    pub fn commands(mut self, commands: impl IntoIterator<Item = ExtensionCommand>) -> Self {
        self.commands = commands.into_iter().collect();
        self
    }

    pub fn hooks(mut self, hooks: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.hooks = hooks.into_iter().map(Into::into).collect();
        self
    }

    pub fn readme(mut self, readme: impl Into<String>) -> Self {
        self.readme = Some(readme.into());
        self
    }

    pub fn problem(mut self, problem: impl Into<String>) -> Self {
        self.problem = Some(problem.into());
        self
    }
}

/// What the person changed about one Extension, by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionChange {
    /// Switched on, or off.
    SetOn { name: String, is_on: bool },
    /// Allowed what it asks for.
    Trust { name: String },
    /// What it was allowed is taken back, so it asks again.
    Revoke { name: String },
}

pub type ReadExtensions = Rc<dyn Fn(&App) -> Vec<Extension>>;
pub type OnChange = Rc<dyn Fn(ExtensionChange, &mut Window, &mut App)>;

/// How an app lists a folder's Extensions in Settings.
#[non_exhaustive]
pub struct ExtensionsSettings {
    pub extensions: ReadExtensions,
    /// Given each change, for the app to make and keep.
    pub on_change: OnChange,
    /// The group's title, such as the folder the Extensions are in.
    pub title: String,
    /// What shows when there are none, such as where to put one.
    pub empty: String,
    /// What the group says of itself, already in the app's words; the part's own if left out. Its own says that each
    /// Extension can be switched off, which isn't so of ones without a switch.
    pub description: Option<String>,
    /// Translates the part's words, given in English with `%{name}` where something goes.
    pub translate: Rc<dyn Fn(&str) -> String>,
}

impl ExtensionsSettings {
    /// The Extensions `extensions` reads, each change to which is given to `on_change`; in English until
    /// [`ExtensionsSettings::translated`].
    pub fn new(
        extensions: impl Fn(&App) -> Vec<Extension> + 'static,
        on_change: impl Fn(ExtensionChange, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            extensions: Rc::new(extensions),
            on_change: Rc::new(on_change),
            title: "Extensions".to_string(),
            empty: "No extensions here yet.".to_string(),
            description: None,
            translate: Rc::new(str::to_string),
        }
    }

    /// The group's title, which is already in the app's words.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// What shows when there are none.
    pub fn empty(mut self, empty: impl Into<String>) -> Self {
        self.empty = empty.into();
        self
    }

    /// What the group says of itself, in place of the part's own, which is about switching Extensions off.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Translates the part's words with `translate`.
    pub fn translated(mut self, translate: impl Fn(&str) -> String + 'static) -> Self {
        self.translate = Rc::new(translate);
        self
    }

    /// A group with an item for each Extension, or one saying there are none.
    pub fn group(&self, cx: &App) -> SettingGroup {
        let say = self.translate.clone();
        let description = self.description.clone().unwrap_or_else(|| {
            say("Each runs in a sandbox and reaches only what you've trusted it with. Switch one off and nothing of it runs.")
        });
        let group = SettingGroup::new()
            .title(self.title.clone())
            .description(description);
        let found = (self.extensions)(cx);
        if found.is_empty() {
            let empty = say(&self.empty);
            return group.item(
                SettingItem::render(move |_, _, cx| {
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(empty.clone())
                })
                .keywords(["extensions", "plugins", "scripts", "trust", "grant"]),
            );
        }
        group.items(found.iter().map(|extension| self.item(extension)))
    }

    /// One Extension: its name, what it does and whether it's trusted, then its buttons and switch.
    fn item(&self, extension: &Extension) -> SettingItem {
        let controls = {
            let (read, on_change, say) = (
                self.extensions.clone(),
                self.on_change.clone(),
                self.translate.clone(),
            );
            let name = extension.name.clone();
            SettingField::render(move |_, _, cx| {
                let Some(now) = find(&read, &name, cx) else {
                    return div().into_any_element();
                };
                controls(&now, &read, &on_change, &say).into_any_element()
            })
        };
        // The item's description is text, read as Settings opens; trust changes show live in the controls and the
        // details dialog.
        SettingItem::new(extension.name.clone(), controls)
            .description(summary(extension, &self.translate))
            .keywords(
                [
                    "extensions",
                    "plugins",
                    "trust",
                    "grant",
                    "commands",
                    "hooks",
                ]
                .into_iter()
                .map(str::to_string)
                .chain([extension.name.clone()])
                .chain(
                    extension
                        .commands
                        .iter()
                        .map(|command| command.name.clone()),
                ),
            )
    }
}

fn find(read: &ReadExtensions, name: &str, cx: &App) -> Option<Extension> {
    read(cx)
        .into_iter()
        .find(|extension| extension.name == name)
}

/// What an Extension does, then what stands in its way, in a line or two.
pub fn summary(extension: &Extension, say: &Rc<dyn Fn(&str) -> String>) -> String {
    let mut said = extension.description.trim().to_string();
    let status = match (&extension.problem, extension.trust) {
        (Some(problem), _) => problem.clone(),
        (None, Trust::Asks) => say("Asks to %{asks}. Trust it to let it run.")
            .replace("%{asks}", &extension.asks.join(&say(" and "))),
        (None, Trust::Trusted) => {
            say("Trusted to %{asks}.").replace("%{asks}", &extension.asks.join(&say(" and ")))
        }
        (None, Trust::NotNeeded) => String::new(),
    };
    if !status.is_empty() {
        // The status is a sentence of its own, so a description written without a full stop gets one.
        if !said.is_empty() && !said.ends_with(['.', '!', '?']) {
            said.push('.');
        }
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(&status);
    }
    said
}

/// Details, Trust when it's asking, and the switch.
fn controls(
    extension: &Extension,
    read: &ReadExtensions,
    on_change: &OnChange,
    say: &Rc<dyn Fn(&str) -> String>,
) -> Div {
    let name = extension.name.clone();
    let details = Button::new((
        ElementId::from("extension-details"),
        SharedString::from(name.clone()),
    ))
    .small()
    .ghost()
    .label(say("Details…"))
    .on_click({
        let (read, on_change, say, name) =
            (read.clone(), on_change.clone(), say.clone(), name.clone());
        move |_, window, cx| open_details(&name, &read, &on_change, &say, window, cx)
    });
    let trust = (extension.trust == Trust::Asks && extension.problem.is_none()).then(|| {
        Button::new((
            ElementId::from("extension-trust"),
            SharedString::from(name.clone()),
        ))
        .small()
        .primary()
        .label(say("Trust…"))
        .on_click({
            let (read, on_change, say, name) =
                (read.clone(), on_change.clone(), say.clone(), name.clone());
            move |_, window, cx| open_details(&name, &read, &on_change, &say, window, cx)
        })
    });
    let switch = extension.has_switch.then(|| {
        Switch::new((
            ElementId::from("extension-on"),
            SharedString::from(name.clone()),
        ))
        .checked(extension.is_on)
        .disabled(extension.problem.is_some())
        .on_click({
            let (on_change, name) = (on_change.clone(), name);
            move |on, window, cx| {
                on_change(
                    ExtensionChange::SetOn {
                        name: name.clone(),
                        is_on: *on,
                    },
                    window,
                    cx,
                );
                window.refresh();
            }
        })
    });
    h_flex()
        .flex_none()
        .gap_2()
        .items_center()
        .child(details)
        .children(trust)
        .children(switch)
}

/// The dialog saying all about one Extension, where it can be trusted or have its trust taken back. It reads the
/// Extension again as it draws, so what's done in it shows there at once.
pub fn open_details(
    name: &str,
    read: &ReadExtensions,
    on_change: &OnChange,
    say: &Rc<dyn Fn(&str) -> String>,
    window: &mut Window,
    cx: &mut App,
) {
    let (name, read, on_change, say) = (
        name.to_string(),
        read.clone(),
        on_change.clone(),
        say.clone(),
    );
    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(extension) = find(&read, &name, cx) else {
            return dialog.title(name.clone());
        };
        let action = trust_button(&extension, &on_change, &say);
        dialog
            // In rems, so it grows with the text size the app sets.
            .w(rems(36.).to_pixels(window.rem_size()))
            .title(extension.name.clone())
            .child(details(&extension, &say, cx))
            .footer(
                // A row of its own, so the buttons keep their size and the one that acts comes last.
                DialogFooter::new().child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap_2()
                        .child(DialogClose::new().trigger({
                            let label = say("Done");
                            move |button| button.label(label)
                        }))
                        .children(action),
                ),
            )
    });
}

/// Trust when it's asking, Revoke when it's trusted, and nothing when it needs neither.
fn trust_button(
    extension: &Extension,
    on_change: &OnChange,
    say: &Rc<dyn Fn(&str) -> String>,
) -> Option<Button> {
    if extension.problem.is_some() {
        return None;
    }
    let name = extension.name.clone();
    let (label, change, primary) = match extension.trust {
        Trust::NotNeeded => return None,
        Trust::Asks => (
            say("Trust"),
            ExtensionChange::Trust { name: name.clone() },
            true,
        ),
        Trust::Trusted => (
            say("Revoke"),
            ExtensionChange::Revoke { name: name.clone() },
            false,
        ),
    };
    let on_change = on_change.clone();
    let button = Button::new((
        ElementId::from("extension-dialog-trust"),
        SharedString::from(name),
    ))
    .label(label)
    .on_click(move |_, window, cx| {
        on_change(change.clone(), window, cx);
        window.refresh();
    });
    Some(if primary {
        button.primary()
    } else {
        button.danger()
    })
}

/// What the dialog says: what it does, what it asks for, its Commands and Hooks, and its README.
fn details(extension: &Extension, say: &Rc<dyn Fn(&str) -> String>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    let heading = |text: String| div().text_sm().font_semibold().child(text);
    let line = |text: String| div().text_sm().child(text);
    let mut column = v_flex().gap_3();
    if !extension.description.is_empty() {
        column = column.child(div().child(extension.description.clone()));
    }
    if let Some(problem) = &extension.problem {
        column = column.child(
            div()
                .text_sm()
                .text_color(cx.theme().danger_foreground)
                .child(problem.clone()),
        );
    }
    let reach = match extension.trust {
        Trust::NotNeeded => {
            say("It asks for nothing beyond what it's handed, so it needs no trust.")
        }
        Trust::Trusted => say("You trusted it to %{asks}.")
            .replace("%{asks}", &extension.asks.join(&say(" and "))),
        Trust::Asks => say("It asks to %{asks}, and won't run until you trust it.")
            .replace("%{asks}", &extension.asks.join(&say(" and "))),
    };
    column = column.child(
        v_flex()
            .gap_1()
            .child(heading(say("What it can reach")))
            .child(line(reach)),
    );
    if !extension.commands.is_empty() {
        let rows = extension.commands.iter().map(|command| {
            h_flex()
                .gap_3()
                .justify_between()
                .child(
                    v_flex().min_w_0().child(line(command.name.clone())).child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(command.description.clone()),
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(muted)
                        .child(command.key.clone().unwrap_or_else(|| say("no key"))),
                )
        });
        column = column.child(
            v_flex()
                .gap_1()
                .child(heading(say("Commands")))
                .children(rows),
        );
    }
    if !extension.hooks.is_empty() {
        let rows = extension
            .hooks
            .iter()
            .map(|hook| line(say("Runs by itself %{when}.").replace("%{when}", hook)));
        column = column.child(v_flex().gap_1().child(heading(say("Hooks"))).children(rows));
    }
    if let Some(readme) = &extension.readme {
        column = column.child(
            v_flex().gap_1().child(heading(say("README"))).child(
                div()
                    .id("extension-readme")
                    .max_h(rems(16.))
                    .overflow_y_scroll()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().muted)
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .whitespace_normal()
                    .children(
                        readme
                            .lines()
                            .map(|line| div().min_h(rems(1.)).child(line.to_string())),
                    ),
            ),
        );
    }
    column
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{Extension, ExtensionsSettings, Trust, summary};

    fn english() -> Rc<dyn Fn(&str) -> String> {
        Rc::new(str::to_string)
    }

    #[test]
    fn an_extension_has_a_switch_until_it_is_told_it_has_none() {
        assert!(Extension::new("a").has_switch);
        assert!(!Extension::new("a").switchable(false).has_switch);
        // What it says of itself doesn't depend on it: it's still trusted or asking, and says what it does.
        let plain = Extension::new("a")
            .switchable(false)
            .trust(Trust::Asks)
            .asks(["run Jobs"]);
        assert_eq!(
            summary(&plain, &english()),
            "Asks to run Jobs. Trust it to let it run."
        );
    }

    #[test]
    fn a_group_says_what_the_app_says_of_it_in_place_of_its_own() {
        let none = ExtensionsSettings::new(|_| Vec::new(), |_, _, _| {});
        assert_eq!(none.description, None);
        let said = ExtensionsSettings::new(|_| Vec::new(), |_, _, _| {}).description("Widgets");
        assert_eq!(said.description.as_deref(), Some("Widgets"));
    }

    #[test]
    fn an_extension_that_asks_says_what_and_that_trust_lets_it_run() {
        let linear = Extension::new("linear")
            .description("Linear issues as Tasks")
            .trust(Trust::Asks)
            .asks(["fetch from api.linear.app", "write Notes in linear"]);
        assert_eq!(
            summary(&linear, &english()),
            "Linear issues as Tasks. Asks to fetch from api.linear.app and write Notes in linear. Trust it to let it run."
        );
    }

    #[test]
    fn a_trusted_extension_says_what_it_was_trusted_with() {
        let edna = Extension::new("edna")
            .trust(Trust::Trusted)
            .asks(["change the Note when a Task changes state"]);
        assert_eq!(
            summary(&edna, &english()),
            "Trusted to change the Note when a Task changes state."
        );
    }

    #[test]
    fn a_problem_says_itself_in_place_of_trust() {
        let broken = Extension::new("broken")
            .trust(Trust::Asks)
            .problem("extension.toml can't be read.");
        assert_eq!(
            summary(&broken, &english()),
            "extension.toml can't be read."
        );
    }

    #[test]
    fn one_that_needs_nothing_says_only_what_it_does() {
        let clock = Extension::new("clock").description("Org's clock.");
        assert_eq!(summary(&clock, &english()), "Org's clock.");
    }
}
