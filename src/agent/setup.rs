//! How an app sets up its Agent panel.

use super::*;

/// Which ACP agent the app's settings name, if any.
pub type ChooseAcp = Rc<dyn Fn(&App) -> Option<AcpAgent>>;

/// What the app kept of what was chosen for each agent, from [`AgentEvent::Chose`].
pub type ChosenFor = Rc<dyn Fn(&App, AgentKind) -> Chosen>;
/// The person's own MCP servers, as the app keeps them.
pub type ReadServers = Rc<dyn Fn(&App) -> Vec<Server>>;
/// The folder the agent may read in a conversation, by its topic, as the app has it: [`AgentSetup::reads`].
pub type ReadFolder = Rc<dyn Fn(&App, Option<&str>) -> Option<PathBuf>>;
/// Other apps found on this Mac, as the app knows them.
pub type ReadFound = Rc<dyn Fn(&App) -> Vec<typecase_agent::discovery::Announced>>;
/// What the app does when the header's button floats the panel or docks it: keep the new [`Place`].
pub type KeepPlace = Rc<dyn Fn(Place, &mut Window, &mut App)>;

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
    /// What the app does when the header's button floats the panel or docks it; none for an app whose panel stays as
    /// it's placed, which gets no button.
    pub on_place: Option<KeepPlace>,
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
            on_place: None,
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
    pub fn servers(mut self, servers: impl Fn(&App) -> Vec<Server> + 'static) -> Self {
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

    /// A button in the header to float the panel or dock it, which changes its place at once and tells the app, to keep
    /// the choice and give it again in [`AgentSetup::place`].
    pub fn on_place(mut self, keep: impl Fn(Place, &mut Window, &mut App) + 'static) -> Self {
        self.on_place = Some(Rc::new(keep));
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }
}
