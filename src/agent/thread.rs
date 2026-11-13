//! A conversation, what's been said in it, and how it's kept in its file.

use super::*;

/// What's been said in a conversation, in order. A conversation is only added to, never edited or trimmed: the
/// panel keys each message's element by its index, which would then name another message's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Said {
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
pub(super) enum ToolState {
    Running,
    Done,
    Failed,
}

impl Thread {
    /// Puts what was queued in the conversation, unanswered, so it can be said again: as after Stop, or the agent
    /// ending.
    pub(super) fn unqueue_all(&mut self) {
        self.said.extend(
            self.waiting
                .drain(..)
                .map(|(_, message)| Said::You(message)),
        );
    }
}

/// A conversation, with an agent of its own.
#[derive(Default)]
pub(super) struct Thread {
    pub(super) said: Vec<Said>,
    pub(super) running: Option<Running>,
    /// Waiting for the agent to finish answering.
    pub(super) busy: bool,
    /// How much of its agent's context the conversation fills, and how much it holds, in tokens, as last said.
    pub(super) context: Option<u64>,
    pub(super) window: Option<u64>,
    /// Messages sent while it was answering, each said in turn once it's done, and shown apart until then, so an
    /// answer coming in isn't split by them. Each is numbered by `queued`, which keys its element and takes it back.
    pub(super) waiting: VecDeque<(u64, String)>,
    pub(super) queued: u64,
    /// It finished answering while another conversation showed, and hasn't been looked at since.
    pub(super) unseen: bool,
    /// The agent's session for this conversation, and which agent it's with.
    pub(super) session: Option<(AgentKind, Session)>,
    /// Lines the agent wrote on stderr lately, to say why it stopped if it does.
    pub(super) complaints: Arc<Mutex<String>>,
    /// When it was last spoken to, by the panel's count of messages.
    pub(super) used: u64,
    /// How much of `said` is in its file.
    pub(super) saved: usize,
    /// Its file couldn't be written, which has been said once.
    pub(super) unkept: bool,
    /// What its ACP agent lets be chosen, as it last said.
    pub(super) settings: Vec<Setting>,
    /// Its agent was chosen something it takes only on starting, so it's started again for the next message.
    pub(super) stale: bool,
    /// Choices made before its ACP agent started, as `(setting, value)`, sent once the agent says what it offers.
    pub(super) pending: Vec<(String, String)>,
    /// The commands its ACP agent takes, as it last said, for the `/` menu.
    pub(super) commands: Vec<AgentCommand>,
    /// Tasks in its answers ticked or unticked since its agent was last spoken to, for the next message to tell it:
    /// each as the answer's index, where its box is, whether it's ticked now, and the task.
    pub(super) ticks: Vec<Tick>,
}

/// A task ticked or unticked in an answer: the answer's index in the conversation, where its box is, whether it's
/// ticked now, and the task.
pub(super) type Tick = (usize, usize, bool, String);

/// A conversation's topic, as the app names it, or none for nothing in particular.
pub(super) type Topic = Option<String>;

/// A conversation as its file has it, with its agent's session to go on with; empty if there's no file, or it
/// can't be read.
pub(super) fn load(file: Option<PathBuf>) -> Thread {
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

/// How `said` is kept, if it is: its thinking isn't.
pub(super) fn entry(said: &Said) -> Option<Entry> {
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
