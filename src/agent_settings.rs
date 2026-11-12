//! The Agent part of an app's Settings, as Microfiche and Red Pen each had their own: which coding agent the Agent
//! panel talks to, an ACP agent from the ACP registry or of the person's own, and the chosen agent's model and effort,
//! as it offers them. It's an entity that gives the app its [`SettingItem`]s to put in a page or group of its own, and
//! says what was chosen as an [`AgentSettingsEvent`]; keeping it is the app's, as with [`crate::agent::AgentPanel`].
//!
//! It reads what the app keeps through closures, as the panel does. The registry is read, and the agent asked what it
//! offers, off the main thread as the part is made and when the agent changes, never as it draws.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::setting::{SettingField, SettingItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::*;
use typecase_agent::{AcpChoice, AgentKind, Chosen, Setting, SettingKind, path, registry};

use crate::setting_picker::{SettingPicker, SettingPickerEvent};
use crate::settings::Choice;

/// What the app keeps, read as the part needs it.
pub type ReadAgent = Rc<dyn Fn(&App) -> AgentKind>;
pub type ReadAcp = Rc<dyn Fn(&App) -> Option<AcpChoice>>;
pub type ReadChosen = Rc<dyn Fn(&App, AgentKind) -> Chosen>;
pub type ReadServers = Rc<dyn Fn(&App) -> Vec<typecase_agent::Server>>;
pub type ReadFound = Rc<dyn Fn(&App) -> Vec<typecase_agent::discovery::Announced>>;
pub type ReadDecisions = Rc<dyn Fn(&App) -> typecase_agent::discovery::Decisions>;

/// How an app sets up its Agent settings.
#[non_exhaustive]
pub struct AgentSettingsSetup {
    /// The folder agents work in, as [`crate::agent::AgentSetup::folder`] says; its `bin` comes first on an agent's
    /// `PATH`, as the panel gives it.
    pub folder: PathBuf,
    /// Where the ACP registry is kept, an hour at most, and the agents it offers are installed: a folder in the app's
    /// caches, such as `~/Library/Caches/<app>/acp`.
    pub caches: PathBuf,
    pub agent: ReadAgent,
    pub acp: ReadAcp,
    pub chosen: ReadChosen,
    /// The person's own MCP servers, as the app keeps them, given to the agent beside the app's; none for an app
    /// that offers none, whose Settings then have no item for them.
    pub servers: Option<ReadServers>,
    /// The other apps found on this Mac, and what the person said about each; none for an app that doesn't look,
    /// whose Settings then have no item for them.
    pub apps: Option<(ReadFound, ReadDecisions)>,
    /// Translates the part's words, given in English with `%{name}` where something goes.
    pub translate: Rc<dyn Fn(&str) -> String>,
}

impl AgentSettingsSetup {
    /// Agent settings working in `folder`, keeping the registry in `caches`, reading what's chosen through the three
    /// closures, in English until [`AgentSettingsSetup::translated`].
    pub fn new(
        folder: impl Into<PathBuf>,
        caches: impl Into<PathBuf>,
        agent: impl Fn(&App) -> AgentKind + 'static,
        acp: impl Fn(&App) -> Option<AcpChoice> + 'static,
        chosen: impl Fn(&App, AgentKind) -> Chosen + 'static,
    ) -> Self {
        Self {
            folder: folder.into(),
            caches: caches.into(),
            agent: Rc::new(agent),
            acp: Rc::new(acp),
            chosen: Rc::new(chosen),
            servers: None,
            apps: None,
            translate: Rc::new(str::to_string),
        }
    }

    /// Offers the person's own MCP servers, read through `servers`, as an item of their own. What's chosen there is
    /// said as [`AgentSettingsEvent::ChoseServers`].
    pub fn servers(
        mut self,
        servers: impl Fn(&App) -> Vec<typecase_agent::Server> + 'static,
    ) -> Self {
        self.servers = Some(Rc::new(servers));
        self
    }

    /// Lists the other apps `found` on this Mac, each with a switch for whether the agent may use its tools, as
    /// `decisions` keeps it. A change is said as [`AgentSettingsEvent::ChoseApps`].
    pub fn apps(
        mut self,
        found: impl Fn(&App) -> Vec<typecase_agent::discovery::Announced> + 'static,
        decisions: impl Fn(&App) -> typecase_agent::discovery::Decisions + 'static,
    ) -> Self {
        self.apps = Some((Rc::new(found), Rc::new(decisions)));
        self
    }

    /// Translates the part's words with `translate`.
    pub fn translated(mut self, translate: impl Fn(&str) -> String + 'static) -> Self {
        self.translate = Rc::new(translate);
        self
    }
}

/// What was chosen, for the app to keep. After any of them, the part asks the agent what it offers again.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentSettingsEvent {
    /// The agent the panel talks to from its next message on.
    ChoseAgent(AgentKind),
    /// The ACP agent it runs when the agent is one, from the registry or by a command line of the person's own. The
    /// agent is chosen as an ACP agent with it, so [`AgentSettingsEvent::ChoseAgent`] follows.
    ChoseAcp(AcpChoice),
    /// A model or effort for `agent`.
    Chose { agent: AgentKind, chosen: Chosen },
    /// The person's own MCP servers, as they are now, for the app to keep and give the Agent panel; call
    /// [`crate::agent::AgentPanel::servers_changed`] after.
    ChoseServers(Vec<typecase_agent::Server>),
    /// Whether the agent may use each of the other apps' tools, as the person now says, for the app to keep and give
    /// the Agent panel; call [`crate::agent::AgentPanel::servers_changed`] after.
    ChoseApps(typecase_agent::discovery::Decisions),
}

/// Where making a registry agent ready has got to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Making {
    Idle,
    Preparing(String),
    Failed(String),
}

/// Which agent was asked what it offers, so a change of agent asks again.
type Asked = (AgentKind, Option<AcpChoice>);

/// A picker for a model or an effort, and the subscription that hears it.
type Picker = (Entity<SettingPicker>, Subscription);

pub struct AgentSettings {
    setup: AgentSettingsSetup,
    /// The registry's agents that run here, once read, or why it couldn't be.
    registry: Option<Result<Vec<registry::Agent>, String>>,
    making: Making,
    /// What the agent offers to choose, and which agent was asked, or why it couldn't say.
    offered: Option<(Asked, Result<Vec<Setting>, String>)>,
    /// A picker for each model and effort offered, made for the agent asked.
    pickers: Option<(Asked, Vec<Picker>)>,
    /// A command line of the person's own, and why the last one couldn't be kept.
    command: Entity<InputState>,
    refused: Option<String>,
    /// What the last paste of MCP servers did, or why it couldn't, and whether it worked.
    pasted: Option<(bool, String)>,
    _command: Subscription,
    _synced: Subscription,
    reading: Option<Task<()>>,
    asking: Option<Task<()>>,
    preparing: Option<Task<()>>,
}

impl EventEmitter<AgentSettingsEvent> for AgentSettings {}

/// It's drawn through [`AgentSettings::items`], in the app's Settings, so on its own it shows nothing.
impl Render for AgentSettings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl AgentSettings {
    pub fn new(setup: AgentSettingsSetup, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = (setup.acp)(cx)
            .and_then(|choice| choice.own_command())
            .unwrap_or_default();
        let command = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("~/bin/agent --acp")
                .default_value(own)
        });
        // Kept as it's finished, with Return or by leaving the box, not at each key.
        let saving = cx.subscribe_in(
            &command,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.keep_command(window, cx);
                }
            },
        );
        // The pickers follow what the agent offers, made where there's a window to make them in.
        let synced = cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.sync(window, cx);
        });
        let mut this = Self {
            setup,
            registry: None,
            making: Making::Idle,
            offered: None,
            pickers: None,
            command,
            refused: None,
            pasted: None,
            _command: saving,
            _synced: synced,
            reading: None,
            asking: None,
            preparing: None,
        };
        this.read_registry(cx);
        this.ask_offered(cx);
        this
    }

    /// Asks the agent what it offers again: for the app to call when its settings change the agent elsewhere, as
    /// from the panel's header.
    pub fn agent_changed(&mut self, cx: &mut Context<Self>) {
        self.ask_offered(cx);
        cx.notify();
    }

    /// The items to put in the app's Settings, in order: the agent, the ACP agent from the registry, one of the
    /// person's own, and the model and effort.
    pub fn items(this: &Entity<Self>, cx: &App) -> Vec<SettingItem> {
        let say = this.read(cx).setup.translate.clone();
        let say = move |english: &str| say(english);
        let drawn = |draw: fn(
            &mut AgentSettings,
            &mut Window,
            &mut Context<AgentSettings>,
        ) -> AnyElement| {
            let this = this.downgrade();
            SettingField::render(move |_, window, cx| {
                this.update(cx, |this, cx| draw(this, window, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            })
        };
        vec![
            SettingItem::new(say("Agent"), drawn(Self::agent_choice))
                .description(say(
                    "Your own coding agent, signed in as you already are, so it's paid for as your own use of it \
                     is. It's given only the app's own tools, and any MCP servers of yours below.",
                ))
                .keywords(["agent", "claude", "pi", "omp", "acp", "ai", "assistant"]),
            SettingItem::new(say("ACP agent"), drawn(Self::registry_choice))
                .description(say(
                    "Any agent in the ACP registry, as editors such as Zed list them, installed into the app's \
                     caches the first time it's chosen. Choosing one makes it the agent.",
                ))
                .keywords(["acp", "registry", "codex", "opencode", "gemini", "cursor"]),
            SettingItem::new(say("ACP command"), drawn(Self::command_box))
                .description(say(
                    "Or an ACP agent of your own, by its command line: gemini --acp, or a path from / or ~. It's \
                     kept with Return, and then it's the agent.",
                ))
                .keywords(["acp", "command", "custom"]),
            SettingItem::new(say("Model and effort"), drawn(Self::model_choice))
                .description(say(
                    "As the panel's header has them, for the agent chosen above. They're asked of the agent, so \
                     they may take a moment.",
                ))
                .keywords(["model", "effort", "thinking", "reasoning"]),
        ]
        .into_iter()
        .chain(this.read(cx).setup.apps.is_some().then(|| {
            SettingItem::new(say("Your other apps"), drawn(Self::apps_list))
                .description(say(
                    "The other apps on this Mac that offer the agent their tools. Switch one on and the agent can use \
                     them.",
                ))
                .keywords(["apps", "corkboard", "microfiche", "red pen", "tools", "mcp", "found"])
        }))
        .chain(this.read(cx).setup.servers.is_some().then(|| {
            SettingItem::new(say("MCP servers"), drawn(Self::servers_list))
                .description(say(
                    "Tools of your own beside the app's: another app's, such as Corkboard's, or a service's. Copy \
                     their JSON, as it's written for Claude Desktop or Cursor, and paste it here.",
                ))
                .keywords(["mcp", "server", "servers", "tools", "json", "corkboard"])
        }))
        .collect()
    }

    /// The person's own MCP servers, each with a button to take it away, and a button to paste more.
    fn servers_list(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let servers = self
            .setup
            .servers
            .as_ref()
            .map(|servers| servers(cx))
            .unwrap_or_default();
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let mono = theme.mono_font_family.clone();
        let rows: Vec<AnyElement> = servers
            .iter()
            .enumerate()
            .map(|(index, server)| {
                let line = std::iter::once(server.command.as_str())
                    .chain(server.args.iter().map(String::as_str))
                    .collect::<Vec<_>>()
                    .join(" ");
                let name = server.name.clone();
                h_flex()
                    .gap_2()
                    .child(div().font_semibold().child(server.name.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_family(mono.clone())
                            .text_color(muted)
                            .child(line),
                    )
                    .child(
                        Button::new(SharedString::from(format!("mcp-remove-{index}")))
                            .ghost()
                            .xsmall()
                            .icon(gpui_kit::assets::IconName::Close)
                            .tooltip(self.say("Remove"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_server(&name, window, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        // Narrow enough for the column Settings gives a control, so each row's button to take it away shows.
        v_flex()
            .w(rems(15.))
            .gap_1()
            .children(rows)
            .child(
                h_flex().child(
                    Button::new("mcp-paste")
                        .small()
                        .label(self.say("Paste from Clipboard"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.paste_servers(window, cx)),
                        ),
                ),
            )
            .children(self.pasted.clone().map(|(worked, said)| {
                div()
                    .text_sm()
                    .text_color(if worked { muted } else { danger })
                    .child(said)
            }))
            .into_any_element()
    }

    /// The other apps found, each with a switch for whether the agent may use its tools.
    fn apps_list(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((found, decisions)) = self.setup.apps.clone() else {
            return div().into_any_element();
        };
        let (found, decisions) = (found(cx), decisions(cx));
        let muted = cx.theme().muted_foreground;
        if found.is_empty() {
            return div()
                .w(rems(15.))
                .text_sm()
                .text_color(muted)
                .child(self.say("None found yet. Each app says it's here the first time it opens."))
                .into_any_element();
        }
        v_flex()
            .w(rems(15.))
            .gap_2()
            .children(found.into_iter().map(|app| {
                let on = decisions.allowed.contains(&app.id);
                let id = app.id.clone();
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(div().child(app.title.clone()))
                    .child(
                        Switch::new(SharedString::from(format!("app-{id}")))
                            .checked(on)
                            .on_click(cx.listener(move |this, on: &bool, window, cx| {
                                use typecase_agent::discovery::Answer;
                                let Some((_, decisions)) = this.setup.apps.clone() else {
                                    return;
                                };
                                let answer = if *on { Answer::Allow } else { Answer::Never };
                                let decisions = decisions(cx).answered(&id, answer);
                                this.chose(
                                    vec![AgentSettingsEvent::ChoseApps(decisions)],
                                    window,
                                    cx,
                                );
                            })),
                    )
            }))
            .into_any_element()
    }

    /// Adds the MCP servers the clipboard's JSON declares, each in place of one of the same name.
    fn paste_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(read) = self.setup.servers.clone() else {
            return;
        };
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        match typecase_agent::servers_from_json(&text, None) {
            Ok(pasted) => {
                let names: Vec<String> = pasted.iter().map(|server| server.name.clone()).collect();
                let mut servers = read(cx);
                servers.retain(|kept| !names.contains(&kept.name));
                servers.extend(pasted);
                let said = (self.setup.translate)("Added %{names}.")
                    .replace("%{names}", &names.join(", "));
                self.pasted = Some((true, said));
                self.chose(vec![AgentSettingsEvent::ChoseServers(servers)], window, cx);
            }
            Err(why) => self.pasted = Some((false, why)),
        }
        cx.notify();
    }

    fn remove_server(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(read) = self.setup.servers.clone() else {
            return;
        };
        let mut servers = read(cx);
        servers.retain(|kept| kept.name != name);
        self.pasted = None;
        self.chose(vec![AgentSettingsEvent::ChoseServers(servers)], window, cx);
        cx.notify();
    }

    fn say(&self, english: &str) -> String {
        (self.setup.translate)(english)
    }

    fn asked(&self, cx: &App) -> Asked {
        ((self.setup.agent)(cx), (self.setup.acp)(cx))
    }

    /// Says what was chosen, then asks the agent what it offers once the app has kept it.
    fn chose(
        &mut self,
        events: Vec<AgentSettingsEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for event in events {
            cx.emit(event);
        }
        // Deferred, so the app's subscription has kept the choice before it's read back.
        cx.defer_in(window, |this, _, cx| this.agent_changed(cx));
    }

    fn read_registry(&mut self, cx: &mut Context<Self>) {
        let cache = self.setup.caches.join("registry.json");
        let read = cx.background_spawn(async move { registry::Registry::fetch(&cache) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.registry = Some(
                    read.map(|registry| registry.runnable().cloned().collect())
                        .map_err(|error| error.to_string()),
                );
                this.reading = None;
                cx.notify();
            });
        }));
    }

    /// Asks the chosen agent, off the main thread, what it lets be chosen, unless it's been asked already.
    fn ask_offered(&mut self, cx: &mut Context<Self>) {
        let asked = self.asked(cx);
        if self.offered.as_ref().is_some_and(|(had, _)| *had == asked) {
            return;
        }
        let (kind, acp) = asked.clone();
        let chosen = (self.setup.chosen)(cx, kind);
        let folder = self.setup.folder.clone();
        let asking = cx.background_spawn(async move {
            // Claude Code's are what its command line takes, and with no ACP agent there's nothing to ask, so neither
            // needs the login shell's PATH, which takes a moment to read.
            let search = match (kind, &acp) {
                (AgentKind::Claude, _) | (AgentKind::Acp, None) => String::new(),
                _ => path::search_path(&folder.join("bin")),
            };
            typecase_agent::offered(
                kind,
                acp.as_ref().map(|choice| &choice.agent),
                &folder,
                &search,
                &chosen,
            )
        });
        self.asking = Some(cx.spawn(async move |this, cx| {
            let offered = asking.await;
            let _ = this.update(cx, |this, cx| {
                this.offered = Some((asked, offered));
                this.asking = None;
                cx.notify();
            });
        }));
    }

    /// Makes a picker for each model and effort the agent asked offers, once it says.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((asked, Ok(offered))) = &self.offered else {
            return;
        };
        if self.pickers.as_ref().is_some_and(|(had, _)| had == asked) {
            return;
        }
        let (kind, _) = asked.clone();
        let chosen = (self.setup.chosen)(cx, kind);
        let mut pickers = Vec::new();
        for mut setting in offered.iter().cloned() {
            if !matches!(setting.kind, SettingKind::Model | SettingKind::Effort)
                || setting.choices.is_empty()
            {
                continue;
            }
            // What was kept shows if the agent still offers it; an agent that isn't ACP can be left to its own.
            let kept = chosen.of(setting.kind).map(str::to_string);
            if kept
                .as_ref()
                .is_some_and(|value| setting.choices.iter().any(|choice| choice.value == *value))
                || !kind.speaks_acp()
            {
                setting.current = kept;
            }
            let own = (!kind.speaks_acp()).then(|| self.say("Default"));
            let setting_kind = setting.kind;
            let picker = cx.new(|cx| SettingPicker::new(setting, own, window, cx));
            let heard = cx.subscribe_in(
                &picker,
                window,
                move |this, _, SettingPickerEvent::Chose(value), _, cx| {
                    let agent = (this.setup.agent)(cx);
                    let chosen = (this.setup.chosen)(cx, agent).with(setting_kind, value.clone());
                    cx.emit(AgentSettingsEvent::Chose { agent, chosen });
                },
            );
            pickers.push((picker, heard));
        }
        self.pickers = Some((asked.clone(), pickers));
    }

    /// Makes `agent` ready off the main thread, installing it into the app's caches if it must, then says it's the
    /// ACP agent, and the agent.
    fn prepare(&mut self, agent: registry::Agent, cx: &mut Context<Self>) {
        let folder = self.setup.caches.join("agents");
        let bin = self.setup.folder.join("bin");
        let (id, name) = (agent.id.clone(), agent.name.clone());
        let made = cx.background_spawn(async move {
            let search = path::search_path(&bin);
            registry::prepare(&agent, &folder, &search)
        });
        self.making = Making::Preparing(name.clone());
        self.preparing = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.preparing = None;
                match made {
                    Ok(agent) => {
                        this.making = Making::Idle;
                        this.chose(
                            vec![
                                AgentSettingsEvent::ChoseAcp(AcpChoice::registered(id, agent)),
                                AgentSettingsEvent::ChoseAgent(AgentKind::Acp),
                            ],
                            window,
                            cx,
                        );
                    }
                    Err(error) => {
                        this.making = Making::Failed(
                            this.say("%{agent} couldn't be made ready: %{error}")
                                .replace("%{agent}", &name)
                                .replace("%{error}", &error.to_string()),
                        );
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Keeps the command line typed, as the ACP agent and the agent, or says why it can't run.
    fn keep_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.command.read(cx).value().trim().to_string();
        let own = (self.setup.acp)(cx).and_then(|choice| choice.own_command());
        if line.is_empty() || own.as_deref() == Some(line.as_str()) {
            self.refused = None;
            cx.notify();
            return;
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        match AcpChoice::command(&line, home.as_deref()) {
            Ok(choice) => {
                self.refused = None;
                self.chose(
                    vec![
                        AgentSettingsEvent::ChoseAcp(choice),
                        AgentSettingsEvent::ChoseAgent(AgentKind::Acp),
                    ],
                    window,
                    cx,
                );
            }
            Err(why) => self.refused = Some(self.say(&why)),
        }
        cx.notify();
    }

    fn agent_choice(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let chosen = (self.setup.agent)(cx);
        let this = cx.entity().downgrade();
        Choice::new(
            "agent-kind",
            AgentKind::ALL.map(|agent| self.say(agent.label())),
            AgentKind::ALL.iter().position(|agent| *agent == chosen),
        )
        .on_choose(move |at, window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.chose(
                    vec![AgentSettingsEvent::ChoseAgent(AgentKind::ALL[at])],
                    window,
                    cx,
                );
            });
        })
        .into_any_element()
    }

    fn registry_choice(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let acp = (self.setup.acp)(cx);
        let chosen = acp.as_ref().map(|choice| choice.id.clone());
        // A command of the person's own is named in its box, not here.
        let label = acp
            .as_ref()
            .filter(|choice| !choice.id.is_empty())
            .map_or_else(
                || self.say("Choose one…"),
                |choice| choice.agent.label.clone(),
            );
        let agents = match &self.registry {
            Some(Ok(agents)) => agents.clone(),
            _ => Vec::new(),
        };
        let said = match (&self.registry, &self.making) {
            (_, Making::Preparing(name)) => {
                Some(self.say("Making %{agent} ready…").replace("%{agent}", name))
            }
            (_, Making::Failed(why)) => Some(why.clone()),
            (None, _) => Some(self.say("Reading the registry…")),
            (Some(Err(why)), _) => Some(
                self.say("The registry couldn't be read: %{error}")
                    .replace("%{error}", why),
            ),
            _ => None,
        };
        let this = cx.entity().downgrade();
        let busy = matches!(self.making, Making::Preparing(_));
        v_flex()
            .items_end()
            .gap_1()
            .child(
                Button::new("acp-agent")
                    .outline()
                    .small()
                    .label(label)
                    .dropdown_caret(true)
                    .disabled(busy || agents.is_empty())
                    .dropdown_menu(move |mut menu: PopupMenu, window, _| {
                        menu = menu
                            .scrollable(true)
                            .max_h(rems(28.).to_pixels(window.rem_size()));
                        for agent in &agents {
                            let (agent, this) = (agent.clone(), this.clone());
                            menu = menu.item(
                                PopupMenuItem::new(agent.name.clone())
                                    .checked(chosen.as_deref() == Some(agent.id.as_str()))
                                    .on_click(move |_, _, cx| {
                                        let agent = agent.clone();
                                        let _ = this.update(cx, |this, cx| this.prepare(agent, cx));
                                    }),
                            );
                        }
                        menu
                    }),
            )
            .children(said.map(|said| {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(said)
            }))
            .into_any_element()
    }

    fn command_box(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .w(rems(12.))
            .gap_1()
            .child(Input::new(&self.command).small())
            .children(
                self.refused
                    .clone()
                    .map(|why| div().text_sm().text_color(cx.theme().danger).child(why)),
            )
            .into_any_element()
    }

    fn model_choice(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let asked = self.asked(cx);
        let said = |text: String, cx: &App| {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .into_any_element()
        };
        match &self.offered {
            Some((had, Err(why))) if *had == asked => return said(why.clone(), cx),
            Some((had, Ok(_))) if *had == asked => {}
            _ => return said(self.say("Asking the agent what it offers…"), cx),
        }
        let pickers: Vec<_> = match &self.pickers {
            Some((had, pickers)) if *had == asked => {
                pickers.iter().map(|(picker, _)| picker.clone()).collect()
            }
            _ => return said(self.say("Asking the agent what it offers…"), cx),
        };
        if pickers.is_empty() {
            return said(
                self.say("This agent offers no model or effort to choose."),
                cx,
            );
        }
        h_flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .children(pickers)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentSettings, AgentSettingsEvent, AgentSettingsSetup};
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use std::cell::RefCell;
    use std::rc::Rc;
    use typecase_agent::{AcpChoice, AgentKind, Chosen};

    /// A part over a registry kept fresh and empty, talking to Claude Code, whose model and effort are its command
    /// line's: nothing is fetched or started.
    fn open(
        cx: &mut TestAppContext,
    ) -> (
        Entity<AgentSettings>,
        Rc<RefCell<Vec<AgentSettingsEvent>>>,
        &mut VisualTestContext,
    ) {
        cx.update(gpui_kit::init);
        let heard = Rc::new(RefCell::new(Vec::new()));
        // A folder for each test, since they run at once and each writes the registry it reads.
        static OPENED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let nowhere = std::env::temp_dir().join(format!(
            "typecase-agent-settings-{}-{}",
            std::process::id(),
            OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(nowhere.join("acp")).unwrap();
        std::fs::write(nowhere.join("acp/registry.json"), r#"{"agents":[]}"#).unwrap();
        let (settings, cx) = cx.add_window_view(|window, cx| {
            let setup = AgentSettingsSetup::new(
                nowhere.join("agent"),
                nowhere.join("acp"),
                |_| AgentKind::Claude,
                |_| None,
                |_, _| Chosen::default(),
            )
            // One kept already, which a paste of the same name replaces.
            .servers(|_| vec![typecase_agent::Server::new("corkboard", "/old/corkboard")]);
            AgentSettings::new(setup, window, cx)
        });
        let kept = heard.clone();
        cx.update(|_, cx| {
            cx.subscribe(&settings, move |_, event: &AgentSettingsEvent, _| {
                kept.borrow_mut().push(event.clone());
            })
            .detach();
        });
        (settings, heard, cx)
    }

    #[gpui_kit::test]
    fn a_command_line_of_your_own_is_said_as_the_acp_agent_and_the_agent(cx: &mut TestAppContext) {
        let (settings, heard, cx) = open(cx);
        cx.update(|window, cx| {
            settings.update(cx, |settings, cx| {
                settings
                    .command
                    .update(cx, |input, cx| input.set_value("gemini --acp", window, cx));
                settings.keep_command(window, cx);
            });
        });
        cx.run_until_parked();
        let said = heard.borrow().clone();
        assert_eq!(
            said,
            vec![
                AgentSettingsEvent::ChoseAcp(AcpChoice::command("gemini --acp", None).unwrap()),
                AgentSettingsEvent::ChoseAgent(AgentKind::Acp),
            ]
        );
    }

    #[gpui_kit::test]
    fn pasted_mcp_servers_are_added_in_place_of_ones_of_the_same_name(cx: &mut TestAppContext) {
        use typecase_agent::Server;
        let (settings, heard, cx) = open(cx);
        let paste = |text: &str, cx: &mut VisualTestContext| {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.to_string()));
            cx.update(|window, cx| {
                settings.update(cx, |settings, cx| settings.paste_servers(window, cx));
            });
            cx.run_until_parked();
        };
        paste(
            r#"{"mcpServers": {"corkboard": {"command": "corkboard", "args": ["mcp"]},
                "linear": {"command": "npx", "args": ["@linear/mcp"]}}}"#,
            cx,
        );
        assert_eq!(
            heard.borrow().clone(),
            vec![AgentSettingsEvent::ChoseServers(vec![
                Server::new("corkboard", "corkboard").args(["mcp"]),
                Server::new("linear", "npx").args(["@linear/mcp"]),
            ])]
        );
        heard.borrow_mut().clear();
        paste("not json", cx);
        assert!(heard.borrow().is_empty(), "nothing chosen");
        let said = settings.read_with(cx, |settings, _| settings.pasted.clone());
        assert!(matches!(said, Some((false, why)) if why.contains("isn't JSON")));
    }

    #[gpui_kit::test]
    fn a_command_line_that_cant_run_says_why_and_chooses_nothing(cx: &mut TestAppContext) {
        let (settings, heard, cx) = open(cx);
        cx.update(|window, cx| {
            settings.update(cx, |settings, cx| {
                settings
                    .command
                    .update(cx, |input, cx| input.set_value("bin/agent", window, cx));
                settings.keep_command(window, cx);
            });
        });
        cx.run_until_parked();
        assert!(heard.borrow().is_empty());
        settings.read_with(cx, |settings, _| {
            assert_eq!(
                settings.refused.as_deref(),
                Some("A path to an agent starts from / or ~.")
            );
        });
    }

    #[gpui_kit::test]
    fn it_gives_the_app_five_settings_with_mcp_servers_offered_and_pickers_for_what_the_agent_offers(
        cx: &mut TestAppContext,
    ) {
        let (settings, _, cx) = open(cx);
        cx.run_until_parked();
        let count = cx.update(|_, cx| AgentSettings::items(&settings, cx).len());
        assert_eq!(count, 5);
        settings.read_with(cx, |settings, _| {
            assert!(matches!(settings.registry, Some(Ok(ref agents)) if agents.is_empty()));
            let (_, pickers) = settings
                .pickers
                .as_ref()
                .expect("Claude Code says what it offers");
            assert!(!pickers.is_empty(), "a model to choose, at least");
        });
    }
}
