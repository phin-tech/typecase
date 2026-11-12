//! The Apps part of an app's Settings: the other Phin Tech apps installed on this Mac, found through
//! [`typecase_agent::discovery`], each with what it offers and a switch for whether the agent may use its tools. It
//! gives the app a [`SettingGroup`] to put on a page of its own, and says each change through the app's closure,
//! keeping it being the app's, as with [`crate::agent_settings::AgentSettings`].
//!
//! The apps found are read as the group is made, since they're found once as the app starts; what the person said
//! about each is read as it draws, so a change from the Agent panel or the launch dialog shows at once.

use std::rc::Rc;

use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem};
use gpui_kit::*;
use typecase_agent::discovery::{Announced, Answer, Decisions};

/// What the app keeps, read as the part needs it, and where a change goes.
pub type ReadFound = Rc<dyn Fn(&App) -> Vec<Announced>>;
pub type ReadDecisions = Rc<dyn Fn(&App) -> Decisions>;
pub type OnChose = Rc<dyn Fn(Decisions, &mut App)>;

/// How an app lists its other apps in Settings.
#[non_exhaustive]
pub struct AppsSettings {
    pub found: ReadFound,
    pub decisions: ReadDecisions,
    /// Given what the person now says about every app, for the app to keep and give its Agent panel.
    pub on_chose: OnChose,
    /// Translates the part's words, given in English with `%{name}` where something goes.
    pub translate: Rc<dyn Fn(&str) -> String>,
}

impl AppsSettings {
    /// The apps `found`, with a switch each over `decisions`, a change to which is given to `on_chose`; in English
    /// until [`AppsSettings::translated`].
    pub fn new(
        found: impl Fn(&App) -> Vec<Announced> + 'static,
        decisions: impl Fn(&App) -> Decisions + 'static,
        on_chose: impl Fn(Decisions, &mut App) + 'static,
    ) -> Self {
        Self {
            found: Rc::new(found),
            decisions: Rc::new(decisions),
            on_chose: Rc::new(on_chose),
            translate: Rc::new(str::to_string),
        }
    }

    /// Translates the part's words with `translate`.
    pub fn translated(mut self, translate: impl Fn(&str) -> String + 'static) -> Self {
        self.translate = Rc::new(translate);
        self
    }

    /// A group with an item for each app found, by title, or one saying none are yet.
    pub fn group(&self, cx: &App) -> SettingGroup {
        let say = self.translate.clone();
        let found = (self.found)(cx);
        let group = SettingGroup::new()
            .title(say("Installed apps"))
            .description(say(
                "The other Phin Tech apps on this Mac. Switch one on and the agent can use its tools; switch it off \
                 and it can't, and you won't be asked about it again.",
            ));
        if found.is_empty() {
            return group.item(
                SettingItem::render(move |_, _, cx| {
                    div()
                        .text_sm()
                        .text_color(gpui_kit::component::ActiveTheme::theme(cx).muted_foreground)
                        .child(say(
                            "None found yet. Each app says it's here the first time it opens.",
                        ))
                })
                .keywords([
                    "apps",
                    "integrations",
                    "corkboard",
                    "microfiche",
                    "red pen",
                ]),
            );
        }
        group.items(found.into_iter().map(|app| self.item(app)))
    }

    /// One app: its title, what it offers, and its switch.
    fn item(&self, app: Announced) -> SettingItem {
        let id = app.id.clone();
        let decisions = self.decisions.clone();
        let (read, chose) = (self.decisions.clone(), self.on_chose.clone());
        let switch = SettingField::switch(move |cx| decisions(cx).allowed.contains(&id), {
            let id = app.id.clone();
            move |on, cx| {
                let answer = if on { Answer::Allow } else { Answer::Never };
                chose(read(cx).answered(&id, answer), cx);
            }
        });
        SettingItem::new(app.title.clone(), switch)
            .description(offers(&app, self.translate.as_ref()))
            .keywords(
                [
                    "apps".to_string(),
                    "integrations".to_string(),
                    "tools".to_string(),
                    "mcp".to_string(),
                    app.id.clone(),
                    app.title.to_lowercase(),
                ]
                .into_iter()
                .chain(app.cli.clone()),
            )
    }
}

/// What `app` offers the agent, in a sentence: its tools, its command line and the actions it offers other apps.
pub fn offers(app: &Announced, translate: &dyn Fn(&str) -> String) -> String {
    let mut said = translate("Its tools, through its MCP server.");
    if let Some(cli) = &app.cli {
        said.push(' ');
        said.push_str(&translate("The %{cli} command.").replace("%{cli}", cli));
    }
    if !app.actions.is_empty() {
        let titles: Vec<String> = app
            .actions
            .iter()
            .map(|action| translate(&action.title))
            .collect();
        said.push(' ');
        said.push_str(&translate("Offers: %{actions}.").replace("%{actions}", &titles.join(", ")));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::offers;
    use typecase_agent::Server;
    use typecase_agent::discovery::{Action, Announced};

    #[test]
    fn an_app_is_described_by_its_tools_command_and_actions() {
        let server = Server::new(
            "corkboard",
            "/Applications/Corkboard.app/Contents/MacOS/corkboard",
        )
        .args(["mcp"]);
        let app = Announced::new("corkboard", "Corkboard", &server)
            .cli("corkboard")
            .actions([Action::new(
                "capture",
                "Capture an Issue",
                ["capture", "{text}"],
            )]);
        assert_eq!(
            offers(&app, &str::to_string),
            "Its tools, through its MCP server. The corkboard command. Offers: Capture an Issue."
        );
    }

    #[test]
    fn an_app_with_only_a_server_says_only_that() {
        let server = Server::new("redpen", "redpen");
        let app = Announced::new("redpen", "Red Pen", &server);
        assert_eq!(
            offers(&app, &str::to_string),
            "Its tools, through its MCP server."
        );
    }
}
