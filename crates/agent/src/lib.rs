//! A coding agent of your own, such as Claude Code or Pi, run by an app to talk about what the app shows. The app runs
//! the program the person already has, signed in as they are, so a conversation is paid for as their own use of it
//! is. It talks to each over a headless protocol, a line of JSON each way, which comes in three kinds: Claude Code's
//! stream-json, the RPC that Pi and Pi in Go share, and the Agent Client Protocol ([`acp`]), which oh-my-pi speaks and
//! so does any [`AcpAgent`] the person names. [`Talk`] talks to any of them.
//!
//! The agent is given only the app's own tools. Claude Code and oh-my-pi get the app's MCP server and none of their own
//! tools. So do Pi and Pi in Go with MCP built in, given the server in a project file in the folder they work in
//! ([`AgentKind::project_mcp`]), trusted for the run. Another ACP agent gets the server, and is refused permission for
//! anything else it asks to do, though what it does without asking is its own. A Pi or Pi in Go too old for MCP gets
//! its shell, is told to run only the app's command, and works in an empty folder, which steers it but doesn't confine
//! it.
//!
//! A briefing can also give the agent a folder to read with its own tools ([`Briefing::reads`]), such as the checkout
//! of the pull request being reviewed: Claude Code and the Pi family get their tools that read, and nothing that
//! writes or runs a command, and an ACP agent works in the folder and is allowed what it asks to read or search in it.
//!
//! [`transcript`] keeps each conversation in a file, and [`path`] finds the agents and gives them the app's command.
//! `typecase::agent` is the panel that shows a conversation.

pub mod acp;
pub mod discovery;
pub mod path;
pub mod registry;
pub mod settings;
pub mod transcript;

pub use settings::{AcpChoice, Choice, Chosen, Setting, SettingKind};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Which program an Agent is.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    #[default]
    Claude,
    Pi,
    Omp,
    Pig,
    /// An agent that speaks ACP, run as an [`AcpAgent`] says.
    Acp,
}

/// An agent that speaks the Agent Client Protocol, by the command the person or the app gives: `gemini --acp`,
/// `opencode acp`, or one [`registry::prepare`] made ready from the ACP registry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AcpAgent {
    /// What it's called in the panel: `Gemini`.
    pub label: String,
    /// The program, found on the agent's `PATH` if it isn't a path, and its arguments.
    pub command: String,
    pub args: Vec<String>,
    /// What it's run with in its environment besides the panel's own.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub env: std::collections::BTreeMap<String, String>,
}

impl AcpAgent {
    /// `command` run with no arguments, called `label` in the panel.
    pub fn new(label: impl Into<String>, command: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            command: command.into(),
            args: Vec::new(),
            env: Default::default(),
        }
    }

    /// Run with `args`.
    pub fn args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// With `value` for `name` in its environment, besides the panel's own.
    pub fn env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(name.into(), value.into());
        self
    }
}

/// An MCP server the agent is given: the app's, or one of the person's own beside it ([`Briefing::with_servers`]).
/// The agent may use these servers' tools and nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Server {
    /// What it's called: its tools reach the agent as `mcp__<name>__<tool>`.
    pub name: String,
    /// The program that serves it, usually the app's own binary, and its arguments.
    pub command: String,
    pub args: Vec<String>,
    /// A variable the server is given the agent's name in, so what it writes says who wrote it. The Pi family's
    /// shell is given it too, for the app's command.
    pub agent_variable: Option<String>,
    /// What it's run with in its environment besides the agent's, as an API key.
    pub env: std::collections::BTreeMap<String, String>,
    /// The name its program answers to as a command line too, as another app's does (`corkboard`), put on the
    /// agent's `PATH` by it, for an agent with a shell.
    pub cli: Option<String>,
}

impl Server {
    /// The server called `name`, served by `command` with no arguments.
    pub fn new(name: impl Into<String>, command: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            command: command.into(),
            args: Vec::new(),
            agent_variable: None,
            env: Default::default(),
            cli: None,
        }
    }

    /// Its program is a command line too, put on the agent's `PATH` as `name`.
    pub fn cli(mut self, name: impl Into<String>) -> Self {
        self.cli = Some(name.into());
        self
    }

    /// With `value` for `name` in its environment.
    pub fn env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(name.into(), value.into());
        self
    }

    /// Its environment: the agent's name in [`Server::agent_variable`], if it takes it, and its own.
    fn environment(&self, agent: &str) -> std::collections::BTreeMap<String, String> {
        let mut env = self.env.clone();
        if let Some(variable) = &self.agent_variable {
            env.insert(variable.clone(), agent.to_string());
        }
        env
    }

    /// Served by the command with `args`.
    pub fn args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Given the agent's name in `variable`.
    pub fn agent_variable(mut self, variable: impl Into<String>) -> Self {
        self.agent_variable = Some(variable.into());
        self
    }
}

/// The MCP servers `text` declares, as they're written to be pasted into Claude Desktop, Cursor or Claude Code:
/// `{"mcpServers": {"name": {"command": …, "args": […], "env": {…}}}}`, or the servers without `mcpServers` around
/// them, or one server's own `{"command": …}` named `name`. A server over HTTP, with a `url` and no `command`, isn't
/// one an agent here can be given yet, and says so.
pub fn servers_from_json(text: &str, name: Option<&str>) -> Result<Vec<Server>, String> {
    let value: Value =
        serde_json::from_str(text.trim()).map_err(|error| format!("That isn't JSON: {error}"))?;
    let declared = value.get("mcpServers").unwrap_or(&value);
    let Some(entries) = declared.as_object() else {
        return Err("That's JSON, but not MCP servers.".to_string());
    };
    let one = entries.contains_key("command") || entries.contains_key("url");
    let entries: Vec<(String, &Value)> = if one {
        let name = name
            .filter(|name| !name.trim().is_empty())
            .ok_or("That's one server without a name: give it one.")?;
        vec![(name.trim().to_string(), declared)]
    } else {
        entries
            .iter()
            .map(|(name, entry)| (name.clone(), entry))
            .collect()
    };
    let mut servers = vec![];
    for (name, entry) in entries {
        let Some(command) = entry.get("command").and_then(Value::as_str) else {
            return Err(if entry.get("url").is_some() {
                format!(
                    "{name} is reached over HTTP, which the agent can't be given yet: only one it runs."
                )
            } else {
                format!("{name} has no command to run.")
            });
        };
        let mut server = Server::new(name, command);
        server.args = entry
            .get("args")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|arg| arg.as_str().map(str::to_string))
            .collect();
        for (variable, value) in entry
            .get("env")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Some(value) = value.as_str() {
                server = server.env(variable.clone(), value);
            }
        }
        servers.push(server);
    }
    if servers.is_empty() {
        return Err("That has no MCP servers in it.".to_string());
    }
    Ok(servers)
}

/// `servers` as [`servers_from_json`] reads them, for the person to see and change.
pub fn servers_to_json(servers: &[Server]) -> String {
    let mut declared = serde_json::Map::new();
    for server in servers {
        let mut entry = json!({ "command": server.command, "args": server.args });
        if !server.env.is_empty() {
            entry["env"] = json!(server.env);
        }
        declared.insert(server.name.clone(), entry);
    }
    format!("{:#}", json!({ "mcpServers": declared }))
}

/// Everything an Agent needs to start: what to tell it about the app, and how to reach the app's MCP server.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Briefing {
    /// Appended to the agent's own system prompt.
    pub prompt: String,
    pub server: Server,
    /// The person's own MCP servers, given beside the app's, whose tools the agent may use too: another app's, such
    /// as Corkboard's, or a service's.
    pub servers: Vec<Server>,
    /// A folder the agent may read with its own tools, but not change: [`Briefing::reads`].
    pub reads: Option<std::path::PathBuf>,
}

impl Briefing {
    pub fn new(prompt: impl Into<String>, server: Server) -> Self {
        Self {
            prompt: prompt.into(),
            server,
            servers: Vec::new(),
            reads: None,
        }
    }

    /// Lets the agent read `folder`, an absolute path, with its own tools, beside the app's, such as the checkout of
    /// the pull request it's asked about. It's given only the tools that read: Claude Code its `Read`, `Grep` and
    /// `Glob`, with the folder added to the ones it works in (`--add-dir`); Pi and Pi in Go their `read`, `grep`,
    /// `find` and `ls`, and told where the folder is; oh-my-pi the same but for `ls`, which it has none of, over ACP. An ACP agent works in the folder,
    /// and is allowed what it asks to read or search there, and still refused anything that changes a file or runs a
    /// command. Nothing is written into the folder.
    pub fn reads(mut self, folder: impl Into<std::path::PathBuf>) -> Self {
        self.reads = Some(folder.into());
        self
    }

    /// With the person's own MCP servers beside the app's. One named as the app's is left out.
    pub fn with_servers(mut self, servers: impl IntoIterator<Item = Server>) -> Self {
        let app = self.server.name.clone();
        self.servers = servers
            .into_iter()
            .filter(|server| server.name != app)
            .collect();
        self
    }

    /// Every server the agent is given: the app's, then the person's.
    pub fn all_servers(&self) -> impl Iterator<Item = &Server> {
        std::iter::once(&self.server).chain(&self.servers)
    }
}

/// One conversation's session with an agent, so a conversation whose agent was ended goes on where it left off
/// when it starts again.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Session {
    /// A UUID, which Claude Code requires and Pi and Pi in Go accept. An ACP agent names its own, said as
    /// [`Heard::Session`]; until it has, this one's unused.
    pub id: String,
    /// Whether the agent has been started with it before, so it's resumed rather than begun.
    pub begun: bool,
}

impl Session {
    /// A session not yet begun, with an id of its own.
    pub fn new() -> Session {
        Session {
            id: uuid(),
            begun: false,
        }
    }

    /// The session `id`, which the agent has begun, to resume.
    pub fn begun(id: impl Into<String>) -> Session {
        Session {
            id: id.into(),
            begun: true,
        }
    }
}

impl Default for Session {
    fn default() -> Session {
        Session::new()
    }
}

/// A random (version 4) UUID, from the standard library's randomly seeded hasher, which is random enough to keep
/// sessions apart.
fn uuid() -> String {
    use std::hash::{BuildHasher as _, RandomState};
    let state = RandomState::new();
    let high = state.hash_one(1u8);
    let low = state.hash_one(2u8);
    let bits = (u128::from(high) << 64 | u128::from(low)) & !(0xf000 << 64) & !(0xc000_u128 << 48);
    let bits = bits | 0x4000 << 64 | 0x8000_u128 << 48;
    let hex = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

impl AgentKind {
    /// Every kind, in the order a settings window lists them.
    pub const ALL: [AgentKind; 5] = [
        AgentKind::Claude,
        AgentKind::Pi,
        AgentKind::Omp,
        AgentKind::Pig,
        AgentKind::Acp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AgentKind::Claude => "Claude Code",
            AgentKind::Pi => "Pi",
            AgentKind::Omp => "oh-my-pi",
            AgentKind::Pig => "PiG",
            AgentKind::Acp => "ACP agent",
        }
    }

    /// The command that runs it, found on the `PATH`. An ACP agent's is its [`AcpAgent`]'s, so it has none here.
    pub fn program(self) -> &'static str {
        match self {
            AgentKind::Claude => "claude",
            AgentKind::Pi => "pi",
            AgentKind::Omp => "omp",
            AgentKind::Pig => "pig",
            AgentKind::Acp => "",
        }
    }

    /// Whether it can go on with a session after it's been ended, rather than be told what was said. Each can: an ACP
    /// agent that turns out not to is begun again.
    pub fn resumes(self) -> bool {
        true
    }

    /// Whether it speaks the Agent Client Protocol, and so is talked to through [`acp::Acp`].
    pub fn speaks_acp(self) -> bool {
        matches!(self, AgentKind::Omp | AgentKind::Acp)
    }

    /// Whether the app names its sessions, as [`Session::new`] does; an ACP agent names its own.
    pub fn takes_session_id(self) -> bool {
        !self.speaks_acp()
    }

    /// The arguments that start it headless, speaking JSON on stdin and stdout, kept to the app's tools, in `session`.
    /// `mcp` says a Pi or Pi in Go has MCP built in (`path::has_builtin_mcp`), and is given the app's server by
    /// [`AgentKind::project_mcp`]'s file; without it, it has its shell. An ACP agent is given its session once it's
    /// started, and another ACP agent's arguments are its [`AcpAgent`]'s, so it has none here.
    pub fn arguments(
        self,
        briefing: &Briefing,
        session: &Session,
        mcp: bool,
        chosen: &Chosen,
    ) -> Vec<String> {
        let mut arguments = self.headless(briefing, mcp);
        // An ACP agent's are chosen over ACP, once it's started.
        let (model, effort) = match self {
            AgentKind::Claude => ("--model", "--effort"),
            AgentKind::Pi | AgentKind::Pig => ("--model", "--thinking"),
            AgentKind::Omp | AgentKind::Acp => ("", ""),
        };
        if !model.is_empty() {
            for (flag, value) in [(model, &chosen.model), (effort, &chosen.effort)] {
                if let Some(value) = value {
                    arguments.extend([flag.to_string(), value.clone()]);
                }
            }
        }
        match self {
            AgentKind::Claude if session.begun => {
                arguments.extend(["--resume".to_string(), session.id.clone()]);
            }
            AgentKind::Claude => arguments.extend(["--session-id".to_string(), session.id.clone()]),
            // These make the session if it's missing, and go on with it if it's there.
            AgentKind::Pi | AgentKind::Pig => {
                arguments.extend(["--session-id".to_string(), session.id.clone()]);
            }
            AgentKind::Omp | AgentKind::Acp => {}
        }
        arguments
    }

    fn headless(self, briefing: &Briefing, mcp: bool) -> Vec<String> {
        let reads = briefing.reads.as_ref();
        match self {
            AgentKind::Claude => {
                // Its tools that read, kept to the folders it works in, which the folder to read is added to. They're
                // not added to `--allowedTools`: that would let them read anywhere without asking, where now a read
                // outside those folders asks, and with no one to ask, is refused.
                let (folder, tools) = match reads {
                    Some(folder) => (
                        vec!["--add-dir".to_string(), folder.display().to_string()],
                        CLAUDE_READS.join(","),
                    ),
                    None => (vec![], String::new()),
                };
                let mut arguments = vec![
                    "-p".to_string(),
                    "--verbose".to_string(),
                    "--input-format".to_string(),
                    "stream-json".to_string(),
                    "--output-format".to_string(),
                    "stream-json".to_string(),
                    "--include-partial-messages".to_string(),
                    // Only the app's server, not every one the person has set up, so it starts quickly.
                    "--strict-mcp-config".to_string(),
                    "--mcp-config".to_string(),
                    self.mcp_config(briefing),
                ];
                arguments.extend(folder);
                arguments.extend([
                    // None of its own tools but those that read, only the app's server's. Allowing Bash for the app's
                    // command alone isn't enough: Claude Code runs commands it judges read-only, such as `ls` or
                    // `cat`, without asking.
                    "--tools".to_string(),
                    tools,
                    "--allowedTools".to_string(),
                    briefing
                        .all_servers()
                        .map(|server| format!("mcp__{}", server.name))
                        .collect::<Vec<_>>()
                        .join(","),
                    "--append-system-prompt".to_string(),
                    briefing.prompt.clone(),
                ]);
                arguments
            }
            // oh-my-pi reads `--flag=value`; the others read either, so each takes the form it documents. Its tools are
            // none of its own but those that read, if it's given a folder: the app's MCP server's still reach it, as
            // it's given them over ACP, and it works in the folder.
            AgentKind::Omp => vec![
                "acp".to_string(),
                format!(
                    "--tools={}",
                    if reads.is_some() {
                        OMP_READS.join(",")
                    } else {
                        String::new()
                    }
                ),
                format!("--append-system-prompt={}", briefing.prompt),
            ],
            AgentKind::Acp => vec![],
            // Trusting the folder's own files for the run, so the app's server in it is read, and only its tools.
            // They work in the app's folder, where its project file is, so they're told where the one to read is.
            AgentKind::Pi | AgentKind::Pig => {
                let mut tools: Vec<String> = if mcp {
                    briefing
                        .all_servers()
                        .map(|server| format!("mcp__{}__*", tool_name(&server.name)))
                        .collect()
                } else {
                    vec!["bash".to_string()]
                };
                if reads.is_some() {
                    tools.extend(PI_READS.map(str::to_string));
                }
                let mut arguments = vec!["--mode".to_string(), "rpc".to_string()];
                if mcp {
                    arguments.push("--approve".to_string());
                }
                arguments.extend([
                    "--tools".to_string(),
                    tools.join(","),
                    "--append-system-prompt".to_string(),
                    match reads {
                        Some(folder) => format!(
                            "{}\n\nYou may read the folder {} with your read, grep, find and ls tools, giving them its \
                             absolute path. Change nothing in it.",
                            briefing.prompt,
                            folder.display()
                        ),
                        None => briefing.prompt.clone(),
                    },
                ]);
                arguments
            }
        }
    }

    /// For Pi and Pi in Go, the project file that gives them the app's server, relative to the folder they work in, and
    /// what's in it: `.pi/mcp.json` or `.pig/mcp.json`, the server declared to the model as its own tools are
    /// (`"exposure": "direct"`), given `agent`, the agent's name, if it asks.
    pub fn project_mcp(self, briefing: &Briefing, agent: &str) -> Option<(&'static str, String)> {
        let file = match self {
            AgentKind::Pi => ".pi/mcp.json",
            AgentKind::Pig => ".pig/mcp.json",
            _ => return None,
        };
        let mut servers = serde_json::Map::new();
        for server in briefing.all_servers() {
            let mut entry =
                json!({ "command": server.command, "args": server.args, "exposure": "direct" });
            let env = server.environment(agent);
            if !env.is_empty() {
                entry["env"] = json!(env);
            }
            servers.insert(server.name.clone(), entry);
        }
        let config = json!({ "mcpServers": servers });
        Some((file, format!("{config:#}\n")))
    }

    /// Claude Code's MCP configuration: only the briefing's servers, each given the agent's name if it asks for it.
    /// Written out, not built with `json!`, so the keys keep this order however serde_json is built.
    fn mcp_config(self, briefing: &Briefing) -> String {
        let entries: Vec<String> = briefing
            .all_servers()
            .map(|server| {
                let args: Vec<String> = server
                    .args
                    .iter()
                    .map(|arg| Value::from(arg.as_str()).to_string())
                    .collect();
                let env: Vec<String> = server
                    .environment(self.label())
                    .iter()
                    .map(|(name, value)| {
                        format!(
                            "{}:{}",
                            Value::from(name.as_str()),
                            Value::from(value.as_str())
                        )
                    })
                    .collect();
                let env = if env.is_empty() {
                    String::new()
                } else {
                    format!(r#","env":{{{}}}"#, env.join(","))
                };
                format!(
                    r#"{}:{{"command":{},"args":[{}]{env}}}"#,
                    Value::from(server.name.as_str()),
                    Value::from(server.command.as_str()),
                    args.join(",")
                )
            })
            .collect();
        format!(r#"{{"mcpServers":{{{}}}}}"#, entries.join(","))
    }

    /// The line that sends the agent `message` from the person, for the protocols that need nothing set up first. An
    /// ACP agent needs its session, so it's sent through [`Talk`], and this is its `session/prompt` with none.
    pub fn say(self, message: &str) -> String {
        match self {
            AgentKind::Claude => json!({
                "type": "user",
                "message": { "role": "user", "content": [{ "type": "text", "text": message }] },
            }),
            AgentKind::Pi | AgentKind::Pig => json!({ "type": "prompt", "message": message }),
            AgentKind::Omp | AgentKind::Acp => json!({
                "jsonrpc": "2.0",
                "method": "session/prompt",
                "params": { "prompt": [{ "type": "text", "text": message }] },
            }),
        }
        .to_string()
    }

    /// The line that stops what the agent is doing, if its protocol has one. Claude Code's has none; it's stopped by
    /// ending it. An ACP agent's names its session, so it's [`Talk::stop`].
    pub fn stop(self) -> Option<String> {
        match self {
            AgentKind::Claude | AgentKind::Omp | AgentKind::Acp => None,
            AgentKind::Pi | AgentKind::Pig => Some(json!({ "type": "abort" }).to_string()),
        }
    }

    /// What `line`, from the agent's stdout, says. A line it doesn't know says nothing. For an ACP agent, it's only
    /// what its updates say: [`Talk::hear`] reads the rest.
    pub fn hear(self, line: &str) -> Vec<Heard> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        match self {
            AgentKind::Claude => hear_claude(&line),
            AgentKind::Pi | AgentKind::Pig => hear_pi(&line),
            AgentKind::Omp | AgentKind::Acp if line["method"] == "session/update" => {
                acp::update(&line["params"]["update"])
            }
            AgentKind::Omp | AgentKind::Acp => vec![],
        }
    }
}

/// Claude Code's tools that read files and change nothing, given with a folder to read.
const CLAUDE_READS: [&str; 3] = ["Read", "Grep", "Glob"];

/// Pi's tools that read files and change nothing, as its `--help` gives them for read-only use; Pi in Go names theirs
/// the same.
const PI_READS: [&str; 4] = ["read", "grep", "find", "ls"];

/// oh-my-pi's: it has no `ls`, and refuses to start when `--tools` names a tool it doesn't have (`Unknown tool in
/// --tools: ls`), as 18.8.5 does.
const OMP_READS: [&str; 3] = ["read", "grep", "find"];

/// Talking to an agent, whatever its protocol: the line protocols need nothing kept, and ACP needs its [`acp::Acp`].
#[derive(Debug)]
pub enum Talk {
    Lines(AgentKind),
    Acp(Box<acp::Acp>),
}

impl Talk {
    /// How to talk to `kind`, working in `cwd`, an absolute path, in `session`, and the lines to send it first. `agent`
    /// is its name, which the app's MCP server is given if it asks.
    pub fn new(
        kind: AgentKind,
        briefing: &Briefing,
        agent: &str,
        session: &Session,
        cwd: &str,
        chosen: &Chosen,
    ) -> (Talk, Vec<String>) {
        if !kind.speaks_acp() {
            return (Talk::Lines(kind), vec![]);
        }
        let resume = session.begun.then(|| session.id.clone());
        // oh-my-pi is given the briefing on its command line.
        let mut acp = acp::Acp::new(
            cwd,
            briefing,
            agent,
            resume,
            kind == AgentKind::Omp,
            chosen.clone(),
        );
        let open = acp.open();
        (Talk::Acp(Box::new(acp)), vec![open])
    }

    /// The lines that send the agent `message`: none yet from an ACP agent that isn't ready, which sends it once it is.
    pub fn say(&mut self, message: &str) -> Vec<String> {
        match self {
            Talk::Lines(kind) => vec![kind.say(message)],
            Talk::Acp(acp) => acp.say(message),
        }
    }

    /// The line that stops the agent answering, if there's one.
    pub fn stop(&mut self) -> Option<String> {
        match self {
            Talk::Lines(kind) => kind.stop(),
            Talk::Acp(acp) => acp.stop(),
        }
    }

    /// The line that chooses `value` for the agent's setting `id`, for an ACP agent, which chooses as it runs. Claude
    /// Code and the Pi family take theirs on their command lines, so they're started again instead, and have none.
    pub fn choose(&mut self, id: &str, value: &str) -> Option<String> {
        match self {
            Talk::Lines(_) => None,
            Talk::Acp(acp) => acp.choose(id, value),
        }
    }

    pub fn hear(&mut self, line: &str) -> Vec<Heard> {
        match self {
            Talk::Lines(kind) => kind.hear(line),
            Talk::Acp(acp) => acp.hear(line),
        }
    }
}

/// What an Agent says, as an app shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// More of its reply.
    Text(String),
    /// More of its thinking, as it thinks before answering.
    Thought(String),
    /// It's using a tool: the call's id, which tool, and with what.
    Tool {
        id: String,
        name: String,
        input: String,
    },
    /// The tool call `id` has finished, or failed.
    ToolEnded { id: String, failed: bool },
    /// How much of its context the conversation fills, in tokens, and how much it holds, as far as either is known.
    Usage {
        used: Option<u64>,
        size: Option<u64>,
    },
    /// It's finished answering, and waits for the next message.
    Done,
    /// It couldn't answer.
    Failed(String),
    /// A line to send straight back: the answer to a question it can't wait on the person for, or the next step of
    /// setting up an ACP agent's session.
    Answer(String),
    /// An ACP agent named the conversation's session, to go on with when it's next started.
    Session(String),
    /// What an ACP agent lets be chosen, as it says when its session begins and whenever it changes.
    Settings(Vec<Setting>),
    /// The commands an ACP agent takes as `/name` at the start of a message, as it says when its session begins and
    /// whenever they change: Codex's `/review`, OpenCode's `/init`.
    Commands(Vec<AgentCommand>),
}

/// A command an ACP agent takes at the start of a message, as `/name` and then what it's given.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AgentCommand {
    /// `review`, without the slash.
    pub name: String,
    pub description: String,
    /// What to write after it, if it takes anything: `the files to look at`.
    pub hint: Option<String>,
}

impl AgentCommand {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}

fn hear_claude(line: &Value) -> Vec<Heard> {
    match line["type"].as_str() {
        // The reply comes as it's written; the tools once their input is whole, in the message that follows.
        Some("stream_event") => {
            let event = &line["event"];
            match (event["type"].as_str(), event["delta"]["type"].as_str()) {
                (Some("content_block_delta"), Some("text_delta")) => text(&event["delta"]["text"])
                    .map(|text| Heard::Text(text.to_string()))
                    .into_iter()
                    .collect(),
                (Some("content_block_delta"), Some("thinking_delta")) => {
                    text(&event["delta"]["thinking"])
                        .map(|text| Heard::Thought(text.to_string()))
                        .into_iter()
                        .collect()
                }
                _ => vec![],
            }
        }
        Some("assistant") => {
            let message = &line["message"];
            let mut heard: Vec<Heard> = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|block| block["type"] == "tool_use")
                .map(|block| tool(&block["id"], &block["name"], &block["input"]))
                .collect();
            // What the model was given, read and written so far, which is what the conversation fills.
            let usage = &message["usage"];
            let used: u64 = [
                "input_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
                "output_tokens",
            ]
            .iter()
            .filter_map(|key| usage[key].as_u64())
            .sum();
            if used > 0 {
                heard.push(Heard::Usage {
                    used: Some(used),
                    size: None,
                });
            }
            heard
        }
        // Each tool's result comes back to it as a message of the user's.
        Some("user") => line["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "tool_result")
            .filter_map(|block| {
                Some(Heard::ToolEnded {
                    id: block["tool_use_id"].as_str()?.to_string(),
                    failed: block["is_error"] == true,
                })
            })
            .collect(),
        Some("result") => {
            let mut heard = vec![];
            // The context window is said only at the end, by model.
            let size = line["modelUsage"]
                .as_object()
                .into_iter()
                .flat_map(|models| models.values())
                .filter_map(|model| model["contextWindow"].as_u64())
                .max();
            if size.is_some() {
                heard.push(Heard::Usage { used: None, size });
            }
            if line["is_error"] == true {
                let why = text(&line["result"]).unwrap_or("The agent stopped with an error.");
                heard.push(Heard::Failed(why.to_string()));
            } else {
                heard.push(Heard::Done);
            }
            heard
        }
        _ => vec![],
    }
}

fn hear_pi(line: &Value) -> Vec<Heard> {
    match line["type"].as_str() {
        Some("message_update") => {
            let event = &line["assistantMessageEvent"];
            match event["type"].as_str() {
                Some("text_delta") => text(&event["delta"])
                    .map(|text| Heard::Text(text.to_string()))
                    .into_iter()
                    .collect(),
                Some("thinking_delta") => text(&event["delta"])
                    .map(|text| Heard::Thought(text.to_string()))
                    .into_iter()
                    .collect(),
                _ => vec![],
            }
        }
        Some("tool_execution_start") => {
            vec![tool(&line["toolCallId"], &line["toolName"], &line["args"])]
        }
        Some("tool_execution_end") => line["toolCallId"]
            .as_str()
            .map(|id| Heard::ToolEnded {
                id: id.to_string(),
                failed: line["isError"] == true,
            })
            .into_iter()
            .collect(),
        // A reply that's finished says what it took, which is what the conversation fills.
        Some("message_end")
            if line["message"]["role"] == "assistant"
                && line["message"]["stopReason"] != "error"
                && line["message"]["usage"]["totalTokens"].as_u64().is_some() =>
        {
            vec![Heard::Usage {
                used: line["message"]["usage"]["totalTokens"].as_u64(),
                size: None,
            }]
        }
        // A reply that failed, as one the provider refused, says why when it ends, and the run settles after.
        Some("message_end")
            if line["message"]["role"] == "assistant"
                && line["message"]["stopReason"] == "error" =>
        {
            let why = text(&line["message"]["errorMessage"]).unwrap_or("The agent's model failed.");
            vec![Heard::Failed(why.to_string())]
        }
        // Settled, not ended: a run can end and still go on to retry or a queued message. Pi says `agent_settled` and
        // oh-my-pi `session_settled`; any other `…_settled` is taken the same way, so a fork that names it its own way
        // doesn't leave the panel waiting on an answer that's finished.
        Some(kind) if kind.ends_with("_settled") => vec![Heard::Done],
        // An extension's dialog blocks the agent until it's answered. The panel has no way to ask, and the only one
        // allowed is the app's own, so each is turned down: a guard asking to allow a command refuses it.
        Some("extension_ui_request")
            if matches!(
                line["method"].as_str(),
                Some("select" | "confirm" | "input" | "editor")
            ) =>
        {
            let id = line["id"].clone();
            vec![Heard::Answer(
                json!({ "type": "extension_ui_response", "id": id, "cancelled": true }).to_string(),
            )]
        }
        Some("response") if line["success"] == false => {
            let why = text(&line["error"]).unwrap_or("The agent refused the message.");
            vec![Heard::Failed(why.to_string())]
        }
        _ => vec![],
    }
}

/// A server's name as Pi and Pi in Go put it in its tools' names: anything but a letter, digit or `_` is `_`.
fn tool_name(server: &str) -> String {
    server
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A tool's use, said briefly: a shell command as it was typed, an MCP tool by its own name, without its server's,
/// and its input, with the call's id.
fn tool(id: &Value, name: &Value, input: &Value) -> Heard {
    let name = name.as_str().unwrap_or("tool");
    let name = name
        .strip_prefix("mcp__")
        .and_then(|rest| rest.split_once("__"))
        .map_or(name, |(_, tool)| tool);
    let input = match input["command"].as_str() {
        Some(command) => command.to_string(),
        None if input.as_object().is_some_and(serde_json::Map::is_empty) => String::new(),
        None if input.is_null() => String::new(),
        None => input.to_string(),
    };
    Heard::Tool {
        id: id.as_str().unwrap_or_default().to_string(),
        name: name.to_string(),
        input,
    }
}

/// The longest a value in a tool call's label runs before it's cut short.
const LABEL_VALUE_MOST: usize = 48;

/// A tool call's input as a person reads it: a flat object's values joined with " · " (`{"pull":"acme/api#2"}` is
/// `acme/api#2`), each cut short if long, and anything else, a shell command or nested input, as it is. The input is
/// kept as it came, for copying; this is only what's shown.
pub fn tool_label(input: &str) -> String {
    let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(input) else {
        return input.to_string();
    };
    let mut values = Vec::with_capacity(fields.len());
    for value in fields.values() {
        let said = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(yes) => yes.to_string(),
            Value::Null => continue,
            // Nested input doesn't read as a line, so it's shown as it came.
            Value::Array(_) | Value::Object(_) => return input.to_string(),
        };
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
        values.push(match said.char_indices().nth(LABEL_VALUE_MOST) {
            Some((cut, _)) => format!("{}…", &said[..cut]),
            None => said,
        });
    }
    values.join(" · ")
}

/// `message` with what's being looked at named before it, so the agent knows what "this one" is.
pub fn about(message: &str, looking_at: Option<&str>) -> String {
    match looking_at {
        Some(topic) => format!("(I'm looking at {topic}.)\n\n{message}"),
        None => message.to_string(),
    }
}

/// What `kind` lets be chosen, its model and effort, asked without a conversation, so they can be chosen before one
/// starts. Claude Code's are what its command line takes, and Pi's need only its list of models; oh-my-pi and an ACP
/// agent (`acp`, which the app's settings give) are started in `folder`, asked for a session and ended, which takes a
/// moment, so this is for a thread of its own. `chosen` is shown as current where it's offered.
pub fn offered(
    kind: AgentKind,
    acp: Option<&AcpAgent>,
    folder: &std::path::Path,
    search: &str,
    chosen: &Chosen,
) -> Result<Vec<Setting>, String> {
    let find = |name: &str| {
        path::find(name, search)
            .ok_or_else(|| format!("{name} isn't installed, or isn't on the PATH"))
    };
    let (program, args, env) = match (kind, acp) {
        (AgentKind::Claude, _) => return Ok(settings::line_settings(kind, &[], chosen)),
        (AgentKind::Pi | AgentKind::Pig, _) => {
            let models = path::models(&find(kind.program())?, search);
            return Ok(settings::line_settings(kind, &models, chosen));
        }
        (AgentKind::Acp, None) => return Err("no ACP agent is chosen".to_string()),
        (AgentKind::Acp, Some(acp)) => (find(&acp.command)?, acp.args.clone(), acp.env.clone()),
        (AgentKind::Omp, _) => {
            let briefing = Briefing::new(String::new(), Server::new(String::new(), String::new()));
            let args = kind.arguments(&briefing, &Session::new(), false, chosen);
            (find(kind.program())?, args, Default::default())
        }
    };
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let mut offered = acp::offered(&program, &args, &env, folder, search)?;
    for setting in &mut offered {
        if let Some(value) = chosen.of(setting.kind)
            && setting.choices.iter().any(|choice| choice.value == value)
        {
            setting.current = Some(value.to_string());
        }
    }
    Ok(offered)
}

#[cfg(test)]
mod tests {
    use super::{AgentKind, Briefing, Chosen, Heard, Server, Session, about, tool_label};

    #[test]
    fn a_tool_calls_flat_input_reads_as_its_values() {
        assert_eq!(tool_label(r#"{"pull":"acme/api#2"}"#), "acme/api#2");
        assert_eq!(
            tool_label(r#"{"path":"src/pool.rs","line":12,"exact":true,"none":null}"#),
            "src/pool.rs · 12 · true"
        );
        assert_eq!(tool_label("{}"), "");
        let long = format!(r#"{{"query":"{}"}}"#, "x".repeat(60));
        assert_eq!(tool_label(&long), format!("{}…", "x".repeat(48)));
    }

    #[test]
    fn a_tool_calls_command_or_nested_input_is_shown_as_it_came() {
        assert_eq!(tool_label("ls -la"), "ls -la");
        let nested = r#"{"edits":[{"line":1}]}"#;
        assert_eq!(tool_label(nested), nested);
    }

    fn heard(kind: AgentKind, lines: &str) -> Vec<Heard> {
        lines.lines().flat_map(|line| kind.hear(line)).collect()
    }

    fn briefing(prompt: &str) -> Briefing {
        Briefing::new(
            prompt,
            Server::new("redpen", "/Applications/Red Pen.app/Contents/MacOS/redpen")
                .args(["mcp"])
                .agent_variable("REDPEN_AGENT"),
        )
    }

    #[test]
    fn pasted_mcp_servers_are_read_however_they_were_written_to_be_pasted() {
        use super::{servers_from_json, servers_to_json};
        let desktop = r#"{"mcpServers": {"corkboard": {"command": "corkboard", "args": ["mcp"]},
            "linear": {"command": "npx", "args": ["-y", "@linear/mcp"], "env": {"LINEAR_API_KEY": "k"}}}}"#;
        let servers = servers_from_json(desktop, None).unwrap();
        assert_eq!(servers.len(), 2);
        assert_eq!(
            servers[0],
            Server::new("corkboard", "corkboard").args(["mcp"])
        );
        assert_eq!(servers[1].env["LINEAR_API_KEY"], "k");
        // Back as it was read, to be changed and pasted again.
        assert_eq!(
            servers_from_json(&servers_to_json(&servers), None).unwrap(),
            servers
        );
        // Without `mcpServers` around them, or one server's own, named.
        let bare = r#"{"corkboard": {"command": "corkboard", "args": ["mcp"]}}"#;
        assert_eq!(servers_from_json(bare, None).unwrap()[0].name, "corkboard");
        let one = r#"{"command": "corkboard", "args": ["mcp"]}"#;
        assert!(servers_from_json(one, None).is_err(), "needs a name");
        assert_eq!(
            servers_from_json(one, Some("cork")).unwrap()[0].name,
            "cork"
        );
        // Ones it can't use say why.
        let remote = r#"{"mcpServers": {"remote": {"url": "https://example.com/mcp"}}}"#;
        assert!(
            servers_from_json(remote, None)
                .unwrap_err()
                .contains("HTTP")
        );
        assert!(
            servers_from_json("nope", None)
                .unwrap_err()
                .contains("isn't JSON")
        );
    }

    #[test]
    fn claude_code_and_pi_are_given_the_persons_own_servers_beside_the_apps() {
        let briefing = briefing("Be brief.").with_servers([
            Server::new("corkboard", "corkboard").args(["mcp"]),
            Server::new("redpen", "/elsewhere"),
        ]);
        assert_eq!(
            briefing.servers.len(),
            1,
            "one named as the app's is left out"
        );
        let claude =
            AgentKind::Claude.arguments(&briefing, &Session::new(), true, &Chosen::default());
        let at = |flag: &str| claude[claude.iter().position(|a| a == flag).unwrap() + 1].clone();
        assert!(
            at("--mcp-config").contains(r#""corkboard":{"command":"corkboard","args":["mcp"]}"#)
        );
        assert_eq!(at("--allowedTools"), "mcp__redpen,mcp__corkboard");
        let pi = AgentKind::Pi.arguments(&briefing, &Session::new(), true, &Chosen::default());
        assert!(
            pi.contains(&"mcp__redpen__*,mcp__corkboard__*".to_string()),
            "{pi:?}"
        );
        let (_, config) = AgentKind::Pi.project_mcp(&briefing, "Pi").unwrap();
        assert!(config.contains("\"corkboard\""), "{config}");
    }

    /// Lines from a real Claude Code run, cut down to what's read: a tool, then a reply.
    const CLAUDE: &str = r#"{"type":"system","subtype":"init","session_id":"cbec8e43"}
{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"Bash","input":{}}}}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"command\": \"redpen"}}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"redpen show a/b#1","description":"Show it"}}]}}
{"type":"user","message":{"content":[{"tool_use_id":"t1","type":"tool_result","content":"hi","is_error":false}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"mcp__redpen__pull_request","input":{"pull":"a/b#1"}}],"usage":{"input_tokens":3,"cache_creation_input_tokens":500,"cache_read_input_tokens":12000,"output_tokens":40}}}
{"type":"user","message":{"content":[{"tool_use_id":"t2","type":"tool_result","content":"no such pull request","is_error":true}]}}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Read it."}}}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"It "}}}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"adds tests."}}}
{"type":"assistant","message":{"content":[{"type":"text","text":"It adds tests."}]}}
{"type":"rate_limit_event"}
{"type":"result","subtype":"success","is_error":false,"result":"It adds tests.","session_id":"cbec8e43","modelUsage":{"claude-opus":{"inputTokens":3,"contextWindow":200000}}}"#;

    /// Lines from Pi's RPC documentation, cut down the same way.
    const PI: &str = r#"{"id":"1","type":"response","command":"prompt","success":true}
{"type":"agent_start"}
{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":1,"id":"c1","toolName":"bash"}}
{"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"redpen diff a/b#1"}}
{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","result":{},"isError":false}
{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","contentIndex":0,"delta":"Read it."}}
{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"It "}}
{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"adds tests."}}
{"type":"message_update","assistantMessageEvent":{"type":"text_end","contentIndex":0,"content":"It adds tests."}}
{"type":"message_end","message":{"role":"assistant","stopReason":"stop","usage":{"input":10,"output":5,"cacheRead":900,"cacheWrite":0,"totalTokens":915}}}
{"type":"agent_end","messages":[],"willRetry":false}
{"type":"agent_settled"}"#;

    #[test]
    fn claude_code_is_heard_replying_and_using_tools_then_finishing() {
        assert_eq!(
            heard(AgentKind::Claude, CLAUDE),
            vec![
                Heard::Tool {
                    id: "t1".into(),
                    name: "Bash".into(),
                    input: "redpen show a/b#1".into()
                },
                Heard::ToolEnded {
                    id: "t1".into(),
                    failed: false
                },
                Heard::Tool {
                    id: "t2".into(),
                    name: "pull_request".into(),
                    input: r#"{"pull":"a/b#1"}"#.into()
                },
                Heard::Usage {
                    used: Some(12543),
                    size: None
                },
                Heard::ToolEnded {
                    id: "t2".into(),
                    failed: true
                },
                Heard::Thought("Read it.".into()),
                Heard::Text("It ".into()),
                Heard::Text("adds tests.".into()),
                Heard::Usage {
                    used: None,
                    size: Some(200000)
                },
                Heard::Done,
            ]
        );
    }

    #[test]
    fn pi_and_its_kin_are_heard_the_same_way() {
        let expected = vec![
            Heard::Tool {
                id: "c1".into(),
                name: "bash".into(),
                input: "redpen diff a/b#1".into(),
            },
            Heard::ToolEnded {
                id: "c1".into(),
                failed: false,
            },
            Heard::Thought("Read it.".into()),
            Heard::Text("It ".into()),
            Heard::Text("adds tests.".into()),
            Heard::Usage {
                used: Some(915),
                size: None,
            },
            Heard::Done,
        ];
        for kind in [AgentKind::Pi, AgentKind::Pig] {
            assert_eq!(heard(kind, PI), expected, "{kind:?}");
        }
    }

    #[test]
    fn an_acp_agent_is_set_up_through_talk_and_oh_my_pi_is_one() {
        use super::Talk;
        let briefing = briefing("Be brief.");
        let (mut talk, open) = Talk::new(
            AgentKind::Omp,
            &briefing,
            "oh-my-pi",
            &Session::new(),
            "/tmp/w",
            &Chosen::default(),
        );
        assert!(open[0].contains(r#""method":"initialize""#));
        assert!(talk.say("Hi").is_empty(), "held until the session's ready");
        let (mut talk, open) = Talk::new(
            AgentKind::Pi,
            &briefing,
            "Pi",
            &Session::new(),
            "/tmp/w",
            &Chosen::default(),
        );
        assert!(open.is_empty());
        assert_eq!(talk.say("Hi"), [AgentKind::Pi.say("Hi")]);
    }

    #[test]
    fn pi_and_its_kin_are_heard_finishing_whatever_their_settling_is_called() {
        for kind in [AgentKind::Pi, AgentKind::Pig] {
            assert_eq!(
                heard(kind, r#"{"type":"run_settled"}"#),
                vec![Heard::Done],
                "{kind:?}"
            );
        }
    }

    #[test]
    fn an_agent_that_fails_says_why() {
        let claude = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"Out of credit"}"#;
        assert_eq!(
            heard(AgentKind::Claude, claude),
            vec![Heard::Failed("Out of credit".into())]
        );
        let pi = r#"{"type":"response","command":"prompt","success":false,"error":"No model"}"#;
        assert_eq!(
            heard(AgentKind::Pi, pi),
            vec![Heard::Failed("No model".into())]
        );
    }

    #[test]
    fn a_reply_the_provider_refused_says_why() {
        // As PiG said it, cut down.
        let lines = r#"{"type":"message_end","message":{"role":"user","content":[]}}
{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"error","errorMessage":"OpenAI API error (400): model_not_found"}}
{"type":"agent_settled","aborted":false}"#;
        for kind in [AgentKind::Pi, AgentKind::Pig] {
            assert_eq!(
                heard(kind, lines),
                [
                    Heard::Failed("OpenAI API error (400): model_not_found".into()),
                    Heard::Done
                ],
                "{kind:?}"
            );
        }
    }

    #[test]
    fn an_extensions_question_is_turned_down_and_its_news_ignored() {
        let lines = r#"{"type":"extension_ui_request","id":"u1","method":"confirm","title":"Allow rm?"}
{"type":"extension_ui_request","id":"u2","method":"setStatus","statusKey":"plannotator"}"#;
        let [Heard::Answer(answer)] = &heard(AgentKind::Pi, lines)[..] else {
            panic!("one answer");
        };
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(answer).unwrap(),
            serde_json::json!({ "type": "extension_ui_response", "id": "u1", "cancelled": true })
        );
    }

    #[test]
    fn lines_that_are_not_json_say_nothing() {
        assert_eq!(heard(AgentKind::Claude, "Loading…\n\n{"), vec![]);
    }

    #[test]
    fn each_agent_is_sent_a_message_in_its_own_protocol() {
        let sent =
            |kind: AgentKind| serde_json::from_str::<serde_json::Value>(&kind.say("Hi")).unwrap();
        assert_eq!(
            sent(AgentKind::Claude),
            serde_json::json!({
                "type": "user",
                "message": { "role": "user", "content": [{ "type": "text", "text": "Hi" }] },
            })
        );
        for kind in [AgentKind::Pi, AgentKind::Pig] {
            assert_eq!(
                sent(kind),
                serde_json::json!({ "type": "prompt", "message": "Hi" })
            );
        }
    }

    #[test]
    fn each_agent_starts_headless_with_only_the_apps_tools() {
        let session = Session {
            id: "S".into(),
            begun: false,
        };
        let started: Vec<String> = AgentKind::ALL[..4]
            .iter()
            .map(|&kind| {
                format!(
                    "{} {}",
                    kind.program(),
                    kind.arguments(&briefing("Be brief."), &session, false, &Chosen::default())
                        .join(" ")
                )
            })
            .collect();
        assert_eq!(
            started,
            [
                r#"claude -p --verbose --input-format stream-json --output-format stream-json --include-partial-messages --strict-mcp-config --mcp-config {"mcpServers":{"redpen":{"command":"/Applications/Red Pen.app/Contents/MacOS/redpen","args":["mcp"],"env":{"REDPEN_AGENT":"Claude Code"}}}} --tools  --allowedTools mcp__redpen --append-system-prompt Be brief. --session-id S"#,
                "pi --mode rpc --tools bash --append-system-prompt Be brief. --session-id S",
                "omp acp --tools= --append-system-prompt=Be brief.",
                "pig --mode rpc --tools bash --append-system-prompt Be brief. --session-id S",
            ]
        );
    }

    #[test]
    fn each_agent_given_a_folder_to_read_gets_only_its_tools_that_read() {
        let briefing = briefing("Be brief.").reads("/src/pull");
        let session = Session {
            id: "S".into(),
            begun: false,
        };
        let started = |kind: AgentKind, mcp: bool| {
            format!(
                "{} {}",
                kind.program(),
                kind.arguments(&briefing, &session, mcp, &Chosen::default())
                    .join(" ")
            )
        };
        let told = "Be brief.\n\nYou may read the folder /src/pull with your read, grep, find and ls tools, giving them its absolute path. Change nothing in it.";
        assert_eq!(
            started(AgentKind::Claude, false),
            r#"claude -p --verbose --input-format stream-json --output-format stream-json --include-partial-messages --strict-mcp-config --mcp-config {"mcpServers":{"redpen":{"command":"/Applications/Red Pen.app/Contents/MacOS/redpen","args":["mcp"],"env":{"REDPEN_AGENT":"Claude Code"}}}} --add-dir /src/pull --tools Read,Grep,Glob --allowedTools mcp__redpen --append-system-prompt Be brief. --session-id S"#
        );
        for kind in [AgentKind::Pi, AgentKind::Pig] {
            let program = kind.program();
            assert_eq!(
                started(kind, true),
                format!(
                    "{program} --mode rpc --approve --tools mcp__redpen__*,read,grep,find,ls --append-system-prompt {told} --session-id S"
                )
            );
            assert_eq!(
                started(kind, false),
                format!(
                    "{program} --mode rpc --tools bash,read,grep,find,ls --append-system-prompt {told} --session-id S"
                )
            );
        }
        assert_eq!(
            started(AgentKind::Omp, false),
            "omp acp --tools=read,grep,find --append-system-prompt=Be brief."
        );
    }

    #[test]
    fn pi_and_its_kin_with_mcp_are_given_only_the_apps_server_in_a_project_file() {
        let mut briefing = briefing("Be brief.");
        briefing.server.name = "red-pen".into();
        let session = Session {
            id: "S".into(),
            begun: false,
        };
        for (kind, file) in [
            (AgentKind::Pi, ".pi/mcp.json"),
            (AgentKind::Pig, ".pig/mcp.json"),
        ] {
            assert_eq!(
                kind.arguments(&briefing, &session, true, &Chosen::default())
                    .join(" "),
                "--mode rpc --approve --tools mcp__red_pen__* --append-system-prompt Be brief. --session-id S",
                "{kind:?}"
            );
            let (path, config) = kind.project_mcp(&briefing, kind.label()).unwrap();
            assert_eq!(path, file);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&config).unwrap(),
                serde_json::json!({ "mcpServers": { "red-pen": {
                    "command": "/Applications/Red Pen.app/Contents/MacOS/redpen",
                    "args": ["mcp"],
                    "env": { "REDPEN_AGENT": kind.label() },
                    "exposure": "direct",
                }}})
            );
        }
        assert_eq!(AgentKind::Claude.project_mcp(&briefing, "x"), None);
    }

    #[test]
    fn a_server_that_asks_for_no_agent_name_is_given_none() {
        let mut briefing = briefing("");
        briefing.server.agent_variable = None;
        briefing.server.args = vec![];
        let session = Session::new();
        let arguments = AgentKind::Claude.arguments(&briefing, &session, false, &Chosen::default());
        let config = &arguments[arguments.iter().position(|a| a == "--mcp-config").unwrap() + 1];
        assert_eq!(
            config,
            r#"{"mcpServers":{"redpen":{"command":"/Applications/Red Pen.app/Contents/MacOS/redpen","args":[]}}}"#
        );
        serde_json::from_str::<serde_json::Value>(config).unwrap();
    }

    #[test]
    fn a_conversation_started_before_is_resumed_where_the_agent_can() {
        let briefing = briefing("");
        let session = Session {
            id: "S".into(),
            begun: true,
        };
        let tail = |kind: AgentKind| {
            let arguments = kind.arguments(&briefing, &session, false, &Chosen::default());
            arguments[arguments.len() - 2..].join(" ")
        };
        assert_eq!(tail(AgentKind::Claude), "--resume S");
        assert_eq!(tail(AgentKind::Pi), "--session-id S");
        assert_eq!(tail(AgentKind::Pig), "--session-id S");
        // oh-my-pi is given its session over ACP, once it's started.
        assert!(tail(AgentKind::Omp).ends_with("--append-system-prompt="));
    }

    #[test]
    fn each_session_has_a_uuid_of_its_own() {
        let (one, two) = (Session::new().id, Session::new().id);
        assert_ne!(one, two);
        let shape: Vec<usize> = one.split('-').map(str::len).collect();
        assert_eq!(shape, [8, 4, 4, 4, 12]);
        assert_eq!(&one[14..15], "4", "version 4");
        assert!("89ab".contains(&one[19..20]), "the variant");
    }

    #[test]
    fn a_message_names_what_is_being_looked_at() {
        assert_eq!(
            about("Is it safe?", Some("a/b#1")),
            "(I'm looking at a/b#1.)\n\nIs it safe?"
        );
        assert_eq!(about("Is it safe?", None), "Is it safe?");
    }
}
