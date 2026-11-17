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

// The panel is one type, drawn and run from the files below. Each takes the names this one uses with `use super::*`,
// so the imports above are theirs too.
mod briefing;
mod choices;
mod panel;
mod render;
mod running;
mod setup;
mod slash;
mod thread;
mod wording;

#[cfg(test)]
mod tests;

pub use setup::{AgentSetup, ChooseAcp, ChosenFor, KeepPlace, ReadFolder, ReadFound, ReadServers};
pub use slash::{AppCommands, Recall, SlashChoose, SlashClose, SlashCommand, SlashDown, SlashUp};
pub use wording::Wording;

use briefing::{briefed, task, with_ticks};
use running::{Running, write};
use slash::{RECALL, SLASH, bind_slash};
use thread::{Said, Thread, Tick, ToolState, Topic, entry, load};
use wording::{fill, literally};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Place {
    pub side: Side,
    /// Over the app's view as a sidebar with rounded corners and a shadow, which slides in and out, rather than a
    /// column of the window with a border on its inner edge. The app positions it either way.
    pub floating: bool,
    /// Docked, it draws a border on its inner edge, between it and the app's view. Off for an app that frames the
    /// panel itself, such as in a rounded panel of its own. Floating, it has its outline either way.
    pub has_edge: bool,
}

impl Default for Place {
    /// Docked on the right, with its edge.
    fn default() -> Self {
        Self::new(Side::default(), false)
    }
}

impl Place {
    /// On `side`, floating over the app's view or else docked as a column of the window, with its edge.
    pub fn new(side: Side, floating: bool) -> Self {
        Self {
            side,
            floating,
            has_edge: true,
        }
    }

    /// With or without the border on its inner edge while docked.
    pub fn edge(mut self, has_edge: bool) -> Self {
        self.has_edge = has_edge;
        self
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
    /// How far the floating panel has been dragged by its header from where the app put it, and where the pointer was
    /// at the drag's last move.
    offset: Point<Pixels>,
    dragged_from: Option<Point<Pixels>>,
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
