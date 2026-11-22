//! The `/` menu: the panel's commands, the app's and the agent's, chosen by typing a few letters of a name.

use super::*;

/// The most lines the `/` menu shows; typing more of a name narrows it.
const SLASH_LINES: usize = 8;

/// The key context around the input while the `/` menu is open, whose bindings win over the input's own.
pub(super) const SLASH: &str = "AgentSlash";

actions!(
    agent_panel,
    [SlashUp, SlashDown, SlashChoose, SlashClose, Recall]
);

/// The key context around the input while it's empty, where ↑ brings back what you last said.
pub(super) const RECALL: &str = "AgentRecall";

/// Whether the `/` menu's bindings are in, since they're bound once for the app.
struct SlashBound;

impl Global for SlashBound {}

/// Binds the `/` menu's keys over the input's, which a key handler of the panel's would never see first: the input's
/// bindings take ↑ and ↓ to move its cursor, and Return to send.
pub(super) fn bind_slash(cx: &mut App) {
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
    /// The panel's own, done at once.
    Panel(PanelCommand),
    /// The app's, which it's told of.
    App,
    /// The agent's, which is written into the input for the rest of the message.
    Agent,
}

/// The panel's own commands in the `/` menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelCommand {
    /// Starts a new conversation, putting the one showing aside.
    New,
    /// Stops the agent answering.
    Stop,
    /// Switches to the general conversation and back.
    All,
}

impl PanelCommand {
    const ALL: [Self; 3] = [Self::New, Self::Stop, Self::All];

    /// What it's typed as, after the `/`.
    fn name(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Stop => "stop",
            Self::All => "all",
        }
    }
}

/// A key the `/` menu takes while it's open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlashKey {
    Up,
    Down,
    /// Return or Tab.
    Choose,
    /// Escape.
    Close,
}

/// A line of the `/` menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SlashLine {
    pub(super) name: String,
    pub(super) description: String,
    whose: Slashed,
}

/// How many of the app's commands an empty conversation offers to start with.
const STARTERS_MOST: usize = 4;

impl AgentPanel {
    /// The app's first few commands, which an empty conversation offers to start with, as the `/` menu does.
    pub(super) fn starters(&self, cx: &App) -> Vec<SlashLine> {
        self.setup
            .commands
            .as_ref()
            .map(|commands| commands(cx))
            .unwrap_or_default()
            .into_iter()
            .take(STARTERS_MOST)
            .map(|command| SlashLine {
                name: command.name,
                description: command.description,
                whose: Slashed::App,
            })
            .collect()
    }

    /// What the `/` menu offers for what's typed: the panel's own, the app's and the agent's whose names begin with
    /// it. Nothing unless the input is a `/` and a name still being typed, or Escape closed the menu on it.
    pub(super) fn slash_lines(&self, cx: &App) -> Vec<SlashLine> {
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
        let panel = PanelCommand::ALL.into_iter().map(|command| SlashLine {
            name: command.name().to_string(),
            description: match command {
                PanelCommand::New => say("Start a new conversation"),
                PanelCommand::Stop => say("Stop the agent answering"),
                PanelCommand::All => {
                    say("Switch to %{general} and back").replace("%{general}", &general)
                }
            },
            whose: Slashed::Panel(command),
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
    pub(super) fn slash_key(&mut self, key: SlashKey, window: &mut Window, cx: &mut Context<Self>) {
        let lines = self.slash_lines(cx);
        if lines.is_empty() {
            return;
        }
        let at = self.slash_at.min(lines.len() - 1);
        match key {
            SlashKey::Up => self.slash_at = at.checked_sub(1).unwrap_or(lines.len() - 1),
            SlashKey::Down => self.slash_at = (at + 1) % lines.len(),
            SlashKey::Choose => self.choose_slash(lines[at].clone(), window, cx),
            SlashKey::Close => self.slash_closed = Some(self.input.read(cx).value().to_string()),
        }
        cx.notify();
    }

    /// Does what a line of the `/` menu says: the panel's own at once, the app's by telling it, and the agent's by
    /// writing it into the input for the rest of the message.
    pub(super) fn choose_slash(
        &mut self,
        line: SlashLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let written = match &line.whose {
            Slashed::Agent => format!("/{} ", line.name),
            Slashed::Panel(_) | Slashed::App => String::new(),
        };
        self.input
            .update(cx, |input, cx| input.set_value(written, window, cx));
        self.slash_at = 0;
        match line.whose {
            Slashed::Panel(PanelCommand::New) => self.clear(cx),
            Slashed::Panel(PanelCommand::Stop) => self.stop(cx),
            Slashed::Panel(PanelCommand::All) => self.switch_general(cx),
            Slashed::App => cx.emit(AgentEvent::Slash(line.name)),
            Slashed::Agent => {}
        }
        cx.notify();
    }
}
