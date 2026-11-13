//! The Agent panel: conversations with a coding agent of your own about what the app shows, one for each thing the
//! app names (a pull request, a Note) and one for nothing in particular. The agent is the program the person already
//! uses (`typecase_agent::AgentKind`), run headless and signed in as they are, in a folder of the app's with nothing
//! in it but the app's command, and given only the app's tools.
//!
//! Each conversation has an agent of its own, so one can answer while you read another; past [`MOST_RUNNING`], the
//! one used longest ago is ended and resumed when it's next spoken to. Conversations are kept in files
//! (`typecase_agent::transcript`), so they're shown again and resumed after a restart.
//!
//! The app says what the panel is about through [`AgentSetup`], shows it beside its own view, and tells it what's
//! being looked at with [`AgentPanel::look_at`]. Links to the app's own things come back as [`AgentEvent::Link`].
//!
//! The header has the agent's model and effort to choose from, as the agent offers them, or as Claude Code's and the
//! Pi family's command lines take them. A choice reaches an ACP agent as it runs; Claude Code and the Pi family are
//! started again with it, going on with their session. What's chosen comes back as [`AgentEvent::Chose`], for the app
//! to keep and give again through [`AgentSetup::chosen`].
//!
//! It sits on either side, as [`Place`] says: docked, as a column of the window beside the app's view, or floating
//! over it as a sidebar with rounded corners that the app puts in place. Floating, it slides in from its side with
//! [`AgentPanel::slide_in`] and back out with [`AgentPanel::slide_out`], which says [`AgentEvent::SlidOut`] once it's
//! gone, for the app to stop drawing it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use futures::StreamExt as _;
use futures::channel::mpsc::unbounded;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::resizable::{HandleEdge, resize_handle};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase_agent::transcript::{self, Entry};
use typecase_agent::{Heard, Session, Talk, about, path, settings};

use crate::setting_picker::{SettingPicker, SettingPickerEvent};

pub use typecase_agent::{
    AcpAgent, AgentCommand, AgentKind, Briefing, Chosen, Server, Setting, SettingKind,
};

/// The most agents left running at once. Past it, the one used longest ago that isn't answering is ended; its
/// conversation resumes when it's next spoken to, where the agent can resume one.
pub const MOST_RUNNING: usize = 3;

/// The most of an earlier conversation told to an agent that can't resume it.
const RECAP: usize = 20;

/// The narrowest the panel can be dragged to, and the least it leaves the rest of the window.
const NARROWEST: f32 = 260.;
const LEAVES: f32 = 320.;

/// Its own width, in rems, until it's dragged to another.
const OWN_WIDTH: f32 = 26.;

/// How long sliding in or out takes.
pub const SLIDE: Duration = Duration::from_millis(220);

/// Which side of the window the panel is on.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    #[default]
    Right,
}

/// Where the panel is, and how it's drawn there.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Place {
    pub side: Side,
    /// Over the app's view as a sidebar with rounded corners and a shadow, which slides in and out, rather than a
    /// column of the window with a border on its inner edge. The app positions it either way.
    pub floating: bool,
}

impl Place {
    /// On `side`, floating over the app's view or else docked as a column of the window.
    pub fn new(side: Side, floating: bool) -> Self {
        Self { side, floating }
    }
}

/// What the header shows to switch to the general conversation and back, while the app shows something. Whichever it
/// is, [`AgentPanel::switch_general`] does the same for the app's own key.
#[derive(Clone, Default)]
pub enum GeneralSwitch {
    /// Nothing; the app's key is the only way.
    Hidden,
    /// A button naming where it goes, with an arrow: the general conversation's name, or back to what the app shows.
    #[default]
    Arrows,
    /// One button named for the general conversation, pressed in while it's on.
    Toggle,
    /// The app's own, drawn from where things stand; the panel makes it switch when clicked.
    Custom(DrawSwitch),
}

/// How an app draws its own [`GeneralSwitch::Custom`].
pub type DrawSwitch = Rc<dyn Fn(&Switching, &mut Window, &mut App) -> AnyElement>;

/// Where things stand, for a [`GeneralSwitch::Custom`] to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Switching {
    /// On the general conversation now.
    pub general: bool,
    /// What the app shows, whose conversation it would be on otherwise.
    pub topic: String,
    /// The general conversation's name, as [`Wording::general`] says it.
    pub general_name: String,
}

/// Which way the panel is sliding, if it's floating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slide {
    In,
    Out,
}

/// Which ACP agent the app's settings name, if any.
pub type ChooseAcp = Rc<dyn Fn(&App) -> Option<AcpAgent>>;

/// What the app kept of what was chosen for each agent, from [`AgentEvent::Chose`].
pub type ChosenFor = Rc<dyn Fn(&App, AgentKind) -> Chosen>;
/// The person's own MCP servers, as the app keeps them.
pub type ReadServers = Rc<dyn Fn(&App) -> Vec<typecase_agent::Server>>;
/// The folder the agent may read in a conversation, by its topic, as the app has it: [`AgentSetup::reads`].
pub type ReadFolder = Rc<dyn Fn(&App, Option<&str>) -> Option<PathBuf>>;
/// Other apps found on this Mac, as the app knows them.
pub type ReadFound = Rc<dyn Fn(&App) -> Vec<typecase_agent::discovery::Announced>>;

/// How an app sets up its Agent panel.
#[non_exhaustive]
pub struct AgentSetup {
    pub briefing: Briefing,
    /// The app's command, by the name the agent runs it as, and the program it is, usually the app's own binary.
    /// The Pi family have only their shell, so it's linked into the folder they work in.
    pub command: Option<(String, PathBuf)>,
    /// An empty folder of the app's, where agents work, such as one in `~/Library/Caches`.
    pub folder: PathBuf,
    /// Where conversations are kept between runs, or none to keep none, as for a screenshot.
    pub conversations: Option<PathBuf>,
    /// Which agent the app's settings choose, asked as each message is sent, so a change reaches the next one.
    pub agent: Rc<dyn Fn(&App) -> AgentKind>,
    /// The ACP agent the app's settings name, for [`AgentKind::Acp`], asked as the agent is; none for an app that
    /// offers none.
    pub acp: Option<ChooseAcp>,
    /// The model and effort chosen for each agent before, as the app kept them; none for each agent's own.
    pub chosen: Option<ChosenFor>,
    /// The person's own MCP servers, as the app keeps them, given beside the app's to each agent as it starts; none
    /// for an app that offers none.
    pub servers: Option<ReadServers>,
    /// Other apps on this Mac the person hasn't answered about yet, to ask about at the top of the panel; none for an
    /// app that doesn't look.
    pub found: Option<ReadFound>,
    /// The folder each conversation's agent may read with its own tools, by the conversation's topic, asked as each
    /// message is sent; none for an app that gives none.
    pub reads: Option<ReadFolder>,
    pub wording: Wording,
    /// The line height answers are read at, as a multiple of the text size.
    pub line_height: f32,
    /// The width it starts at, in points, as it was last dragged to; none for its own, which grows with the text.
    pub width: Option<f32>,
    /// Which side it's on, and whether it floats; [`AgentPanel::set_place`] changes it.
    pub place: Place,
    /// The app's commands, which the `/` menu offers beside the panel's own and the agent's, asked as it opens.
    pub commands: Option<AppCommands>,
}

/// The most lines the `/` menu shows; typing more of a name narrows it.
const SLASH_LINES: usize = 8;

/// The key context around the input while the `/` menu is open, whose bindings win over the input's own.
const SLASH: &str = "AgentSlash";

actions!(
    agent_panel,
    [SlashUp, SlashDown, SlashChoose, SlashClose, Recall]
);

/// The key context around the input while it's empty, where ↑ brings back what you last said.
const RECALL: &str = "AgentRecall";

/// Whether the `/` menu's bindings are in, since they're bound once for the app.
struct SlashBound;

impl Global for SlashBound {}

/// Binds the `/` menu's keys over the input's, which a key handler of the panel's would never see first: the input's
/// bindings take ↑ and ↓ to move its cursor, and Return to send.
fn bind_slash(cx: &mut App) {
    if !cx.has_global::<SlashBound>() {
        cx.set_global(SlashBound);
        let within = format!("{SLASH} > Input");
        cx.bind_keys([
            KeyBinding::new("up", SlashUp, Some(&within)),
            KeyBinding::new("down", SlashDown, Some(&within)),
            KeyBinding::new("enter", SlashChoose, Some(&within)),
            KeyBinding::new("tab", SlashChoose, Some(&within)),
            KeyBinding::new("escape", SlashClose, Some(&within)),
            KeyBinding::new("up", Recall, Some(&format!("{RECALL} > Input"))),
        ]);
    }
}

/// The app's commands for the `/` menu.
pub type AppCommands = Rc<dyn Fn(&App) -> Vec<SlashCommand>>;

/// One of the app's commands, as the `/` menu offers it: typing `/summarize` and choosing it says
/// [`AgentEvent::Slash`] with its name, for the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SlashCommand {
    /// `summarize`, without the slash.
    pub name: String,
    /// What it does, in the app's own words: `Summarize the Issue`.
    pub description: String,
}

impl SlashCommand {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
        }
    }
}

/// Whose a line of the `/` menu is, which says what choosing it does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Slashed {
    /// The panel's own: a new conversation, stopping, or the general conversation and back.
    Panel(&'static str),
    /// The app's, which it's told of.
    App,
    /// The agent's, which is written into the input for the rest of the message.
    Agent,
}

/// A line of the `/` menu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SlashLine {
    name: String,
    description: String,
    whose: Slashed,
}

impl AgentSetup {
    /// A panel briefing its agents with `briefing`, working in `folder`, talking to the agent `agent` says, in
    /// `wording`. It keeps no conversations and offers no app command, ACP agent or kept choices until the methods
    /// below say otherwise, and reads answers at 1.5 lines, docked on the right at its own width.
    pub fn new(
        briefing: Briefing,
        folder: impl Into<PathBuf>,
        agent: impl Fn(&App) -> AgentKind + 'static,
        wording: Wording,
    ) -> Self {
        Self {
            briefing,
            command: None,
            folder: folder.into(),
            conversations: None,
            agent: Rc::new(agent),
            acp: None,
            chosen: None,
            servers: None,
            found: None,
            reads: None,
            wording,
            line_height: 1.5,
            width: None,
            place: Place::default(),
            commands: None,
        }
    }

    /// The app's commands, for the `/` menu.
    pub fn commands(mut self, commands: impl Fn(&App) -> Vec<SlashCommand> + 'static) -> Self {
        self.commands = Some(Rc::new(commands));
        self
    }

    /// The app's command, by the name the agent runs it as, and its program.
    pub fn command(mut self, name: impl Into<String>, program: impl Into<PathBuf>) -> Self {
        self.command = Some((name.into(), program.into()));
        self
    }

    /// Keeps conversations in `folder` between runs.
    pub fn conversations(mut self, folder: impl Into<PathBuf>) -> Self {
        self.conversations = Some(folder.into());
        self
    }

    /// The ACP agent the app's settings name, for [`AgentKind::Acp`].
    pub fn acp(mut self, acp: impl Fn(&App) -> Option<AcpAgent> + 'static) -> Self {
        self.acp = Some(Rc::new(acp));
        self
    }

    /// The person's own MCP servers, as the app keeps them, given to each agent beside the app's. Call
    /// [`AgentPanel::servers_changed`] when they change.
    pub fn servers(
        mut self,
        servers: impl Fn(&App) -> Vec<typecase_agent::Server> + 'static,
    ) -> Self {
        self.servers = Some(Rc::new(servers));
        self
    }

    /// Other apps found on this Mac that the person hasn't answered about yet
    /// ([`typecase_agent::discovery::Decisions::undecided`]). The panel asks about the first at its top, and says the
    /// answer as [`AgentEvent::Found`].
    pub fn found(
        mut self,
        found: impl Fn(&App) -> Vec<typecase_agent::discovery::Announced> + 'static,
    ) -> Self {
        self.found = Some(Rc::new(found));
        self
    }

    /// The folder the agent may read with its own tools in the conversation about a topic, or about nothing in
    /// particular (`None`), such as the checkout of the pull request it's about ([`Briefing::reads`]). It's asked as
    /// each message is sent: a conversation whose folder has changed since its agent started, as when a pull request
    /// has a new head and so a new checkout, starts it again, going on with its session.
    pub fn reads(
        mut self,
        reads: impl Fn(&App, Option<&str>) -> Option<PathBuf> + 'static,
    ) -> Self {
        self.reads = Some(Rc::new(reads));
        self
    }

    /// The model and effort the app kept for each agent, from [`AgentEvent::Chose`].
    pub fn chosen(mut self, chosen: impl Fn(&App, AgentKind) -> Chosen + 'static) -> Self {
        self.chosen = Some(Rc::new(chosen));
        self
    }

    /// Reads answers at `line_height`, a multiple of the text size.
    pub fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height;
        self
    }

    /// Starts at `width` points, as it was last dragged to; none for its own.
    pub fn width(mut self, width: Option<f32>) -> Self {
        self.width = width;
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }
}

/// What the panel says that's about the app, and how its own words are translated.
#[non_exhaustive]
pub struct Wording {
    /// The input's placeholder, such as "Ask about this pull request…".
    pub placeholder: String,
    /// The title of the conversation about nothing in particular, such as "All pull requests".
    pub general: String,
    /// Shown in an empty conversation, with `%{agent}` the agent's name and `%{topic}` what it's about.
    pub empty_topic: String,
    /// Shown in the empty conversation about nothing in particular, with `%{agent}`.
    pub empty_general: String,
    /// The header while the agent answers, naming the app's key to stop it, such as "Answering… ⌘. stops".
    pub answering: String,
    /// Translates the panel's own words, given in English with `%{name}` where something goes, which the panel fills
    /// after. [`Wording::english`] leaves them as they are.
    pub translate: Rc<dyn Fn(&str) -> String>,
}

impl Wording {
    /// Translates the panel's own words with `translate`, given each in English with `%{name}` where something goes.
    pub fn translated(mut self, translate: impl Fn(&str) -> String + 'static) -> Self {
        self.translate = Rc::new(translate);
        self
    }

    /// The panel's words in English, with the app's.
    pub fn english(
        placeholder: impl Into<String>,
        general: impl Into<String>,
        empty_topic: impl Into<String>,
        empty_general: impl Into<String>,
        answering: impl Into<String>,
    ) -> Wording {
        Wording {
            placeholder: placeholder.into(),
            general: general.into(),
            empty_topic: empty_topic.into(),
            empty_general: empty_general.into(),
            answering: answering.into(),
            translate: Rc::new(str::to_string),
        }
    }

    /// `english`, translated, with each `(name, value)` put in.
    fn say(&self, english: &str, values: &[(&str, &str)]) -> String {
        fill(&(self.translate)(english), values)
    }
}

/// `text` as Markdown that shows it as it was written, for what's drawn with the kit's text view only so it can be
/// selected: every punctuation mark escaped, and each line break kept.
fn literally(text: &str) -> String {
    text.lines()
        .map(|line| {
            line.chars().fold(String::new(), |mut out, c| {
                if c.is_ascii_punctuation() {
                    out.push('\\');
                }
                out.push(c);
                out
            })
        })
        .collect::<Vec<_>>()
        .join("  \n")
}

fn fill(text: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(text.to_string(), |text, (name, value)| {
        text.replace(&format!("%{{{name}}}"), value)
    })
}

/// What the panel asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// A link in an answer to something of the app's, such as `redpen:note/12`. Links to the web open by themselves.
    Link(SharedString),
    /// Dragged to a new width, or back to its own with none, for the app to keep.
    Resized(Option<f32>),
    /// A model or effort was chosen for `agent`, for the app to keep and give again through [`AgentSetup::chosen`].
    Chose { agent: AgentKind, chosen: Chosen },
    /// An agent was chosen from the header's menu, which [`AgentPanel::offer_agents`] shows, for the app to keep, so
    /// [`AgentSetup::agent`] gives it from the next message on.
    ChoseAgent(AgentKind),
    /// It finished sliding out after [`AgentPanel::slide_out`], or was docked and went at once, so the app can stop
    /// drawing it.
    SlidOut,
    /// One of the app's commands was chosen from the `/` menu, by its [`SlashCommand::name`], for the app to do.
    Slash(String),
    /// The agent finished answering in the conversation about this topic, or about nothing in particular, while
    /// another was showing, for the app to say so.
    Answered(Option<String>),
    /// The person answered about another app found on this Mac ([`AgentSetup::found`]): whether the agent may use
    /// its tools, for the app to keep as [`typecase_agent::discovery::Decisions`].
    Found {
        id: String,
        answer: typecase_agent::discovery::Answer,
    },
}

/// What's been said in a conversation, in order. A conversation is only added to, never edited or trimmed: the
/// panel keys each message's element by its index, which would then name another message's.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    You(String),
    Agent(String),
    /// Its thinking before it answers, folded away. It isn't kept in the conversation's file.
    Thought(String),
    Tool {
        id: String,
        name: String,
        input: String,
        state: ToolState,
    },
    Failed(String),
}

/// Where a tool call has got to, as its agent says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolState {
    Running,
    Done,
    Failed,
}

/// An agent's process, while it runs. Dropping it ends the agent.
struct Running {
    kind: AgentKind,
    /// What it's called, an ACP agent by its own name.
    label: String,
    talk: Talk,
    /// Which start of the agent this is, so the end of one that's been replaced isn't taken for the new one's.
    start: u64,
    /// The folder it was given to read, so it's started again when the conversation's changes.
    reads: Option<PathBuf>,
    child: Child,
    stdin: ChildStdin,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Thread {
    /// Puts what was queued in the conversation, unanswered, so it can be said again: as after Stop, or the agent
    /// ending.
    fn unqueue_all(&mut self) {
        self.said.extend(
            self.waiting
                .drain(..)
                .map(|(_, message)| Said::You(message)),
        );
    }
}

/// A conversation, with an agent of its own.
#[derive(Default)]
struct Thread {
    said: Vec<Said>,
    running: Option<Running>,
    /// Waiting for the agent to finish answering.
    busy: bool,
    /// How much of its agent's context the conversation fills, and how much it holds, in tokens, as last said.
    context: Option<u64>,
    window: Option<u64>,
    /// Messages sent while it was answering, each said in turn once it's done, and shown apart until then, so an
    /// answer coming in isn't split by them. Each is numbered by `queued`, which keys its element and takes it back.
    waiting: VecDeque<(u64, String)>,
    queued: u64,
    /// It finished answering while another conversation showed, and hasn't been looked at since.
    unseen: bool,
    /// The agent's session for this conversation, and which agent it's with.
    session: Option<(AgentKind, Session)>,
    /// Lines the agent wrote on stderr lately, to say why it stopped if it does.
    complaints: Arc<Mutex<String>>,
    /// When it was last spoken to, by the panel's count of messages.
    used: u64,
    /// How much of `said` is in its file.
    saved: usize,
    /// Its file couldn't be written, which has been said once.
    unkept: bool,
    /// What its ACP agent lets be chosen, as it last said.
    settings: Vec<Setting>,
    /// Its agent was chosen something it takes only on starting, so it's started again for the next message.
    stale: bool,
    /// Choices made before its ACP agent started, as `(setting, value)`, sent once the agent says what it offers.
    pending: Vec<(String, String)>,
    /// The commands its ACP agent takes, as it last said, for the `/` menu.
    commands: Vec<AgentCommand>,
    /// Tasks in its answers ticked or unticked since its agent was last spoken to, for the next message to tell it:
    /// each as the answer's index, where its box is, whether it's ticked now, and the task.
    ticks: Vec<Tick>,
}

/// A task ticked or unticked in an answer: the answer's index in the conversation, where its box is, whether it's
/// ticked now, and the task.
type Tick = (usize, usize, bool, String);

/// A conversation's topic, as the app names it, or none for nothing in particular.
type Topic = Option<String>;

/// What dragging the panel's edge carries, and draws as nothing, since the edge itself follows the pointer.
#[derive(Clone)]
struct Resize;

impl Render for Resize {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub struct AgentPanel {
    /// Where you type, for the app to focus.
    pub input: Entity<TextareaState>,
    setup: AgentSetup,
    threads: HashMap<Topic, Thread>,
    /// What the app is showing, whose conversation shows.
    looking_at: Topic,
    /// What the app said it's showing, which the conversation is about unless `general` is on.
    app_topic: Topic,
    /// On the conversation about nothing in particular while the app shows something, until switched back.
    general: bool,
    /// Counts messages sent and agents started, to order conversations by use and tell starts apart.
    clock: u64,
    scroll: ScrollHandle,
    width: Option<f32>,
    /// What's been chosen for each agent while the panel's open, over what the app kept.
    chosen: HashMap<AgentKind, Chosen>,
    /// The models Pi and Pi in Go list, once they've been started.
    models: HashMap<AgentKind, Vec<String>>,
    /// Whether Pi and Pi in Go, once started, have MCP built in, which says how they reach the app's tools.
    builtin_mcp: HashMap<AgentKind, bool>,
    /// What each agent offers, asked before a conversation with it starts, by [`AgentPanel::agent_key`]. An agent that
    /// couldn't be asked offers nothing, so it isn't asked again and again.
    offered: HashMap<String, Vec<Setting>>,
    /// Agents being asked now, by the same key.
    asking: HashSet<String>,
    /// The header's picker for each setting shown, by the setting's id.
    pickers: HashMap<String, (Entity<SettingPicker>, Subscription)>,
    place: Place,
    general_switch: GeneralSwitch,
    /// Apps found that the person said not now to, not asked about again while the app runs.
    not_now: HashSet<String>,
    /// Runs of tool calls opened to show each, by their conversation and the index of the first in it, which stays
    /// the same as the run grows.
    tools_open: HashSet<(Topic, usize)>,
    /// The agent's name in the header is a menu of the agents to choose from.
    offer_agents: bool,
    /// Which way it last slid, and how many slides there have been, so each plays once.
    slide: Option<(Slide, u64)>,
    _slid: Option<Task<()>>,
    _input: Subscription,
    /// The line of the `/` menu that Return chooses, and what the input said when Escape closed it, which keeps it
    /// closed until the input changes.
    slash_at: usize,
    slash_closed: Option<String>,
    /// What the input said when the menu last followed it.
    slash_text: String,
    /// Runs [`AgentPanel::sync`] whenever the panel changes.
    _synced: Subscription,
}

impl EventEmitter<AgentEvent> for AgentPanel {}

impl AgentPanel {
    pub fn new(setup: AgentSetup, window: &mut Window, cx: &mut Context<Self>) -> Self {
        bind_slash(cx);
        let placeholder = setup.wording.placeholder.clone();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(placeholder)
        });
        let typed = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            // The `/` menu follows what's typed, from its first line. The input says it changed when only its cursor
            // moved, as ↓ moves it, so only new text starts the menu again.
            if let InputEvent::Change = event {
                let text = input.read(cx).value().to_string();
                if text != this.slash_text {
                    this.slash_at = 0;
                    if this.slash_closed.as_deref() != Some(text.as_str()) {
                        this.slash_closed = None;
                    }
                    this.slash_text = text;
                    cx.notify();
                }
            }
            if let InputEvent::PressEnter { shift: false, .. } = event {
                let text = input.read(cx).value().trim().to_string();
                // While the agent answers, it's queued, and said when the agent is done.
                if text.is_empty() {
                    return;
                }
                input.update(cx, |input, cx| input.set_value("", window, cx));
                this.send(text, cx);
            }
        });
        let place = setup.place;
        // What the header offers follows the panel's state, kept in step here rather than as it's drawn.
        let synced = cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.sync(window, cx)
        });
        cx.defer_in(window, |this, window, cx| this.sync(window, cx));
        AgentPanel {
            input,
            width: setup.width,
            setup,
            threads: HashMap::new(),
            looking_at: None,
            app_topic: None,
            general: false,
            clock: 0,
            scroll: ScrollHandle::new(),
            chosen: HashMap::new(),
            models: HashMap::new(),
            builtin_mcp: HashMap::new(),
            offered: HashMap::new(),
            asking: HashSet::new(),
            pickers: HashMap::new(),
            place,
            general_switch: GeneralSwitch::default(),
            tools_open: HashSet::new(),
            not_now: HashSet::new(),
            offer_agents: false,
            slide: None,
            _slid: None,
            _input: typed,
            slash_at: 0,
            slash_closed: None,
            slash_text: String::new(),
            _synced: synced,
        }
    }

    /// Tells it the app's agent, or the ACP agent its settings name, has changed, as after keeping
    /// [`AgentEvent::ChoseAgent`] or saving its settings. It reads [`AgentSetup::agent`] and [`AgentSetup::acp`] again,
    /// asks the agent what it offers, and shows that in the header.
    pub fn agent_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Tells it the person's own MCP servers ([`AgentSetup::servers`]) have changed. Each agent running is started
    /// again at its next message, going on with its session, so it's given them as they are now.
    pub fn servers_changed(&mut self, cx: &mut Context<Self>) {
        for thread in self.threads.values_mut() {
            if thread.running.is_some() {
                thread.stale = true;
            }
        }
        cx.notify();
    }

    /// Keeps the header in step with the agent: asks it what it offers if that isn't known yet, and makes a picker for
    /// each model and effort setting it has, dropping those it no longer has. Runs whenever the panel changes.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = (self.setup.agent)(cx);
        self.ask_offered(kind, cx);
        let shown = self.shown_settings(kind, cx);
        let before = self.pickers.len();
        self.pickers
            .retain(|id, _| shown.iter().any(|setting| setting.id == *id));
        let mut changed = self.pickers.len() != before;
        for setting in shown {
            if self
                .pickers
                .get(&setting.id)
                .is_some_and(|(picker, _)| picker.read(cx).setting() == &setting)
            {
                continue;
            }
            self.make_picker(setting, kind, window, cx);
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    /// The settings the header has a picker for: the agent's model and effort, where it offers a choice.
    fn shown_settings(&self, kind: AgentKind, cx: &App) -> Vec<Setting> {
        self.settings(kind, cx)
            .into_iter()
            .filter(|setting| matches!(setting.kind, SettingKind::Model | SettingKind::Effort))
            .filter(|setting| !setting.choices.is_empty())
            .collect()
    }

    /// Moves it to another side, or between docked and floating.
    pub fn set_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    /// Slides it in from its side, if it floats. The app starts drawing it first.
    pub fn slide_in(&mut self, cx: &mut Context<Self>) {
        self._slid = None;
        let slides = self.slide.map_or(0, |(_, slides)| slides + 1);
        self.slide = (self.place.floating && !cx.reduce_motion()).then_some((Slide::In, slides));
        cx.notify();
    }

    /// Slides it out to its side, if it floats, and then says [`AgentEvent::SlidOut`]; docked, it says so at once.
    /// Its conversations and their agents stay, for when it's back.
    pub fn slide_out(&mut self, cx: &mut Context<Self>) {
        if !self.place.floating || cx.reduce_motion() {
            self.slide = None;
            cx.emit(AgentEvent::SlidOut);
            return cx.notify();
        }
        let slides = self.slide.map_or(0, |(_, slides)| slides + 1);
        self.slide = Some((Slide::Out, slides));
        self._slid = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLIDE).await;
            let _ = this.update(cx, |this, cx| {
                this.slide = None;
                cx.emit(AgentEvent::SlidOut);
            });
        }));
        cx.notify();
    }

    /// Where it is, and how it's drawn there.
    pub fn place(&self) -> Place {
        self.place
    }

    /// Shows the conversation about `topic`, or the one about nothing in particular, scrolled to its end. The app can
    /// call it as it draws: it asks to be drawn again only when the conversation showing changes.
    /// While [`AgentPanel::switch_general`] has it on the general conversation, that one shows instead.
    pub fn look_at(&mut self, topic: Option<String>, cx: &mut Context<Self>) {
        self.app_topic = topic;
        let topic = if self.general {
            None
        } else {
            self.app_topic.clone()
        };
        // Read now, so what was said before shows, and it's been seen.
        self.thread(&topic).unseen = false;
        if self.looking_at != topic {
            self.looking_at = topic;
            self.scroll.scroll_to_bottom();
            cx.notify();
        }
    }

    /// Switches between the conversation about what the app shows and the one about nothing in particular, as the
    /// button in the header does. The general one stays until switched back, whatever the app shows meanwhile.
    pub fn switch_general(&mut self, cx: &mut Context<Self>) {
        self.general = !self.general;
        self.look_at(self.app_topic.clone(), cx);
        cx.notify();
    }

    /// Makes the agent's name in the header a menu of the agents, so one can be chosen there. Choosing says
    /// [`AgentEvent::ChoseAgent`], and the app keeps it. An ACP agent is offered by the name the app's settings give it.
    pub fn offer_agents(&mut self, offer: bool, cx: &mut Context<Self>) {
        self.offer_agents = offer;
        cx.notify();
    }

    /// What tells one agent's offer from another's: its kind, and an ACP agent's command, which can change.
    fn agent_key(&self, kind: AgentKind, cx: &App) -> String {
        match self.acp_agent(kind, cx) {
            Some(acp) => format!("{kind:?} {} {}", acp.command, acp.args.join(" ")),
            None => format!("{kind:?}"),
        }
    }

    /// Asks `kind` what it offers, off the main thread, if it isn't known: an ACP agent by starting it, Pi and Pi in
    /// Go for their models. Claude Code's are known already.
    fn ask_offered(&mut self, kind: AgentKind, cx: &mut Context<Self>) {
        let key = self.agent_key(kind, cx);
        let known = match kind {
            AgentKind::Claude => true,
            AgentKind::Pi | AgentKind::Pig => self.models.contains_key(&kind),
            AgentKind::Omp | AgentKind::Acp => self.offered.contains_key(&key),
        };
        // A test's panel never starts the agents installed where it runs.
        if known || cfg!(test) || !self.asking.insert(key.clone()) {
            return;
        }
        let acp = self.acp_agent(kind, cx);
        let folder = self.setup.folder.clone();
        let chosen = self.chosen_for(kind, cx);
        let asked = cx.background_spawn(async move {
            let search = path::search_path(&folder.join("bin"));
            if !kind.speaks_acp() {
                let models = path::find(kind.program(), &search)
                    .map(|program| path::models(&program, &search))
                    .unwrap_or_default();
                return Err(models);
            }
            Ok(
                typecase_agent::offered(kind, acp.as_ref(), &folder, &search, &chosen)
                    .unwrap_or_default(),
            )
        });
        cx.spawn(async move |this, cx| {
            let asked = asked.await;
            let _ = this.update(cx, |this, cx| {
                this.asking.remove(&key);
                match asked {
                    Ok(offered) => {
                        this.offered.insert(key, offered);
                    }
                    Err(models) => {
                        this.models.entry(kind).or_insert(models);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Makes the header's picker for `setting`, in place of one for what the agent offered before.
    fn make_picker(
        &mut self,
        setting: Setting,
        kind: AgentKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // An ACP agent says its own choice; the others can be left to theirs.
        let own = (!kind.speaks_acp()).then(|| self.setup.wording.say("Default", &[]));
        let picker = cx.new(|cx| SettingPicker::new(setting.clone(), own, window, cx));
        let chose = cx.subscribe(&picker, move |this, _, event: &SettingPickerEvent, cx| {
            let SettingPickerEvent::Chose(value) = event;
            this.choose(&setting, value.clone(), cx);
        });
        let id = picker.read(cx).setting().id.clone();
        self.pickers.insert(id, (picker, chose));
    }

    /// The agent's name in the header, as a menu of the agents if they're offered.
    fn agent_name(&self, kind: AgentKind, label: String, cx: &mut Context<Self>) -> AnyElement {
        if !self.offer_agents {
            return label.into_any_element();
        }
        let view = cx.entity();
        let names: Vec<(AgentKind, String)> = AgentKind::ALL
            .iter()
            .map(|&each| (each, self.label(each, cx)))
            .collect();
        Button::new("agent-kind")
            .ghost()
            .xsmall()
            .label(label)
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for (each, name) in &names {
                    let (view, each) = (view.clone(), *each);
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(each == kind)
                            .on_click(move |_, _, cx| {
                                view.update(cx, |_, cx| cx.emit(AgentEvent::ChoseAgent(each)));
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    /// Chooses what the header shows to switch to the general conversation and back.
    pub fn set_general_switch(&mut self, switch: GeneralSwitch, cx: &mut Context<Self>) {
        self.general_switch = switch;
        cx.notify();
    }

    /// Whether it's on the general conversation by [`AgentPanel::switch_general`].
    pub fn on_general(&self) -> bool {
        self.general
    }

    /// Starts a message with `text`, for you to finish.
    pub fn draft(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.input.read(cx).focus_handle(cx).focus(window, cx);
    }

    /// Whether the conversation showing is waiting on its agent.
    pub fn busy(&self) -> bool {
        self.threads
            .get(&self.looking_at)
            .is_some_and(|thread| thread.busy)
    }

    /// What the `/` menu offers for what's typed: the panel's own, the app's and the agent's whose names begin with
    /// it. Nothing unless the input is a `/` and a name still being typed, or Escape closed the menu on it.
    fn slash_lines(&self, cx: &App) -> Vec<SlashLine> {
        let text = self.input.read(cx).value().to_string();
        let Some(typed) = text.strip_prefix('/') else {
            return Vec::new();
        };
        if typed.contains(char::is_whitespace)
            || self.slash_closed.as_deref() == Some(text.as_str())
        {
            return Vec::new();
        }
        let say = |english: &str| self.setup.wording.say(english, &[]);
        let general = self.setup.wording.general.clone();
        let panel = [
            ("new", say("Start a new conversation")),
            ("stop", say("Stop the agent answering")),
            (
                "all",
                say("Switch to %{general} and back").replace("%{general}", &general),
            ),
        ]
        .into_iter()
        .map(|(name, description)| SlashLine {
            name: name.to_string(),
            description,
            whose: Slashed::Panel(name),
        });
        let app = self
            .setup
            .commands
            .as_ref()
            .map(|commands| commands(cx))
            .unwrap_or_default()
            .into_iter()
            .map(|command| SlashLine {
                name: command.name,
                description: command.description,
                whose: Slashed::App,
            });
        let agent = self
            .threads
            .get(&self.looking_at)
            .map(|thread| thread.commands.clone())
            .unwrap_or_default()
            .into_iter()
            .map(|command| SlashLine {
                description: match &command.hint {
                    Some(hint) => format!("{} ({hint})", command.description),
                    None => command.description,
                },
                name: command.name,
                whose: Slashed::Agent,
            });
        let typed = typed.to_lowercase();
        // The app's come first, as the commands it gives are its own; then the panel's, then the agent's.
        app.chain(panel)
            .chain(agent)
            .filter(|line| line.name.to_lowercase().starts_with(&typed))
            .take(SLASH_LINES)
            .collect()
    }

    /// The `/` menu's keys while it's open, which [`SLASH`] binds over the input's: ↑ and ↓ move, Return and Tab
    /// choose, Escape closes it.
    fn slash_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let lines = self.slash_lines(cx);
        if lines.is_empty() {
            return;
        }
        let at = self.slash_at.min(lines.len() - 1);
        match key {
            "up" => self.slash_at = at.checked_sub(1).unwrap_or(lines.len() - 1),
            "down" => self.slash_at = (at + 1) % lines.len(),
            "enter" => self.choose_slash(lines[at].clone(), window, cx),
            _ => self.slash_closed = Some(self.input.read(cx).value().to_string()),
        }
        cx.notify();
    }

    /// Does what a line of the `/` menu says: the panel's own at once, the app's by telling it, and the agent's by
    /// writing it into the input for the rest of the message.
    fn choose_slash(&mut self, line: SlashLine, window: &mut Window, cx: &mut Context<Self>) {
        let written = match &line.whose {
            Slashed::Agent => format!("/{} ", line.name),
            _ => String::new(),
        };
        self.input
            .update(cx, |input, cx| input.set_value(written, window, cx));
        self.slash_at = 0;
        match line.whose {
            Slashed::Panel("new") => self.clear(cx),
            Slashed::Panel("stop") => self.stop(cx),
            Slashed::Panel(_) => self.switch_general(cx),
            Slashed::App => cx.emit(AgentEvent::Slash(line.name)),
            Slashed::Agent => {}
        }
        cx.notify();
    }

    /// Sends `message` in the conversation showing.
    pub fn send(&mut self, message: String, cx: &mut Context<Self>) {
        self.send_in(self.looking_at.clone(), message, cx);
    }

    /// Sends `message` in the conversation about `topic`, whether or not it's showing, naming the topic for the agent.
    /// While its agent is answering, it waits its turn.
    pub fn send_in(&mut self, topic: Option<String>, message: String, cx: &mut Context<Self>) {
        if topic == self.looking_at {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
        let thread = self.thread(&topic);
        if thread.busy {
            thread.queued += 1;
            let number = thread.queued;
            thread.waiting.push_back((number, message));
            self.save_queue(&topic);
            return;
        }
        thread.said.push(Said::You(message.clone()));
        self.deliver(topic.clone(), message, cx);
        self.save(&topic);
    }

    /// Ticks or unticks the task whose box is at byte `at` of the answer at `index` in `topic`'s conversation, keeps
    /// that in the conversation's file, and notes it for the agent to hear with the next message. Ticking it back
    /// leaves nothing to tell.
    fn tick(
        &mut self,
        topic: &Topic,
        index: usize,
        at: usize,
        item: std::ops::Range<usize>,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let file = self.file(topic);
        let thread = self.thread(topic);
        let Some(Said::Agent(text)) = thread.said.get_mut(index) else {
            return;
        };
        if !transcript::tick(text, at, checked) {
            return;
        }
        let task = task(text, item);
        // Answers are kept in order, so which answer this is names it in the file, where thinking isn't kept.
        let answer = thread.said[..index]
            .iter()
            .filter(|said| matches!(said, Said::Agent(_)))
            .count();
        match thread
            .ticks
            .iter()
            .position(|tick| (tick.0, tick.1) == (index, at))
        {
            Some(again) => {
                thread.ticks.remove(again);
            }
            None => thread.ticks.push((index, at, checked, task)),
        }
        if let Some(file) = file {
            let _ = transcript::append(
                &file,
                &[Entry::Ticked {
                    answer,
                    at,
                    checked,
                }],
            );
        }
        cx.notify();
    }

    /// Writes `message` to `topic`'s agent, starting it if it isn't running, or if another agent's been chosen since.
    fn deliver(&mut self, topic: Topic, message: String, cx: &mut Context<Self>) {
        let kind = (self.setup.agent)(cx);
        self.clock += 1;
        let clock = self.clock;
        let reads = self.reads(&topic, cx);
        let thread = self.thread(&topic);
        thread.used = clock;
        if thread.stale
            || thread
                .running
                .as_ref()
                .is_some_and(|running| running.kind != kind || running.reads != reads)
        {
            thread.running = None;
            thread.stale = false;
        }
        let mut message = message;
        if self.threads[&topic].running.is_none() {
            if let Err(why) = self.start(&topic, kind, cx) {
                self.thread(&topic).said.push(Said::Failed(why));
                return;
            }
            self.end_spare(&topic);
            // An agent that can't pick up its session is told what was said before, which it doesn't remember.
            let thread = self.thread(&topic);
            let before = thread.said.len().saturating_sub(1);
            if !kind.resumes() && before > 0 {
                let earlier: Vec<Entry> = thread.said[..before].iter().filter_map(entry).collect();
                message = format!(
                    "Earlier in this conversation, which you don't remember:\n\n{}\n\nNow: {message}",
                    transcript::recap(&earlier, RECAP)
                );
            }
        }
        // What was ticked in its answers since, so it knows where the person has got to.
        let ticks = std::mem::take(&mut self.thread(&topic).ticks);
        let message = with_ticks(&message, &ticks);
        let stopped = self.setup.wording.say("The agent stopped listening", &[]);
        let thread = self.thread(&topic);
        let lines = match &mut thread.running {
            Some(running) => running.talk.say(&about(&message, topic.as_deref())),
            None => vec![],
        };
        for line in lines {
            if let Err(error) = write(thread, &line) {
                thread.running = None;
                thread
                    .said
                    .push(Said::Failed(format!("{stopped}: {error}")));
                return;
            }
        }
        thread.busy = true;
    }

    /// The folder `topic`'s agent may read, as the app says now, as an absolute path without links where it can be
    /// found.
    fn reads(&self, topic: &Topic, cx: &App) -> Option<PathBuf> {
        let folder = (self.setup.reads.as_ref()?)(cx, topic.as_deref())?;
        Some(std::fs::canonicalize(&folder).unwrap_or(folder))
    }

    /// `topic`'s conversation, read from its file the first time it's wanted.
    fn thread(&mut self, topic: &Topic) -> &mut Thread {
        let file = self.file(topic);
        self.threads
            .entry(topic.clone())
            .or_insert_with(|| load(file))
    }

    /// What's chosen for `kind`: what was chosen while the panel's been open, or else what the app kept.
    fn chosen_for(&self, kind: AgentKind, cx: &App) -> Chosen {
        self.chosen.get(&kind).cloned().unwrap_or_else(|| {
            self.setup
                .chosen
                .as_ref()
                .map(|chosen| chosen(cx, kind))
                .unwrap_or_default()
        })
    }

    /// What the agent of the conversation showing lets be chosen: what its ACP agent said, or else what Claude Code's
    /// and the Pi family's command lines take.
    fn settings(&self, kind: AgentKind, cx: &App) -> Vec<Setting> {
        if kind.speaks_acp() {
            let running = self
                .threads
                .get(&self.looking_at)
                .filter(|thread| {
                    thread
                        .running
                        .as_ref()
                        .is_some_and(|running| running.kind == kind)
                })
                .map(|thread| thread.settings.clone())
                .filter(|settings| !settings.is_empty());
            if let Some(settings) = running {
                return settings;
            }
            // Before it starts, what it said it offers when asked, with what's chosen for it now.
            let chosen = self.chosen_for(kind, cx);
            let pending = self
                .threads
                .get(&self.looking_at)
                .map(|thread| thread.pending.clone())
                .unwrap_or_default();
            let mut offered = self
                .offered
                .get(&self.agent_key(kind, cx))
                .cloned()
                .unwrap_or_default();
            for setting in &mut offered {
                let wanted = pending
                    .iter()
                    .rev()
                    .find(|(id, _)| *id == setting.id)
                    .map(|(_, value)| value.as_str())
                    .or_else(|| chosen.of(setting.kind));
                if let Some(value) = wanted
                    && setting.choices.iter().any(|choice| choice.value == value)
                {
                    setting.current = Some(value.to_string());
                }
            }
            return offered;
        }
        let models = self.models.get(&kind).cloned().unwrap_or_default();
        settings::line_settings(kind, &models, &self.chosen_for(kind, cx))
    }

    /// Chooses `value` for `setting` in the conversation showing, or the agent's own with none. An ACP agent takes it
    /// as it runs; Claude Code and the Pi family are started again with it for the next message. A model or effort is
    /// kept for the agent, for the conversations after.
    pub fn choose(&mut self, setting: &Setting, value: Option<String>, cx: &mut Context<Self>) {
        let kind = (self.setup.agent)(cx);
        if matches!(setting.kind, SettingKind::Model | SettingKind::Effort) {
            let chosen = self.chosen_for(kind, cx).with(setting.kind, value.clone());
            self.chosen.insert(kind, chosen.clone());
            cx.emit(AgentEvent::Chose {
                agent: kind,
                chosen,
            });
        }
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        let line = match (&mut thread.running, &value) {
            (Some(running), Some(value)) if running.kind == kind => {
                running.talk.choose(&setting.id, value)
            }
            _ => None,
        };
        match line {
            Some(line) => {
                if write(thread, &line).is_err() {
                    thread.running = None;
                }
            }
            // Taken on starting.
            None if !kind.speaks_acp() => thread.stale = true,
            // Sent once it's started and said what it offers, since a conversation it goes on with keeps its own.
            None => {
                if let Some(value) = value {
                    thread.pending.retain(|(id, _)| *id != setting.id);
                    thread.pending.push((setting.id.clone(), value));
                }
            }
        }
        cx.notify();
    }

    /// What the header's info icon says: how `kind`, called `label`, reaches the app's tools.
    fn connection_said(&self, kind: AgentKind, label: &str) -> String {
        let server = &self.setup.briefing.server.name;
        let command = self
            .setup
            .command
            .as_ref()
            .map_or("", |(name, _)| name.as_str());
        let values = [("agent", label), ("server", server), ("command", command)];
        let wording = &self.setup.wording;
        match reaches(kind, self.builtin_mcp.get(&kind).copied()) {
            Reaches::Mcp => wording.say(
                "%{agent} reaches the tools through the app's MCP server, %{server}.",
                &values,
            ),
            Reaches::Command => wording.say(
                "This %{agent} has no MCP built in, so it reaches the tools by running the app's command, %{command}, the only one it may run.",
                &values,
            ),
            Reaches::Either => wording.say(
                "%{agent} reaches the tools through the app's MCP server, %{server}, if it has MCP built in, or else by running the app's command, %{command}. Which is decided when it starts.",
                &values,
            ),
            Reaches::Acp => wording.say(
                "%{agent} is spoken to over the Agent Client Protocol (ACP), which hands it the app's MCP server, %{server}, for the tools.",
                &values,
            ),
        }
    }

    /// The ACP agent the app's settings name, if `kind` is one.
    fn acp_agent(&self, kind: AgentKind, cx: &App) -> Option<AcpAgent> {
        if kind != AgentKind::Acp {
            return None;
        }
        self.setup.acp.as_ref().and_then(|acp| acp(cx))
    }

    /// What `kind` is called: an ACP agent by the name it's given.
    fn label(&self, kind: AgentKind, cx: &App) -> String {
        self.acp_agent(kind, cx)
            .map_or_else(|| kind.label().to_string(), |acp| acp.label)
    }

    /// Where `topic`'s conversation is kept, if conversations are.
    fn file(&self, topic: &Topic) -> Option<PathBuf> {
        let folder = self.setup.conversations.as_ref()?;
        Some(transcript::file(folder, topic.as_deref()))
    }

    /// Keeps `topic`'s queue beside its conversation, so what was waiting is still there after a quit.
    fn save_queue(&mut self, topic: &Topic) {
        let Some(file) = self.file(topic) else {
            return;
        };
        let queued: Vec<String> = self.threads.get(topic).map_or_else(Vec::new, |thread| {
            thread
                .waiting
                .iter()
                .map(|(_, text)| text.clone())
                .collect()
        });
        // A folder that can't be written is said once, by the conversation's own saving, so it isn't again here.
        let _ = transcript::write_queue(&file, &queued);
    }

    /// Says the first message queued in the conversation showing now, as when a queue kept from before is waiting
    /// on an agent that isn't answering.
    fn send_waiting(&mut self, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        if thread.busy {
            return;
        }
        let Some((_, message)) = thread.waiting.pop_front() else {
            return;
        };
        thread.said.push(Said::You(message.clone()));
        self.deliver(topic.clone(), message, cx);
        self.save(&topic);
        self.save_queue(&topic);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Adds to `topic`'s file what's been said since it was last saved, except an answer still arriving. If it can't
    /// be written, the conversation says so once.
    fn save(&mut self, topic: &Topic) {
        let file = self.file(topic);
        let unkept = self
            .setup
            .wording
            .say("This conversation can't be kept", &[]);
        let Some(thread) = self.threads.get_mut(topic) else {
            return;
        };
        let end = match thread.said.last() {
            Some(Said::Agent(_)) if thread.busy => thread.said.len() - 1,
            _ => thread.said.len(),
        };
        if end <= thread.saved {
            return;
        }
        let entries: Vec<Entry> = thread.said[thread.saved..end]
            .iter()
            .filter_map(entry)
            .collect();
        thread.saved = end;
        if let Some(file) = file
            && let Err(error) = transcript::append(&file, &entries)
            && !thread.unkept
        {
            thread.unkept = true;
            thread.said.push(Said::Failed(format!("{unkept}: {error}")));
        }
    }

    /// Ends the agents past [`MOST_RUNNING`], those used longest ago first, leaving `keep`'s and any answering.
    fn end_spare(&mut self, keep: &Topic) {
        let mut idle: Vec<(u64, Topic)> = self
            .threads
            .iter()
            .filter(|(topic, thread)| thread.running.is_some() && !thread.busy && *topic != keep)
            .map(|(topic, thread)| (thread.used, topic.clone()))
            .collect();
        let running = self
            .threads
            .values()
            .filter(|thread| thread.running.is_some())
            .count();
        idle.sort();
        for (_, topic) in idle.into_iter().take(running.saturating_sub(MOST_RUNNING)) {
            self.thread(&topic).running = None;
        }
    }

    /// Stops the agent answering in the conversation showing. Claude Code has no way to be stopped short, so it's
    /// ended, and resumed at the next message.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let stopped = self.setup.wording.say("Stopped.", &[]);
        let thread = self.thread(&topic);
        if !thread.busy {
            return;
        }
        match thread
            .running
            .as_mut()
            .and_then(|running| running.talk.stop())
        {
            Some(line) => {
                let _ = write(thread, &line);
            }
            None => {
                thread.running = None;
                thread.said.push(Said::Failed(stopped));
            }
        }
        thread.busy = false;
        thread.unqueue_all();
        self.save(&topic);
        self.save_queue(&topic);
        cx.notify();
    }

    /// Takes back the message queued as `number` in the conversation showing, before it's said.
    pub fn unqueue(&mut self, number: u64, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        thread.waiting.retain(|(queued, _)| *queued != number);
        self.save_queue(&topic);
        cx.notify();
    }

    /// Takes the message queued as `number` back into the box to change, before what's there already.
    fn edit_queued(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        let Some(at) = thread
            .waiting
            .iter()
            .position(|(queued, _)| *queued == number)
        else {
            return;
        };
        let (_, text) = thread.waiting.remove(at).expect("just found");
        self.save_queue(&topic);
        let typed = self.input.read(cx).value().trim().to_string();
        let text = if typed.is_empty() {
            text
        } else {
            format!("{text}\n\n{typed}")
        };
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    /// Puts what you last said in the conversation showing back in the box, as ↑ does in an empty one.
    fn recall(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.threads.get(&self.looking_at).and_then(|thread| {
            thread.said.iter().rev().find_map(|said| match said {
                Said::You(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(text) = last {
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    /// Forgets the conversation showing, and ends its agent, so the next message starts a new one. Its file is put
    /// aside, not deleted, so it can still be read.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.threads.remove(&self.looking_at);
        if let Some(file) = self.file(&self.looking_at) {
            let _ = transcript::put_aside(&file, SystemTime::now());
            let _ = transcript::write_queue(&file, &[]);
        }
        // Read again, it's empty, rather than read when it's next drawn.
        self.threads
            .insert(self.looking_at.clone(), Thread::default());
        cx.notify();
    }

    /// Starts `kind` for `topic`'s conversation in the app's folder, in the conversation's session, and listens to it
    /// until it ends. Says why it couldn't.
    fn start(
        &mut self,
        topic: &Topic,
        kind: AgentKind,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let folder = self.setup.folder.clone();
        if let Some((name, binary)) = &self.setup.command {
            path::link_command(&folder, name, binary)
                .map_err(|error| format!("{}: {error}", folder.display()))?;
        } else {
            std::fs::create_dir_all(&folder)
                .map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        // The other apps' command lines beside the app's own, for an agent with a shell.
        let others: Vec<(String, PathBuf)> = self
            .setup
            .servers
            .as_ref()
            .map(|servers| servers(cx))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|server| Some((server.cli?, PathBuf::from(server.command))))
            .filter(|(_, program)| program.is_absolute())
            .collect();
        for (name, program) in &others {
            // One that can't be linked is left out: its MCP server still reaches the agent.
            let _ = path::link_command(&folder, name, program);
        }
        let search = path::search_path(&folder.join("bin"));
        let acp = self.acp_agent(kind, cx);
        let (name, label) = match &acp {
            Some(acp) => (acp.command.clone(), acp.label.clone()),
            None if kind == AgentKind::Acp => {
                return Err(self
                    .setup
                    .wording
                    .say("Choose the ACP agent to run in Settings", &[]));
            }
            None => (kind.program().to_string(), kind.label().to_string()),
        };
        let program = path::find(&name, &search).ok_or_else(|| {
            self.setup.wording.say(
                "%{program} isn't installed, or isn't on your shell's PATH",
                &[("program", &name)],
            )
        })?;
        // ACP asks for where the agent works as an absolute path.
        let cwd = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
        let mut briefing = briefed(&self.setup.briefing);
        if let Some(servers) = &self.setup.servers {
            briefing = briefing.with_servers(servers(cx));
        }
        // The agent still works in the app's folder, where Pi's project file is; only an ACP agent works in this one.
        let reads = self.reads(topic, cx);
        if let Some(folder) = &reads {
            briefing = briefing.reads(folder.clone());
        }
        // Pi and Pi in Go with MCP built in are given the app's server in a project file of the folder's, made each start
        // so it names the app as it is now.
        let mcp = matches!(kind, AgentKind::Pi | AgentKind::Pig)
            && path::has_builtin_mcp(&program, &search);
        // A Pi without MCP works through its shell, so it's told the other apps' commands are there too.
        if matches!(kind, AgentKind::Pi | AgentKind::Pig) && !mcp && !others.is_empty() {
            let names: Vec<&str> = others.iter().map(|(name, _)| name.as_str()).collect();
            briefing.prompt.push_str(&format!(
                "\n\nThe person's other apps' commands are on your PATH too, each saying what it does with --help: {}.",
                names.join(", ")
            ));
        }
        let chosen = self.chosen_for(kind, cx);
        if matches!(kind, AgentKind::Pi | AgentKind::Pig) {
            self.builtin_mcp.insert(kind, mcp);
        }
        if matches!(kind, AgentKind::Pi | AgentKind::Pig) && !self.models.contains_key(&kind) {
            self.models.insert(kind, path::models(&program, &search));
        }
        if mcp && let Some((file, config)) = kind.project_mcp(&briefing, &label) {
            let file = folder.join(file);
            file.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, config))
                .map_err(|error| format!("{}: {error}", file.display()))?;
        }
        let file = self.file(topic);
        self.clock += 1;
        let start = self.clock;
        let thread = self.thread(topic);
        // A session is the agent's own, so a conversation that changes agent starts a new one. An ACP agent names its
        // own, which is kept when it does.
        if thread.session.as_ref().is_none_or(|(had, _)| *had != kind) {
            let session = Session::new();
            if let Some(file) = &file
                && kind.takes_session_id()
            {
                let _ = transcript::append(
                    file,
                    &[Entry::Session {
                        agent: kind,
                        id: session.id.clone(),
                    }],
                );
            }
            thread.session = Some((kind, session));
        }
        let Some((_, session)) = &mut thread.session else {
            unreachable!("made above");
        };
        let arguments = match &acp {
            Some(acp) => acp.args.clone(),
            None => kind.arguments(&briefing, session, mcp, &chosen),
        };
        let (talk, opening) = Talk::new(
            kind,
            &briefing,
            &label,
            session,
            &cwd.to_string_lossy(),
            &chosen,
        );
        let mut command = Command::new(&program);
        command
            .args(arguments)
            .current_dir(&folder)
            .env("PATH", &search)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(acp) = &acp {
            command.envs(&acp.env);
        }
        // So what it writes through the app's command says who wrote it, as the MCP server's does.
        if let Some(variable) = &briefing.server.agent_variable {
            command.env(variable, &label);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("{}: {error}", program.display()))?;
        session.begun = true;
        let (Some(stdin), Some(stdout), Some(mut stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(format!("{} has no pipes", program.display()));
        };

        let complaints = thread.complaints.clone();
        complaints.lock().map(|mut text| text.clear()).ok();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(read) = stderr.read(&mut buffer)
                && read > 0
            {
                if let Ok(mut text) = complaints.lock() {
                    text.push_str(&String::from_utf8_lossy(&buffer[..read]));
                    // Only the end matters, for saying why it stopped.
                    if text.len() > 4000 {
                        let cut = text.ceil_char_boundary(text.len() - 2000);
                        text.replace_range(..cut, "");
                    }
                }
            }
        });
        thread.running = Some(Running {
            kind,
            label,
            talk,
            start,
            reads,
            child,
            stdin,
        });
        for line in opening {
            write(thread, &line).map_err(|error| format!("{}: {error}", program.display()))?;
        }

        let (lines, mut heard) = unbounded::<String>();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if lines.unbounded_send(line).is_err() {
                    break;
                }
            }
        });
        let topic = topic.clone();
        cx.spawn(async move |this, cx| {
            while let Some(line) = heard.next().await {
                let heard = this.update(cx, |this, cx| this.hear(&topic, start, kind, &line, cx));
                if heard.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| this.ended(&topic, start, cx));
        })
        .detach();
        Ok(())
    }

    fn hear(
        &mut self,
        topic: &Topic,
        start: u64,
        kind: AgentKind,
        line: &str,
        cx: &mut Context<Self>,
    ) {
        let showing = *topic == self.looking_at;
        // Followed down only if it was at the bottom before this arrived: someone scrolled up to read is left there.
        let following = self.at_bottom();
        let file = self.file(topic);
        let mut finished = false;
        let Some(thread) = self.threads.get_mut(topic) else {
            return;
        };
        // An agent that's been replaced, still finishing, has nowhere to say it.
        if thread
            .running
            .as_ref()
            .is_none_or(|running| running.start != start)
        {
            return;
        }
        let heard = match &mut thread.running {
            Some(running) => running.talk.hear(line),
            None => vec![],
        };
        for heard in heard {
            match heard {
                Heard::Text(text) => match thread.said.last_mut() {
                    Some(Said::Agent(reply)) => reply.push_str(&text),
                    _ => thread.said.push(Said::Agent(text)),
                },
                Heard::Thought(text) => match thread.said.last_mut() {
                    Some(Said::Thought(thought)) => thought.push_str(&text),
                    _ => thread.said.push(Said::Thought(text)),
                },
                Heard::Tool { id, name, input } => thread.said.push(Said::Tool {
                    id,
                    name,
                    input,
                    state: ToolState::Running,
                }),
                Heard::ToolEnded { id, failed } => {
                    let call = thread.said.iter_mut().rev().find_map(|said| match said {
                        Said::Tool {
                            id: called, state, ..
                        } if *called == id => Some(state),
                        _ => None,
                    });
                    if let Some(state) = call {
                        *state = if failed {
                            ToolState::Failed
                        } else {
                            ToolState::Done
                        };
                    }
                }
                Heard::Usage { used, size } => {
                    thread.context = used.or(thread.context);
                    thread.window = size.or(thread.window);
                }
                Heard::Done => {
                    thread.busy = false;
                    finished = true;
                }
                Heard::Failed(why) => {
                    thread.busy = false;
                    finished = true;
                    thread.said.push(Said::Failed(why));
                }
                Heard::Answer(line) => {
                    let _ = write(thread, &line);
                }
                Heard::Session(id) => {
                    if let Some(file) = &file {
                        let _ = transcript::append(
                            file,
                            &[Entry::Session {
                                agent: kind,
                                id: id.clone(),
                            }],
                        );
                    }
                    thread.session = Some((kind, Session::begun(id)));
                }
                Heard::Commands(commands) => {
                    thread.commands = commands;
                }
                Heard::Settings(settings) => {
                    thread.settings = settings;
                    for (id, value) in std::mem::take(&mut thread.pending) {
                        let offered = thread.settings.iter().any(|setting| {
                            setting.id == id
                                && setting.choices.iter().any(|choice| choice.value == value)
                        });
                        let line = (thread.running.as_mut())
                            .filter(|_| offered)
                            .and_then(|running| running.talk.choose(&id, &value));
                        if let Some(line) = line {
                            let _ = write(thread, &line);
                        }
                    }
                }
            }
        }
        let next = (!thread.busy).then(|| thread.waiting.pop_front()).flatten();
        // Finished with nothing more to say while another conversation shows: it's marked, and the app told.
        let answered = finished && next.is_none() && !showing;
        if answered {
            thread.unseen = true;
        }
        let queue_moved = next.is_some();
        if let Some((_, message)) = next {
            thread.said.push(Said::You(message.clone()));
            self.deliver(topic.clone(), message, cx);
        }
        self.save(topic);
        if queue_moved {
            self.save_queue(topic);
        }
        if answered {
            cx.emit(AgentEvent::Answered(topic.clone()));
        }
        if showing && following {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    /// Whether the conversation is scrolled to its end, or near enough, or has nothing to scroll.
    fn at_bottom(&self) -> bool {
        let (offset, most) = (self.scroll.offset().y, self.scroll.max_offset().y);
        most <= px(0.) || -offset >= most - px(24.)
    }

    /// An agent's output has ended: it's stopped, whether asked to or not.
    fn ended(&mut self, topic: &Topic, start: u64, cx: &mut Context<Self>) {
        let wording = &self.setup.wording;
        let Some(thread) = self.threads.get_mut(topic) else {
            return;
        };
        // One ended to make room, for another agent, or by Stop has been said goodbye to already.
        let Some(running) = thread.running.take_if(|running| running.start == start) else {
            return;
        };
        let complaint = thread
            .complaints
            .lock()
            .map(|text| text.trim().to_string())
            .unwrap_or_default();
        let mut why = wording.say("%{agent} stopped.", &[("agent", &running.label)]);
        if !complaint.is_empty() {
            why.push_str(&format!("\n\n```\n{complaint}\n```"));
        }
        thread.said.push(Said::Failed(why));
        thread.busy = false;
        thread.unqueue_all();
        self.save(topic);
        self.save_queue(topic);
        cx.notify();
    }

    /// What the header shows to switch conversations, as [`GeneralSwitch`] says.
    fn general_switch(
        &self,
        shown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let wording = &self.setup.wording;
        let general = self.general;
        let toggle = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.switch_general(cx)
        };
        let to_general = wording.say("The conversation about everything", &[]);
        Some(match &self.general_switch {
            GeneralSwitch::Hidden => return None,
            GeneralSwitch::Arrows => {
                let (label, tooltip, icon) = if general {
                    (
                        shown,
                        wording.say("Back to this one's conversation", &[]),
                        IconName::ArrowLeft,
                    )
                } else {
                    (wording.general.clone(), to_general, IconName::ArrowRight)
                };
                Button::new("agent-switch")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(icon).xsmall())
                    .label(label)
                    .tooltip(tooltip)
                    .on_click(cx.listener(toggle))
                    .into_any_element()
            }
            GeneralSwitch::Toggle => Button::new("agent-switch")
                .ghost()
                .xsmall()
                .selected(general)
                .label(wording.general.clone())
                .tooltip(to_general)
                .on_click(cx.listener(toggle))
                .into_any_element(),
            GeneralSwitch::Custom(draw) => {
                let switching = Switching {
                    general,
                    topic: shown,
                    general_name: wording.general.clone(),
                };
                div()
                    .id("agent-switch")
                    .cursor_pointer()
                    .on_click(cx.listener(toggle))
                    .child(draw(&switching, window, cx))
                    .into_any_element()
            }
        })
    }

    /// Follows a drag of the panel's inner edge, keeping it between its narrowest and what leaves the window room.
    fn resize(&mut self, event: &DragMoveEvent<Resize>, window: &Window, cx: &mut Context<Self>) {
        let pointer = f32::from(event.event.position.x);
        let widest = (f32::from(window.viewport_size().width) - LEAVES).max(NARROWEST);
        let width = match self.place.side {
            Side::Right => f32::from(event.bounds.right()) - pointer,
            Side::Left => pointer - f32::from(event.bounds.left()),
        }
        .clamp(NARROWEST, widest);
        self.width = Some(width);
        cx.emit(AgentEvent::Resized(self.width));
        cx.notify();
    }
}

/// Writes `line` to `thread`'s agent.
fn write(thread: &mut Thread, line: &str) -> std::io::Result<()> {
    let Some(running) = &mut thread.running else {
        return Err(std::io::ErrorKind::NotConnected.into());
    };
    writeln!(running.stdin, "{line}")?;
    running.stdin.flush()
}

/// Whether `url` is for the web, which opens by itself; anything else is the app's to handle.
fn for_the_web(url: &str) -> bool {
    ["https:", "http:", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = cx.entity().downgrade();
        let shown_agent = (self.setup.agent)(cx);
        // The pickers are made by `sync`; this only shows them, in the order the agent gives its settings.
        let menus: Vec<AnyElement> = self
            .shown_settings(shown_agent, cx)
            .iter()
            .filter_map(|setting| self.pickers.get(&setting.id))
            .map(|(picker, _)| picker.clone().into_any_element())
            .collect();
        // To the general conversation and back, when the app shows something to have one about.
        let switch = self
            .app_topic
            .clone()
            .and_then(|shown| self.general_switch(shown, window, cx));
        let kind = (self.setup.agent)(cx);
        let label = self.label(kind, cx);
        let agent_name = self.agent_name(kind, label.clone(), cx);
        let slash = self.slash_lines(cx);
        let input_empty = self.input.read(cx).value().is_empty();
        let slash_open = !slash.is_empty();
        let slash_at = self.slash_at.min(slash.len().saturating_sub(1));
        let slash_menu = (!slash.is_empty()).then(|| {
            let theme = cx.theme();
            v_flex()
                .mb_1()
                .py_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .children(slash.into_iter().enumerate().map(|(row, line)| {
                    let chosen = line.clone();
                    h_flex()
                        // By its name, which is its own while the menu shows.
                        .id(SharedString::from(format!("slash-{}", line.name)))
                        .px_2()
                        .py_0p5()
                        .gap_2()
                        .cursor_pointer()
                        .when(row == slash_at, |line| line.bg(theme.accent))
                        .child(
                            div()
                                .flex_none()
                                .font_semibold()
                                .child(format!("/{}", line.name)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(line.description),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_slash(chosen.clone(), window, cx);
                        }))
                }))
        });
        let theme = cx.theme();
        let connection = self.connection_said(kind, &label);
        let connection_title = self
            .setup
            .wording
            .say("How %{agent} reaches the tools", &[("agent", &label)]);
        let wording = &self.setup.wording;
        let reading = relative(self.setup.line_height);
        let topic = self.looking_at.clone();
        let thread = self.threads.get(&topic);
        let busy = thread.is_some_and(|thread| thread.busy);
        let answered_elsewhere = self
            .threads
            .iter()
            .filter(|(other, thread)| **other != topic && thread.unseen)
            .count();
        let answering_elsewhere = self
            .threads
            .iter()
            .filter(|(other, thread)| **other != topic && thread.busy)
            .count();
        let said_list: &[Said] = thread
            .map(|thread| thread.said.as_slice())
            .unwrap_or_default();
        // Selectable, as everything in the conversation is, so a tool's input can be copied.
        let tool_line = |index: usize, name: &str, input: &str, state: ToolState| {
            let line = if input.is_empty() {
                name.to_string()
            } else {
                format!("{name} {input}")
            };
            // Where the call has got to: running while the agent's still answering, then done or failed.
            let mark = match state {
                ToolState::Running if busy => Spinner::new()
                    .xsmall()
                    .color(theme.muted_foreground)
                    .into_any_element(),
                ToolState::Failed => Icon::new(IconName::Close)
                    .xsmall()
                    .text_color(theme.danger)
                    .into_any_element(),
                ToolState::Done => Icon::new(IconName::Check)
                    .xsmall()
                    .text_color(theme.muted_foreground)
                    .into_any_element(),
                ToolState::Running => div().child("›").into_any_element(),
            };
            h_flex()
                .items_start()
                .gap_1p5()
                .text_sm()
                .font_family(theme.mono_font_family.clone())
                .text_color(theme.muted_foreground)
                .child(div().flex_none().mt_0p5().child(mark))
                .child(
                    TextView::markdown(
                        SharedString::from(format!("tool {topic:?} {index}")),
                        literally(&line),
                    )
                    .selectable(true),
                )
        };
        // Buttons that show over a message while the pointer's on it: copy it, and for yours, send it again.
        let copy_label = wording.say("Copy", &[]);
        let again_label = wording.say("Send again", &[]);
        let on_hover = |index: usize, text: &str, again: bool, message: AnyElement| {
            let group = SharedString::from(format!("said-{index}"));
            let copied = text.to_string();
            let copy = Button::new(SharedString::from(format!("agent-copy-{index}")))
                .ghost()
                .xsmall()
                .icon(IconName::Copy)
                .tooltip(copy_label.clone())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                });
            let resend = again.then(|| {
                let (panel, text) = (panel.clone(), text.to_string());
                Button::new(SharedString::from(format!("agent-again-{index}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::RotateCcw)
                    .tooltip(again_label.clone())
                    .on_click(move |_, _, cx| {
                        let text = text.clone();
                        let _ = panel.update(cx, |panel, cx| panel.send(text, cx));
                    })
            });
            div()
                .group(group.clone())
                .debug_selector(move || format!("agent-said-{index}"))
                .relative()
                .child(message)
                .child(
                    h_flex()
                        .absolute()
                        .top(rems(-0.8))
                        .right_0()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .invisible()
                        .group_hover(group, |style| style.visible())
                        .children(resend)
                        .child(copy),
                )
                .into_any_element()
        };
        let mut said: Vec<AnyElement> = Vec::new();
        let mut index = 0;
        while index < said_list.len() {
            // A run of tool calls is one line, opened with a click to show each.
            let run = said_list[index..]
                .iter()
                .take_while(|said| matches!(said, Said::Tool { .. }))
                .count();
            if run > 1 {
                let first = index;
                let tools = &said_list[first..first + run];
                let open = self.tools_open.contains(&(topic.clone(), first));
                let last_name = match &tools[run - 1] {
                    Said::Tool { name, .. } => name.as_str(),
                    _ => "",
                };
                let summary = wording.say("%{count} tool calls", &[("count", &run.to_string())]);
                let failed = tools
                    .iter()
                    .filter(|said| {
                        matches!(
                            said,
                            Said::Tool {
                                state: ToolState::Failed,
                                ..
                            }
                        )
                    })
                    .count();
                let failed = (failed > 0).then(|| {
                    div()
                        .flex_none()
                        .text_color(theme.danger)
                        .child(wording.say("%{count} failed", &[("count", &failed.to_string())]))
                });
                let key = (topic.clone(), first);
                let header = h_flex()
                    .id(SharedString::from(format!("agent-tools {topic:?} {first}")))
                    .debug_selector(move || format!("agent-tools-{first}"))
                    .gap_1()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|style| style.text_color(theme.foreground))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall(),
                    )
                    .child(summary)
                    .children(failed)
                    .when(!open, |header| {
                        header.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(theme.mono_font_family.clone())
                                .child(format!("· {last_name}")),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.tools_open.remove(&key) {
                            this.tools_open.insert(key.clone());
                        }
                        cx.notify();
                    }));
                said.push(
                    v_flex()
                        .gap_1()
                        .child(header)
                        .when(open, |run| {
                            run.children(tools.iter().enumerate().filter_map(
                                |(at, said)| match said {
                                    Said::Tool {
                                        name, input, state, ..
                                    } => Some(tool_line(first + at, name, input, *state).pl_4()),
                                    _ => None,
                                },
                            ))
                        })
                        .into_any_element(),
                );
                index += run;
                continue;
            }
            let item = &said_list[index];
            // A conversation is only ever added to, so a message's index is its number in it, and keys its element.
            said.push(match item {
                Said::Tool {
                    name, input, state, ..
                } => tool_line(index, name, input, *state).into_any_element(),
                Said::Thought(text) => {
                    // Folded to a line, which a click opens, as a run of tools is.
                    let key = (topic.clone(), index);
                    let open = self.tools_open.contains(&key);
                    let thinking = busy && index + 1 == said_list.len();
                    let label = if thinking {
                        wording.say("Thinking…", &[])
                    } else {
                        wording.say("Thought", &[])
                    };
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .id(SharedString::from(format!(
                                    "agent-thought {topic:?} {index}"
                                )))
                                .debug_selector(move || format!("agent-thought-{index}"))
                                .gap_1()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .cursor_pointer()
                                .hover(|style| style.text_color(theme.foreground))
                                .child(
                                    Icon::new(if open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .xsmall(),
                                )
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.tools_open.remove(&key) {
                                        this.tools_open.insert(key.clone());
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(open, |thought| {
                            thought.child(
                                div()
                                    .pl_4()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        TextView::markdown(
                                            SharedString::from(format!(
                                                "thought {topic:?} {index}"
                                            )),
                                            text.clone(),
                                        )
                                        .selectable(true),
                                    ),
                            )
                        })
                        .into_any_element()
                }
                Said::You(text) => on_hover(
                    index,
                    text,
                    true,
                    h_flex()
                        .justify_end()
                        .child(
                            div()
                                .max_w(relative(0.85))
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(theme.secondary)
                                .line_height(reading)
                                .child(
                                    TextView::markdown(
                                        SharedString::from(format!("you {topic:?} {index}")),
                                        literally(text),
                                    )
                                    .line_height(reading)
                                    .selectable(true),
                                ),
                        )
                        .into_any_element(),
                ),
                Said::Agent(text) => on_hover(
                    index,
                    text,
                    false,
                    rich(TextView::markdown(
                        SharedString::from(format!("agent {topic:?} {index}")),
                        text.clone(),
                    ))
                    // Code sits close in its block, a panel's width being narrow, and without the language's
                    // label, whose room in the corner left a blank line above the code.
                    .style(
                        TextViewStyle::default().code_block(
                            StyleRefinement::default()
                                .px(rems(0.75))
                                .pt(rems(0.5))
                                .pb(rems(0.5)),
                        ),
                    )
                    .code_block_actions(|_, _, _| div())
                    .line_height(reading)
                    .selectable(true)
                    // A task's box can be ticked, which the agent hears with the next message.
                    .on_task_toggle({
                        let (panel, topic) = (panel.clone(), topic.clone());
                        move |event, _, cx| {
                            let _ = panel.update(cx, |panel, cx| {
                                panel.tick(
                                    &topic,
                                    index,
                                    event.marker_range().start,
                                    event.item_range(),
                                    event.checked(),
                                    cx,
                                )
                            });
                        }
                    })
                    .on_link_click({
                        let panel = panel.clone();
                        move |url, _, _, cx| {
                            if for_the_web(url) {
                                cx.open_url(url);
                            } else {
                                let url = url.clone();
                                let _ = panel.update(cx, |_, cx| cx.emit(AgentEvent::Link(url)));
                            }
                        }
                    })
                    .into_any_element(),
                ),
                Said::Failed(why) => div()
                    .text_color(theme.danger)
                    .child(
                        TextView::markdown(
                            SharedString::from(format!("failed {topic:?} {index}")),
                            why.clone(),
                        )
                        .selectable(true),
                    )
                    .into_any_element(),
            });
            index += 1;
        }
        // Scrolled up from the end, a button goes back down to it, and follows the answer again.
        let latest = (!self.at_bottom()).then(|| {
            div()
                .absolute()
                .bottom_full()
                .mb_2()
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    Button::new("agent-latest")
                        .small()
                        .icon(IconName::ArrowDown)
                        .label(wording.say("Latest", &[]))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.scroll.scroll_to_bottom();
                            cx.notify();
                        })),
                )
        });
        // How full the agent's context is: a share and a bar where it says how much it holds, or the tokens alone.
        let context = thread.and_then(|thread| {
            let used = thread.context?;
            let tokens = if used >= 1000 {
                format!("{}k", used / 1000)
            } else {
                used.to_string()
            };
            Some(match thread.window.filter(|window| *window > 0) {
                Some(window) => {
                    let share = (used as f32 / window as f32).min(1.);
                    let color = if share >= 0.8 {
                        theme.danger
                    } else {
                        theme.muted_foreground
                    };
                    h_flex()
                        .id("agent-context")
                        .flex_none()
                        .gap_1()
                        .text_xs()
                        .text_color(color)
                        .child(
                            div()
                                .w(rems(2.5))
                                .h(rems(0.3))
                                .rounded_full()
                                .bg(theme.border)
                                .child(div().h_full().w(relative(share)).rounded_full().bg(color)),
                        )
                        .child(format!("{}%", (share * 100.).round()))
                        .tooltip({
                            let said = wording.say(
                                "%{tokens} of %{window} tokens of context used",
                                &[
                                    ("tokens", &tokens),
                                    ("window", &format!("{}k", window / 1000)),
                                ],
                            );
                            move |window, cx| Tooltip::new(said.clone()).build(window, cx)
                        })
                        .into_any_element()
                }
                None => div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(wording.say("%{tokens} tokens", &[("tokens", &tokens)]))
                    .into_any_element(),
            })
        });
        // While it answers, a line at the foot of the conversation, where the answer comes in, says what it's doing.
        let working = busy.then(|| {
            let doing = match said_list.last() {
                Some(Said::Tool { name, .. }) => wording.say("Using %{tool}…", &[("tool", name)]),
                Some(Said::Agent(_)) => wording.say("Writing…", &[]),
                Some(Said::Thought(_)) => wording.say("Thinking…", &[]),
                _ => wording.say("Thinking…", &[]),
            };
            h_flex()
                .gap_2()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall().color(theme.muted_foreground))
                .child(div().min_w_0().truncate().child(doing))
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .child(wording.say("⌘. stops", &[])),
                )
        });
        // Another app found on this Mac, not yet answered about: asked about at the top, once, until it's answered.
        let found = self
            .setup
            .found
            .as_ref()
            .map(|found| found(cx))
            .unwrap_or_default()
            .into_iter()
            .find(|app| !self.not_now.contains(&app.id))
            .map(|app| {
                let answer = |answer: typecase_agent::discovery::Answer, id: String| {
                    cx.listener(move |this, _, _, cx| {
                        if answer == typecase_agent::discovery::Answer::NotNow {
                            this.not_now.insert(id.clone());
                        }
                        cx.emit(AgentEvent::Found {
                            id: id.clone(),
                            answer,
                        });
                        cx.notify();
                    })
                };
                use typecase_agent::discovery::Answer;
                v_flex()
                    .id("agent-found")
                    .mx_4()
                    .mb_2()
                    .p_3()
                    .gap_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.secondary)
                    .text_sm()
                    .child(wording.say(
                        "%{app} is on this Mac. Let %{agent} use %{app}'s tools too?",
                        &[("app", &app.title), ("agent", &label)],
                    ))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("found-allow")
                                    .debug_selector(|| "found-allow".into())
                                    .small()
                                    .primary()
                                    .label(wording.say("Allow", &[]))
                                    .on_click(answer(Answer::Allow, app.id.clone())),
                            )
                            .child(
                                Button::new("found-not-now")
                                    .debug_selector(|| "found-not-now".into())
                                    .small()
                                    .label(wording.say("Not now", &[]))
                                    .on_click(answer(Answer::NotNow, app.id.clone())),
                            )
                            .child(
                                Button::new("found-never")
                                    .debug_selector(|| "found-never".into())
                                    .small()
                                    .ghost()
                                    .label(wording.say("Never", &[]))
                                    .on_click(answer(Answer::Never, app.id.clone())),
                            ),
                    )
            });
        // Queued while the agent answers, after the conversation and apart from it, until each is said.
        let waiting_label = wording.say("Waiting to send", &[]);
        let take_back = wording.say("Don't send it", &[]);
        let change_it = wording.say("Change it", &[]);
        let send_now = wording.say("Send it now", &[]);
        let first_waiting =
            thread.and_then(|thread| thread.waiting.front().map(|(number, _)| *number));
        let waiting: Vec<AnyElement> = thread
            .map(|thread| thread.waiting.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|(number, text)| {
                let panel = panel.clone();
                v_flex()
                    .items_end()
                    .gap_1()
                    .child(
                        div()
                            .max_w(relative(0.85))
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .border_1()
                            .border_dashed()
                            .border_color(theme.border)
                            .text_color(theme.muted_foreground)
                            .line_height(reading)
                            .child(text),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(waiting_label.clone())
                            .when(!busy && first_waiting == Some(number), |row| {
                                let panel = panel.clone();
                                row.child(
                                    Button::new("agent-send-waiting")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Send)
                                        .tooltip(send_now.clone())
                                        .on_click(move |_, _, cx| {
                                            let _ = panel
                                                .update(cx, |panel, cx| panel.send_waiting(cx));
                                        }),
                                )
                            })
                            .child({
                                let panel = panel.clone();
                                Button::new(SharedString::from(format!(
                                    "agent-edit-queued-{number}"
                                )))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Pencil)
                                .tooltip(change_it.clone())
                                .on_click(
                                    move |_, window, cx| {
                                        let _ = panel.update(cx, |panel, cx| {
                                            panel.edit_queued(number, window, cx)
                                        });
                                    },
                                )
                            })
                            .child(
                                Button::new(SharedString::from(format!("agent-unqueue-{number}")))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .tooltip(take_back.clone())
                                    .on_click(move |_, _, cx| {
                                        let _ =
                                            panel.update(cx, |panel, cx| panel.unqueue(number, cx));
                                    }),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = said.is_empty().then(|| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(match &topic {
                    Some(topic) => {
                        fill(&wording.empty_topic, &[("agent", &label), ("topic", topic)])
                    }
                    None => fill(&wording.empty_general, &[("agent", &label)]),
                })
        });
        let title = topic.clone().unwrap_or_else(|| wording.general.clone());
        let elsewhere = wording.say(
            "%{count} answering elsewhere",
            &[("count", &answering_elsewhere.to_string())],
        );
        let answering = wording.answering.clone();
        let Place { side, floating } = self.place;
        // The edge to drag is the one towards the app's view.
        let inner = match side {
            Side::Right => HandleEdge::Leading,
            Side::Left => HandleEdge::Trailing,
        };
        let edge = resize_handle::<Resize, Resize>("agent-edge", Axis::Horizontal)
            .inside(inner)
            .on_drag(Resize, |drag, _, _, cx| cx.new(|_| drag.clone()))
            // A double click gives it back its own width.
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.width = None;
                    cx.emit(AgentEvent::Resized(None));
                    cx.notify();
                }
            }));
        // How far it travels sliding: its width and a little more, so the shadow goes too.
        let travel = self
            .width
            .unwrap_or(OWN_WIDTH * f32::from(window.rem_size()))
            + 24.;
        let slide = self.slide;
        let panel = v_flex()
            .id("agent")
            .key_context("AgentPanel")
            .on_action(
                cx.listener(|this, _: &SlashUp, window, cx| this.slash_key("up", window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SlashDown, window, cx| this.slash_key("down", window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SlashChoose, window, cx| {
                    this.slash_key("enter", window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SlashClose, window, cx| {
                    this.slash_key("escape", window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Recall, window, cx| this.recall(window, cx)))
            .relative()
            .h_full()
            .map(|panel| match self.width {
                Some(width) => panel.w(px(width)),
                None => panel.w(rems(OWN_WIDTH)),
            })
            .flex_none()
            // Floating, it's over the app's view: a click or scroll on it is the panel's, not that view's under it.
            .occlude()
            // Docked too it has a background of its own and keeps to its bounds, so in a narrow window, where the
            // app's view runs on under it, that view doesn't show through.
            .bg(theme.background)
            .overflow_hidden()
            .border_color(theme.border)
            .map(|panel| match (floating, side) {
                (true, _) => panel.border_1().rounded_lg().shadow_lg(),
                (false, Side::Right) => panel.border_l_1(),
                (false, Side::Left) => panel.border_r_1(),
            })
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<Resize>, window, cx| {
                    this.resize(event, window, cx);
                }),
            )
            .child(edge)
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .justify_between()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(
                        h_flex()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child(title),
                            )
                            .child(agent_name)
                            .children(switch)
                            .child(
                                div()
                                    .id("agent-connection")
                                    // A small panel on hover: what it is, and the sentence that says.
                                    .tooltip(move |window, cx| {
                                        let (title, said) =
                                            (connection_title.clone(), connection.clone());
                                        Tooltip::element(move |_, cx| {
                                            v_flex()
                                                .max_w(rems(17.))
                                                .py_1()
                                                .gap_0p5()
                                                .child(div().font_semibold().child(title.clone()))
                                                .child(
                                                    div()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(said.clone()),
                                                )
                                        })
                                        .build(window, cx)
                                    })
                                    .child(
                                        Button::new("agent-connection-icon")
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Info).small()),
                                    ),
                            ),
                    )
                    .children(context)
                    .when(busy, |header| header.child(answering))
                    .when(!busy && answering_elsewhere > 0, |header| {
                        header.child(elsewhere)
                    })
                    .when(answered_elsewhere > 0, |header| {
                        header.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(theme.accent_foreground)
                                .child(wording.say(
                                    "%{count} answered elsewhere",
                                    &[("count", &answered_elsewhere.to_string())],
                                )),
                        )
                    }),
            )
            .when(!menus.is_empty(), |panel| {
                panel.child(h_flex().px_2().pb_1().gap_1().children(menus))
            })
            .children(found)
            .child(
                v_flex()
                    .id("agent-said")
                    .flex_1()
                    .min_h_0()
                    .px_4()
                    .pb_3()
                    .gap_4()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // Drawn again as it's scrolled, so the button back to the end comes and goes.
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .children(empty)
                    .children(said)
                    .children(working)
                    .children(waiting),
            )
            .child(
                // The button back to the latest floats just above the input, over the end of the conversation.
                div()
                    .relative()
                    .p_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .children(latest)
                    .when(slash_open, |input| input.key_context(SLASH))
                    .when(!slash_open && input_empty, |input| {
                        input.key_context(RECALL)
                    })
                    .children(slash_menu)
                    .child(Textarea::new(&self.input)),
            );
        let Some((way, slides)) = slide else {
            return panel.into_any_element();
        };
        // Towards its side is out of sight.
        let away = match side {
            Side::Left => -travel,
            Side::Right => travel,
        };
        panel
            .with_animation(
                ("agent-slide", slides as usize),
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| {
                    let gone = match way {
                        Slide::In => 1. - delta,
                        Slide::Out => delta,
                    };
                    panel.left(px(away * gone))
                },
            )
            .into_any_element()
    }
}

/// How an agent reaches the app's tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reaches {
    /// Through the app's MCP server, which it's started with.
    Mcp,
    /// By running the app's command, since it has no MCP.
    Command,
    /// Over the Agent Client Protocol, which gives it the MCP server.
    Acp,
    /// Pi and Pi in Go before they've started, when whether they have MCP isn't known yet.
    Either,
}

/// How `kind` reaches the app's tools, given whether it has MCP built in if it's a Pi or Pi in Go that has started.
fn reaches(kind: AgentKind, builtin_mcp: Option<bool>) -> Reaches {
    match kind {
        AgentKind::Claude => Reaches::Mcp,
        AgentKind::Omp | AgentKind::Acp => Reaches::Acp,
        AgentKind::Pi | AgentKind::Pig => match builtin_mcp {
            Some(true) => Reaches::Mcp,
            Some(false) => Reaches::Command,
            None => Reaches::Either,
        },
    }
}

/// A conversation as its file has it, with its agent's session to go on with; empty if there's no file, or it
/// can't be read.
fn load(file: Option<PathBuf>) -> Thread {
    let Some(file) = file else {
        return Thread::default();
    };
    let entries = transcript::read(&file).unwrap_or_default();
    let mut answers = transcript::answers(&entries).into_iter();
    let said: Vec<Said> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::You(text) => Some(Said::You(text.clone())),
            // As ticked since.
            Entry::Agent(text) => Some(Said::Agent(answers.next().unwrap_or_else(|| text.clone()))),
            Entry::Tool { name, input } => Some(Said::Tool {
                id: String::new(),
                name: name.clone(),
                input: input.clone(),
                state: ToolState::Done,
            }),
            Entry::Failed(why) => Some(Said::Failed(why.clone())),
            // The session's read below, ticks are in `answers` already, and a kind of line from a later Typecase
            // is skipped.
            _ => None,
        })
        .collect();
    let waiting: VecDeque<(u64, String)> = (1..).zip(transcript::read_queue(&file)).collect();
    Thread {
        saved: said.len(),
        said,
        // Begun, so it's resumed, not started again.
        session: transcript::session(&entries).map(|(agent, id)| (agent, Session::begun(id))),
        queued: waiting.len() as u64,
        waiting,
        ..Thread::default()
    }
}

/// What the panel shows of an answer, told to every agent after what the app says, since it's the panel, not the app,
/// that decides it.
const SHOWN: &str = "Your answers are shown as Markdown in a narrow panel beside the app. Tables, code blocks, \
    footnotes and images show as they do on GitHub; keep tables and lines of code narrow, as the panel is. The person \
    can tick the boxes of a task list (`- [ ]`), and their next message says what they ticked, so give steps they'll \
    work through as one.";

/// What the panel does with math and diagrams, with the `rich-answers` feature.
#[cfg(feature = "rich-answers")]
const DRAWN: &str = "Math is typeset: `$…$` in a line, `$$…$$` on lines of its own. A code block in `mermaid` is \
    shown as its diagram.";

/// What the panel does with math and diagrams, without the `rich-answers` feature.
#[cfg(not(feature = "rich-answers"))]
const DRAWN: &str = "Math and diagrams show as they're written, not typeset or drawn, so put a formula in words or \
    plain text, and draw a diagram in text in a code block, rather than in `$…$` or Mermaid.";

/// `briefing` with what the panel shows after what the app says.
fn briefed(briefing: &Briefing) -> Briefing {
    let mut briefed = briefing.clone();
    let shown = format!("{SHOWN} {DRAWN}");
    briefed.prompt = if briefing.prompt.is_empty() {
        shown
    } else {
        format!("{}\n\n{shown}", briefing.prompt)
    };
    briefed
}

/// `view` drawing math and Mermaid diagrams, with the `rich-answers` feature.
#[cfg(feature = "rich-answers")]
fn rich(view: TextView) -> TextView {
    view.markdown_extensions(crate::rich::extensions())
}

/// `view` as it is: without the `rich-answers` feature, math and diagrams show as they were written.
#[cfg(not(feature = "rich-answers"))]
fn rich(view: TextView) -> TextView {
    view
}

/// The task a list item says, on one line, without its dash and box: `- [x] Write tests` says `Write tests`.
fn task(text: &str, item: std::ops::Range<usize>) -> String {
    let line = text
        .get(item)
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or_default();
    line.find(']')
        .map_or(line, |close| &line[close + 1..])
        .trim()
        .to_string()
}

/// `message`, after what was ticked and unticked in the agent's answers since it last heard from the person, if
/// anything was.
fn with_ticks(message: &str, ticks: &[Tick]) -> String {
    let tasks = |checked: bool| {
        ticks
            .iter()
            .filter(|tick| tick.2 == checked)
            .map(|tick| format!("\"{}\"", tick.3))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let done: Vec<String> = [(true, "ticked"), (false, "unticked")]
        .into_iter()
        .filter_map(|(checked, did)| {
            let tasks = tasks(checked);
            (!tasks.is_empty()).then(|| format!("{did} {tasks}"))
        })
        .collect();
    if done.is_empty() {
        return message.to_string();
    }
    format!(
        "(Since you last heard from me, I've {} in your answers' task lists.)\n\n{message}",
        done.join(" and ")
    )
}

/// How `said` is kept, if it is: its thinking isn't.
fn entry(said: &Said) -> Option<Entry> {
    Some(match said {
        Said::You(text) => Entry::You(text.clone()),
        Said::Agent(text) => Entry::Agent(text.clone()),
        Said::Thought(_) => return None,
        Said::Tool { name, input, .. } => Entry::Tool {
            name: name.clone(),
            input: input.clone(),
        },
        Said::Failed(why) => Entry::Failed(why.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::{Reaches, Said, entry, fill, for_the_web, load, reaches};
    use typecase_agent::{AgentKind, transcript};

    #[test]
    fn every_agent_is_told_what_the_panel_shows_after_what_the_app_says() {
        let app =
            super::Briefing::new("You're in Red Pen.", super::Server::new("redpen", "redpen"));
        let briefed = super::briefed(&app);
        assert!(
            briefed
                .prompt
                .starts_with("You're in Red Pen.\n\nYour answers are shown as Markdown")
        );
        assert!(briefed.prompt.contains("tick the boxes"));
        assert_eq!(briefed.server, app.server);
        let quiet = super::Briefing::new("", super::Server::new("app", "app"));
        assert!(super::briefed(&quiet).prompt.starts_with("Your answers"));
    }

    #[test]
    fn a_ticked_task_is_named_without_its_dash_or_box() {
        let text = "Steps:\n\n- [x] Write the tests\n  more about them\n- [ ] Ship";
        let item = text.find("- [x]").unwrap()..text.find("- [ ] Ship").unwrap();
        assert_eq!(super::task(text, item), "Write the tests");
        assert_eq!(
            super::task(text, 0..1000),
            "",
            "a range past the end names nothing"
        );
    }

    #[test]
    fn the_agent_hears_what_was_ticked_and_unticked_before_the_message() {
        assert_eq!(super::with_ticks("Next?", &[]), "Next?");
        let ticks = [
            (3, 2, true, "Write the tests".to_string()),
            (3, 20, false, "Ship".to_string()),
            (5, 2, true, "Tag it".to_string()),
        ];
        assert_eq!(
            super::with_ticks("Next?", &ticks),
            "(Since you last heard from me, I've ticked \"Write the tests\", \"Tag it\" and unticked \"Ship\" in \
             your answers' task lists.)\n\nNext?"
        );
    }

    #[test]
    fn each_agent_is_said_to_reach_the_tools_as_it_does() {
        assert_eq!(reaches(AgentKind::Claude, None), Reaches::Mcp);
        assert_eq!(reaches(AgentKind::Omp, None), Reaches::Acp);
        assert_eq!(reaches(AgentKind::Acp, None), Reaches::Acp);
        // A Pi's way is known once it has started, and until then it could be either.
        assert_eq!(reaches(AgentKind::Pi, None), Reaches::Either);
        assert_eq!(reaches(AgentKind::Pi, Some(true)), Reaches::Mcp);
        assert_eq!(reaches(AgentKind::Pig, Some(false)), Reaches::Command);
    }

    #[test]
    fn the_panels_words_are_filled_in_after_they_are_translated() {
        assert_eq!(
            fill(
                "Ask %{agent} about %{topic}.",
                &[("agent", "Pi"), ("topic", "plan.md")]
            ),
            "Ask Pi about plan.md."
        );
    }

    #[test]
    fn links_to_the_web_open_and_the_rest_go_to_the_app() {
        assert!(for_the_web("https://example.com"));
        assert!(for_the_web("mailto:sam@example.com"));
        assert!(!for_the_web("redpen:note/12"));
    }

    #[test]
    fn a_conversation_is_read_back_as_it_was_said_and_its_session_resumed() {
        let folder = std::env::temp_dir().join(format!("typecase-panel-{}", std::process::id()));
        let file = transcript::file(&folder, Some("acme/api#12"));
        let said = [
            Said::You("What changed?".into()),
            Said::Tool {
                id: String::new(),
                name: "diff".into(),
                input: String::new(),
                state: super::ToolState::Done,
            },
            Said::Agent("The pool.".into()),
        ];
        transcript::append(
            &file,
            &[typecase_agent::transcript::Entry::Session {
                agent: typecase_agent::AgentKind::Pi,
                id: "s1".into(),
            }],
        )
        .unwrap();
        transcript::append(&file, &said.iter().filter_map(entry).collect::<Vec<_>>()).unwrap();
        let thread = load(Some(file));
        assert_eq!(thread.said, said);
        assert_eq!(thread.saved, 3);
        let (agent, session) = thread.session.unwrap();
        assert_eq!(agent, typecase_agent::AgentKind::Pi);
        assert!(session.begun, "resumed, not begun again");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A panel for Claude Code, in a window, with what it says.
    fn claude_panel(
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        gpui_kit::Entity<super::AgentPanel>,
        std::rc::Rc<std::cell::RefCell<Vec<super::AgentEvent>>>,
        &mut gpui_kit::VisualTestContext,
    ) {
        panel_for(super::AgentKind::Claude, cx)
    }

    /// What a panel for `kind` is set up with in a test: no conversations kept, and Claude Code's model chosen.
    fn setup(kind: super::AgentKind) -> super::AgentSetup {
        let folder =
            std::env::temp_dir().join(format!("typecase-panel-menus-{}", std::process::id()));
        super::AgentSetup::new(
            super::Briefing::new("", super::Server::new("app", "app")),
            folder,
            move |_| kind,
            super::Wording::english("Ask", "All", "Ask %{agent}.", "Ask %{agent}.", "Answering"),
        )
        .chosen(|_, _| super::Chosen::new(Some("sonnet".into()), None))
        .commands(|_| {
            vec![
                super::SlashCommand::new("summarize", "Summarize it"),
                super::SlashCommand::new("save", "Keep it as a view"),
            ]
        })
    }

    /// A panel for `kind`, in a window, with what it says.
    fn panel_for(
        kind: super::AgentKind,
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        gpui_kit::Entity<super::AgentPanel>,
        std::rc::Rc<std::cell::RefCell<Vec<super::AgentEvent>>>,
        &mut gpui_kit::VisualTestContext,
    ) {
        use gpui_kit::AppContext as _;
        use std::rc::Rc;
        cx.update(gpui_kit::init);
        let said = Rc::new(std::cell::RefCell::new(vec![]));
        let heard = said.clone();
        let kept = Rc::new(std::cell::RefCell::new(None));
        let keep = kept.clone();
        let (_, cx) = cx.add_window_view(
            move |window, cx: &mut gpui_kit::Context<gpui_kit::base::Root>| {
                let setup = setup(kind);
                let panel = cx.new(|cx| super::AgentPanel::new(setup, window, cx));
                cx.subscribe(&panel, move |_, _, event: &super::AgentEvent, _| {
                    heard.borrow_mut().push(event.clone())
                })
                .detach();
                *keep.borrow_mut() = Some(panel.clone());
                gpui_kit::base::Root::new(panel, window, cx)
            },
        );
        let panel = kept.borrow_mut().take().unwrap();
        cx.run_until_parked();
        (panel, said, cx)
    }

    /// The names the `/` menu offers now.
    fn slash_names(
        panel: &gpui_kit::Entity<super::AgentPanel>,
        cx: &mut gpui_kit::VisualTestContext,
    ) -> Vec<String> {
        panel.read_with(cx, |panel, cx| {
            panel
                .slash_lines(cx)
                .into_iter()
                .map(|line| line.name)
                .collect()
        })
    }

    #[gpui_kit::test]
    fn slash_offers_the_apps_commands_then_the_panels_and_return_tells_the_app(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::AgentEvent;
        let (panel, said, cx) = claude_panel(cx);
        cx.update(|window, cx| {
            let input = panel.read(cx).input.clone();
            gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
        });
        cx.simulate_input("/s");
        assert_eq!(slash_names(&panel, cx), ["summarize", "save", "stop"]);
        cx.simulate_keystrokes("down enter");
        assert_eq!(*said.borrow(), [AgentEvent::Slash("save".into())]);
        panel.read_with(cx, |panel, cx| {
            assert_eq!(
                panel.input.read(cx).value().as_ref(),
                "",
                "nothing was sent"
            );
            assert!(panel.threads.values().all(|thread| thread.said.is_empty()));
        });
        // A space means the name is written, so the menu goes and Return sends as ever.
        cx.simulate_input("/summarize now");
        assert!(slash_names(&panel, cx).is_empty());
    }

    #[gpui_kit::test]
    fn an_agents_command_is_written_in_for_the_rest_and_escape_closes_the_menu(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, _| {
            let topic = panel.looking_at.clone();
            panel.thread(&topic).commands = vec![
                super::AgentCommand::new("review", "Review the changes").hint("what to look at"),
            ];
        });
        cx.update(|window, cx| {
            let input = panel.read(cx).input.clone();
            gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
        });
        cx.simulate_input("/re");
        assert_eq!(slash_names(&panel, cx), ["review"]);
        cx.simulate_keystrokes("tab");
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.input.read(cx).value().as_ref(), "/review ");
        });
        cx.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                panel
                    .input
                    .update(cx, |input, cx| input.set_value("", window, cx));
            });
        });
        cx.simulate_input("/n");
        assert_eq!(slash_names(&panel, cx), ["new"]);
        cx.simulate_keystrokes("escape");
        assert!(
            slash_names(&panel, cx).is_empty(),
            "closed until it changes"
        );
        cx.simulate_input("e");
        assert_eq!(slash_names(&panel, cx), ["new"]);
    }

    #[gpui_kit::test]
    fn a_message_sent_while_the_agent_answers_waits_apart_and_can_be_taken_back(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::Said;
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, _| {
            let topic = panel.looking_at.clone();
            let thread = panel.thread(&topic);
            thread.said = vec![
                Said::You("First".into()),
                Said::Agent("Half an answ".into()),
            ];
            thread.busy = true;
        });
        cx.update(|window, cx| {
            let input = panel.read(cx).input.clone();
            gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
        });
        for message in ["Second", "Third"] {
            cx.simulate_input(message);
            cx.simulate_keystrokes("enter");
        }
        panel.read_with(cx, |panel, cx| {
            assert_eq!(
                panel.input.read(cx).value().as_ref(),
                "",
                "taken from the box"
            );
            let thread = &panel.threads[&panel.looking_at];
            assert_eq!(thread.said.len(), 2, "the answer isn't split");
            let waiting: Vec<&str> = thread
                .waiting
                .iter()
                .map(|(_, text)| text.as_str())
                .collect();
            assert_eq!(waiting, ["Second", "Third"]);
        });

        let second = panel.read_with(cx, |panel, _| panel.threads[&panel.looking_at].waiting[0].0);
        panel.update(cx, |panel, cx| panel.unqueue(second, cx));
        panel.update(cx, |panel, cx| panel.stop(cx));
        panel.read_with(cx, |panel, _| {
            let thread = &panel.threads[&panel.looking_at];
            assert!(thread.waiting.is_empty());
            assert!(
                matches!(thread.said.last(), Some(Said::You(text)) if text == "Third"),
                "what was still waiting is shown, to say again"
            );
            assert!(
                !thread
                    .said
                    .iter()
                    .any(|said| matches!(said, Said::You(text) if text == "Second")),
                "taken back"
            );
        });
    }

    #[gpui_kit::test]
    fn a_conversations_agent_is_given_its_folder_to_read_and_started_again_when_it_changes(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::AppContext as _;
        use std::cell::RefCell;
        use std::os::unix::fs::PermissionsExt as _;
        use std::rc::Rc;
        let root =
            std::env::temp_dir().join(format!("typecase-panel-reads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (one, two) = (root.join("one"), root.join("two"));
        for folder in [&one, &two] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let (one, two) = (one.canonicalize().unwrap(), two.canonicalize().unwrap());
        // A Claude Code that writes down how it was started, then listens.
        let record = root.join("started");
        let fake = root.join("fake-claude");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\ncat > /dev/null\n",
                record.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let starts = || {
            std::fs::read_to_string(&record)
                .map(|text| text.lines().map(str::to_string).collect::<Vec<_>>())
                .unwrap_or_default()
        };
        // The agent writes as it starts, on a process of its own.
        let wait_for = |count: usize| {
            for _ in 0..100 {
                if starts().len() >= count {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            starts()
        };

        cx.update(gpui_kit::init);
        let reads = Rc::new(RefCell::new(one.clone()));
        let current = reads.clone();
        let mut setup = setup(AgentKind::Claude)
            .command("claude", &fake)
            .reads(move |_, _| Some(current.borrow().clone()));
        setup.folder = root.join("agent");
        let kept = Rc::new(RefCell::new(None));
        let keep = kept.clone();
        let (_, cx) = cx.add_window_view(
            move |window, cx: &mut gpui_kit::Context<gpui_kit::base::Root>| {
                let panel = cx.new(|cx| super::AgentPanel::new(setup, window, cx));
                *keep.borrow_mut() = Some(panel.clone());
                gpui_kit::base::Root::new(panel, window, cx)
            },
        );
        let panel = kept.borrow_mut().take().unwrap();
        let started = |cx: &mut gpui_kit::VisualTestContext| {
            panel.read_with(cx, |panel, _| {
                panel.threads[&panel.looking_at]
                    .running
                    .as_ref()
                    .map(|running| running.start)
            })
        };
        let send = |text: &str, cx: &mut gpui_kit::VisualTestContext| {
            panel.update(cx, |panel, cx| {
                let topic = panel.looking_at.clone();
                panel.thread(&topic).busy = false;
                panel.send(text.into(), cx);
            });
        };

        send("Hi", cx);
        let first = wait_for(1);
        assert!(
            first[0].contains(&format!(
                "--add-dir {} --tools Read,Grep,Glob",
                one.display()
            )),
            "{first:?}"
        );
        let running = started(cx);
        send("And now?", cx);
        assert_eq!(started(cx), running, "the same folder keeps the same agent");

        *reads.borrow_mut() = two.clone();
        send("And the new head?", cx);
        let both = wait_for(2);
        assert!(
            both[1].contains(&format!("--add-dir {}", two.display())),
            "{both:?}"
        );
        assert!(both[1].contains("--resume"), "going on with its session");
        for folder in [&one, &two] {
            assert!(
                std::fs::read_dir(folder).unwrap().next().is_none(),
                "nothing is written in {}",
                folder.display()
            );
        }
        drop(panel);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[gpui_kit::test]
    fn a_click_ticks_a_task_in_an_answer_and_ticking_it_back_leaves_nothing_to_tell(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::{Modifiers, point, px};
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| {
            let topic = panel.looking_at.clone();
            panel.thread(&topic).said = vec![
                Said::You("Plan?".into()),
                Said::Thought("Two steps.".into()),
                Said::Agent("- [ ] Write the tests\n- [ ] Ship".into()),
            ];
            cx.notify();
        });
        cx.run_until_parked();
        let answer = cx.debug_bounds("agent-said-2").expect("the answer");
        // Each box is at the start of its line.
        let first = point(answer.left() + px(6.), answer.top() + px(8.));
        let second = point(first.x, first.y + answer.size.height / 2.);
        let state = |cx: &mut gpui_kit::VisualTestContext| {
            panel.read_with(cx, |panel, _| {
                let thread = &panel.threads[&panel.looking_at];
                let Said::Agent(text) = &thread.said[2] else {
                    unreachable!()
                };
                let ticks: Vec<(bool, String)> = thread
                    .ticks
                    .iter()
                    .map(|tick| (tick.2, tick.3.clone()))
                    .collect();
                (text.clone(), ticks)
            })
        };
        for at in [first, second] {
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        }
        assert_eq!(
            state(cx),
            (
                "- [x] Write the tests\n- [x] Ship".to_string(),
                vec![(true, "Write the tests".into()), (true, "Ship".into())]
            )
        );
        cx.simulate_click(first, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            state(cx),
            (
                "- [ ] Write the tests\n- [x] Ship".to_string(),
                vec![(true, "Ship".into())]
            ),
            "ticked and unticked again is as it was"
        );
    }

    #[test]
    fn an_answer_is_read_back_as_it_was_ticked() {
        let folder =
            std::env::temp_dir().join(format!("typecase-panel-ticks-{}", std::process::id()));
        let file = transcript::file(&folder, Some("plan"));
        transcript::append(
            &file,
            &[
                transcript::Entry::You("Plan?".into()),
                transcript::Entry::Agent("- [ ] Write the tests".into()),
                transcript::Entry::Ticked {
                    answer: 0,
                    at: 2,
                    checked: true,
                },
            ],
        )
        .unwrap();
        let thread = load(Some(file));
        assert_eq!(
            thread.said,
            [
                Said::You("Plan?".into()),
                Said::Agent("- [x] Write the tests".into())
            ]
        );
        assert_eq!(thread.saved, 2, "the tick isn't a message to keep again");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn what_you_said_is_shown_as_written_not_as_markdown() {
        assert_eq!(super::literally("*not* bold"), "\\*not\\* bold");
        assert_eq!(super::literally("one\ntwo"), "one  \ntwo");
        assert_eq!(super::literally("a_b `c`"), "a\\_b \\`c\\`");
    }

    #[test]
    fn what_was_queued_is_still_waiting_after_a_quit() {
        let folder =
            std::env::temp_dir().join(format!("typecase-panel-queue-{}", std::process::id()));
        let file = transcript::file(&folder, Some("acme/api#3"));
        transcript::write_queue(&file, &["Then the tests".into(), "And the docs".into()]).unwrap();
        let thread = load(Some(file));
        let waiting: Vec<&str> = thread
            .waiting
            .iter()
            .map(|(_, text)| text.as_str())
            .collect();
        assert_eq!(waiting, ["Then the tests", "And the docs"]);
        assert_eq!(
            thread.queued, 2,
            "a message queued next is numbered after them"
        );
        assert!(!thread.busy, "and nothing's said until it's asked for");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_agents_thinking_is_shown_but_not_kept() {
        assert_eq!(entry(&Said::Thought("Hmm.".into())), None);
        assert!(entry(&Said::Agent("Done.".into())).is_some());
    }

    #[gpui_kit::test]
    fn the_agents_thinking_is_one_line_that_a_click_opens(cx: &mut gpui_kit::TestAppContext) {
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| {
            let topic = panel.looking_at.clone();
            panel.thread(&topic).said = vec![
                Said::You("Look".into()),
                Said::Thought("First the diff, then the tests.".into()),
                Said::Agent("Done.".into()),
            ];
            cx.notify();
        });
        cx.run_until_parked();
        let line = cx.debug_bounds("agent-thought-1").expect("its line");
        cx.simulate_click(line.center(), gpui_kit::Modifiers::default());
        assert!(panel.read_with(cx, |panel, _| {
            panel.tools_open.contains(&(panel.looking_at.clone(), 1))
        }));
    }

    #[gpui_kit::test]
    fn up_in_an_empty_box_brings_back_what_you_last_said_and_a_queued_message_can_be_changed(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, _| {
            let topic = panel.looking_at.clone();
            let thread = panel.thread(&topic);
            thread.said = vec![
                Said::You("First".into()),
                Said::Agent("One".into()),
                Said::You("Second".into()),
                Said::Agent("Two".into()),
            ];
            thread.busy = true;
        });
        cx.update(|window, cx| {
            let input = panel.read(cx).input.clone();
            gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
        });
        cx.simulate_keystrokes("up");
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.input.read(cx).value().as_ref(), "Second");
        });

        cx.simulate_keystrokes("enter");
        let queued = panel.read_with(cx, |panel, _| panel.threads[&panel.looking_at].waiting[0].0);
        cx.update(|window, cx| {
            panel.update(cx, |panel, cx| panel.edit_queued(queued, window, cx));
        });
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.input.read(cx).value().as_ref(), "Second");
            assert!(panel.threads[&panel.looking_at].waiting.is_empty());
        });
    }

    #[gpui_kit::test]
    fn an_answer_can_be_selected_and_copied(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{Modifiers, MouseButton, point, px};
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| {
            let topic = panel.looking_at.clone();
            panel.thread(&topic).said = vec![
                Said::You("Look".into()),
                Said::Agent("The pool moves onto tokio.".into()),
            ];
            // Still answering, so the spinner draws the panel again each frame meanwhile.
            panel.thread(&topic).busy = true;
            cx.notify();
        });
        cx.run_until_parked();
        let said = cx.debug_bounds("agent-said-1").expect("the answer");
        let (from, to) = (
            point(said.left() + px(2.), said.center().y),
            point(said.right() - px(2.), said.center().y),
        );
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("cmd-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert!(
            copied.as_deref().is_some_and(|text| text.contains("pool")),
            "copied {copied:?}"
        );
    }

    #[gpui_kit::test]
    fn another_app_found_is_asked_about_until_its_answered(cx: &mut gpui_kit::TestAppContext) {
        use super::AgentEvent;
        use typecase_agent::Server;
        use typecase_agent::discovery::{Announced, Answer};
        let (panel, said, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| {
            panel.setup.found = Some(std::rc::Rc::new(|_| {
                vec![
                    Announced::new("corkboard", "Corkboard", &Server::new("x", "/bin/sh")),
                    Announced::new("microfiche", "Microfiche", &Server::new("x", "/bin/sh")),
                ]
            }));
            cx.notify();
        });
        cx.run_until_parked();
        let click = |name: &'static str, cx: &mut gpui_kit::VisualTestContext| {
            let bounds = cx.debug_bounds(name).expect(name);
            cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
            cx.run_until_parked();
        };
        click("found-not-now", cx);
        assert_eq!(
            *said.borrow(),
            [AgentEvent::Found {
                id: "corkboard".into(),
                answer: Answer::NotNow
            }]
        );
        // The next is asked about now, and Corkboard not again while the app runs.
        click("found-allow", cx);
        assert_eq!(
            said.borrow().last(),
            Some(&AgentEvent::Found {
                id: "microfiche".into(),
                answer: Answer::Allow
            })
        );
    }

    #[gpui_kit::test]
    fn a_run_of_tool_calls_is_one_line_that_a_click_opens_and_closes(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::Said;
        let (panel, _, cx) = claude_panel(cx);
        let tool = |name: &str| Said::Tool {
            id: String::new(),
            name: name.into(),
            input: String::new(),
            state: super::ToolState::Done,
        };
        panel.update(cx, |panel, cx| {
            let topic = panel.looking_at.clone();
            panel.thread(&topic).said = vec![
                Said::You("Look".into()),
                tool("Read"),
                Said::Agent("Then".into()),
                tool("Read"),
                tool("Grep"),
                tool("Read"),
            ];
            cx.notify();
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("agent-tools-1").is_none(),
            "one call is shown as it is"
        );
        let header = cx.debug_bounds("agent-tools-3").expect("the run of three");
        let open = |panel: &gpui_kit::Entity<super::AgentPanel>,
                    cx: &mut gpui_kit::VisualTestContext| {
            panel.read_with(cx, |panel, _| {
                panel.tools_open.contains(&(panel.looking_at.clone(), 3))
            })
        };
        assert!(!open(&panel, cx));
        cx.simulate_click(header.center(), gpui_kit::Modifiers::default());
        assert!(open(&panel, cx));
        cx.simulate_click(header.center(), gpui_kit::Modifiers::default());
        assert!(!open(&panel, cx));
    }

    #[gpui_kit::test]
    fn a_docked_panel_goes_at_once_and_a_floating_one_once_it_has_slid_out(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{AgentEvent, Place, SLIDE, Side};
        let (panel, said, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| panel.slide_out(cx));
        assert_eq!(*said.borrow(), [AgentEvent::SlidOut], "docked");
        said.borrow_mut().clear();

        let floating = Place {
            side: Side::Left,
            floating: true,
        };
        panel.update(cx, |panel, cx| {
            panel.set_place(floating, cx);
            panel.slide_in(cx);
            panel.slide_out(cx);
        });
        cx.run_until_parked();
        assert!(said.borrow().is_empty(), "still sliding");
        cx.executor().advance_clock(SLIDE);
        cx.run_until_parked();
        assert_eq!(*said.borrow(), [AgentEvent::SlidOut]);
        assert_eq!(panel.read_with(cx, |panel, _| panel.place()), floating);
    }

    #[gpui_kit::test]
    fn sliding_back_in_keeps_a_floating_panel_that_was_sliding_out(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{Place, SLIDE, Side};
        let (panel, said, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| {
            panel.set_place(
                Place {
                    side: Side::Right,
                    floating: true,
                },
                cx,
            );
            panel.slide_out(cx);
            panel.slide_in(cx);
        });
        cx.executor().advance_clock(SLIDE * 2);
        cx.run_until_parked();
        assert!(said.borrow().is_empty());
    }

    /// The app's view, which scrolls, with a floating panel over its right side.
    struct UnderPanel {
        scroll: gpui_kit::ScrollHandle,
        panel: gpui_kit::Entity<super::AgentPanel>,
    }

    impl gpui_kit::Render for UnderPanel {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut gpui_kit::Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            use gpui_kit::{
                InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
                Styled as _, div, px,
            };
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .id("under")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(div().h(px(4000.))),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .h_full()
                        .child(self.panel.clone()),
                )
        }
    }

    #[gpui_kit::test]
    fn a_scroll_over_a_floating_panel_leaves_the_view_under_it_where_it_was(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::{AppContext as _, Modifiers, ScrollDelta, ScrollEvent, point, px, size};
        cx.update(gpui_kit::init);
        let kept = std::rc::Rc::new(std::cell::RefCell::new(None));
        let keep = kept.clone();
        let (_, cx) = cx.add_window_view(
            move |window, cx: &mut gpui_kit::Context<gpui_kit::base::Root>| {
                let setup = setup(super::AgentKind::Claude)
                    .place(super::Place::new(super::Side::Right, true));
                let panel = cx.new(|cx| super::AgentPanel::new(setup, window, cx));
                let view = cx.new(|_| UnderPanel {
                    scroll: gpui_kit::ScrollHandle::new(),
                    panel,
                });
                *keep.borrow_mut() = Some(view.clone());
                gpui_kit::base::Root::new(view, window, cx)
            },
        );
        let view = kept.borrow_mut().take().unwrap();
        cx.simulate_window_resize(cx.windows()[0], size(px(1000.), px(600.)));
        cx.run_until_parked();
        let under = |cx: &mut gpui_kit::VisualTestContext| {
            view.read_with(cx, |view, _| view.scroll.offset().y)
        };
        let scroll_at = |x: f32, cx: &mut gpui_kit::VisualTestContext| {
            let at = point(px(x), px(300.));
            cx.simulate_mouse_move(at, None, Modifiers::default());
            cx.simulate_event(ScrollEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.), px(-200.))),
                ..ScrollEvent::default()
            });
            cx.run_until_parked();
        };
        scroll_at(980., cx);
        assert_eq!(under(cx), px(0.), "the scroll over the panel stayed in it");
        scroll_at(100., cx);
        assert!(under(cx) < px(0.), "beside it, the view scrolls");
    }

    #[gpui_kit::test]
    fn the_general_conversation_is_switched_to_and_back_whatever_the_app_shows(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        let (panel, _, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| {
            panel.look_at(Some("plan.md".into()), cx);
            panel.switch_general(cx);
            panel.look_at(Some("notes.md".into()), cx);
        });
        panel.read_with(cx, |panel, _| {
            assert!(panel.on_general());
            assert_eq!(panel.looking_at, None, "stays general as the app moves on");
        });
        panel.update(cx, |panel, cx| panel.switch_general(cx));
        panel.read_with(cx, |panel, _| {
            assert_eq!(panel.looking_at.as_deref(), Some("notes.md"));
        });
    }

    #[gpui_kit::test]
    fn an_app_can_hide_the_switch_or_draw_its_own(cx: &mut gpui_kit::TestAppContext) {
        use super::{GeneralSwitch, Switching};
        use gpui_kit::{IntoElement as _, div};
        use std::cell::RefCell;
        use std::rc::Rc;
        let (panel, _, cx) = claude_panel(cx);
        let seen: Rc<RefCell<Vec<Switching>>> = Rc::default();
        let saw = seen.clone();
        panel.update(cx, |panel, cx| {
            panel.look_at(Some("plan.md".into()), cx);
            panel.set_general_switch(
                GeneralSwitch::Custom(Rc::new(move |switching, _, _| {
                    saw.borrow_mut().push(switching.clone());
                    div().into_any_element()
                })),
                cx,
            );
        });
        cx.run_until_parked();
        let last = seen.borrow().last().cloned().expect("drawn");
        assert_eq!(
            last,
            Switching {
                general: false,
                topic: "plan.md".into(),
                general_name: "All".into()
            }
        );

        seen.borrow_mut().clear();
        panel.update(cx, |panel, cx| {
            panel.set_general_switch(GeneralSwitch::Hidden, cx)
        });
        cx.run_until_parked();
        assert!(seen.borrow().is_empty(), "hidden draws nothing");
    }

    #[gpui_kit::test]
    fn an_agent_chosen_from_the_header_is_said_for_the_app_to_keep(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{AgentEvent, AgentKind};
        let (panel, said, cx) = claude_panel(cx);
        panel.update(cx, |panel, cx| panel.offer_agents(true, cx));
        cx.run_until_parked();
        // The menu's item says this when clicked.
        panel.update(cx, |_, cx| cx.emit(AgentEvent::ChoseAgent(AgentKind::Pi)));
        assert_eq!(*said.borrow(), [AgentEvent::ChoseAgent(AgentKind::Pi)]);
        let label = panel.read_with(cx, |panel, cx| panel.label(AgentKind::Acp, cx));
        assert_eq!(label, "ACP agent", "by its kind while the app names none");
    }

    #[gpui_kit::test]
    fn a_choice_before_an_acp_agent_starts_is_shown_and_kept_for_its_start(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{AgentKind, Setting, SettingKind};
        use typecase_agent::Choice;
        let (panel, _, cx) = panel_for(AgentKind::Omp, cx);
        let choice = |value: &str| Choice::new(value, value);
        let model = Setting::new(
            "model",
            "Model",
            SettingKind::Model,
            vec![choice("a/one"), choice("b/two")],
        )
        .current("a/one");
        panel.update(cx, |panel, cx| {
            let key = panel.agent_key(AgentKind::Omp, cx);
            panel.asking.clear();
            panel.offered.insert(key, vec![model.clone()]);
            panel.look_at(Some("plan.md".into()), cx);
            panel.choose(&model, Some("b/two".into()), cx);
        });
        panel.read_with(cx, |panel, cx| {
            let shown = panel.settings(AgentKind::Omp, cx);
            assert_eq!(
                shown[0].current.as_deref(),
                Some("b/two"),
                "before it starts"
            );
            let thread = &panel.threads[&Some("plan.md".to_string())];
            assert_eq!(thread.pending, [("model".to_string(), "b/two".to_string())]);
        });
    }

    #[gpui_kit::test]
    fn the_header_has_a_picker_for_each_setting_offered_once_told_the_agent_changed(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{AgentKind, Setting, SettingKind};
        use typecase_agent::Choice;
        let (panel, _, cx) = panel_for(AgentKind::Omp, cx);
        let pickers = |panel: &gpui_kit::Entity<super::AgentPanel>,
                       cx: &mut gpui_kit::VisualTestContext| {
            panel.read_with(cx, |panel, _| {
                let mut ids: Vec<String> = panel.pickers.keys().cloned().collect();
                ids.sort();
                ids
            })
        };
        assert!(pickers(&panel, cx).is_empty(), "it offers nothing yet");

        let model = Setting::new(
            "model",
            "Model",
            SettingKind::Model,
            vec![Choice::new("a/one", "a/one")],
        );
        panel.update(cx, |panel, cx| {
            let key = panel.agent_key(AgentKind::Omp, cx);
            panel.offered.insert(key, vec![model]);
            panel.agent_changed(cx);
        });
        cx.run_until_parked();
        assert_eq!(pickers(&panel, cx), ["model"]);

        panel.update(cx, |panel, cx| {
            panel.offered.clear();
            panel.agent_changed(cx);
        });
        cx.run_until_parked();
        assert!(pickers(&panel, cx).is_empty(), "dropped with the offer");
    }

    #[gpui_kit::test]
    fn claude_codes_model_and_effort_are_offered_and_a_choice_kept_for_its_next_start(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{AgentEvent, AgentKind, Chosen, SettingKind};
        let (panel, said, cx) = claude_panel(cx);
        let settings = panel.read_with(cx, |panel, cx| panel.settings(AgentKind::Claude, cx));
        let model = settings
            .iter()
            .find(|setting| setting.kind == SettingKind::Model)
            .unwrap()
            .clone();
        assert_eq!(
            model.current.as_deref(),
            Some("sonnet"),
            "as the app kept it"
        );
        panel.update(cx, |panel, cx| {
            panel.choose(&model, Some("opus".into()), cx)
        });
        assert_eq!(
            *said.borrow(),
            [AgentEvent::Chose {
                agent: AgentKind::Claude,
                chosen: Chosen::new(Some("opus".into()), None)
            }]
        );
        panel.read_with(cx, |panel, cx| {
            assert_eq!(
                panel.chosen_for(AgentKind::Claude, cx).model.as_deref(),
                Some("opus")
            );
            assert!(panel.threads[&None].stale, "started again with it");
        });
        let effort = settings
            .iter()
            .find(|setting| setting.kind == SettingKind::Effort)
            .unwrap()
            .clone();
        panel.update(cx, |panel, cx| {
            panel.choose(&effort, Some("high".into()), cx)
        });
        panel.update(cx, |panel, cx| panel.choose(&model, None, cx));
        assert_eq!(
            said.borrow().last(),
            Some(&AgentEvent::Chose {
                agent: AgentKind::Claude,
                chosen: Chosen::new(None, Some("high".into()))
            }),
            "back to its own model, keeping the effort"
        );
    }
}
