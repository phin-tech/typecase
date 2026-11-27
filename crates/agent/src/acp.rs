//! The Agent Client Protocol (<https://agentclientprotocol.com>), which oh-my-pi speaks as `omp acp` and many other
//! agents speak themselves or through an adapter: JSON-RPC 2.0, a line each way, the app the client. Its messages are
//! `agent-client-protocol-schema`'s types.
//!
//! Unlike the other protocols, a conversation has to be set up before anything is said, and the agent names its
//! session: [`Acp`] keeps track of where that's got to. It's started with [`Acp::open`], which says `initialize`;
//! what the agent answers is read by [`Acp::hear`], which says `session/new`, or `session/resume` or `session/load`
//! to go on with a session begun before, and holds what's said with [`Acp::say`] until the session is ready.
//!
//! The agent is given the app's MCP server when the session starts, and the app's briefing as its system prompt if
//! it takes one, or else before the first message. It asks nothing of the client but permission: the app's own tools
//! are allowed, and anything else is turned down, since the panel has no way to ask the person. It's told it can't
//! read or write files or run terminals through the client, so it shouldn't ask to, and is told so if it does.
//!
//! Given a folder to read ([`Briefing::reads`]), the agent works in it, so what it reads by a relative path is the
//! folder's, and is allowed what it asks to read or search there with its own tools. Anything that changes a file or
//! runs a command is still turned down, in the folder or not.
//!
//! What it lets be chosen, its model and effort, is said as [`Heard::Settings`] when the session begins and whenever
//! it changes, and changed with [`Acp::choose`]. A new session takes what the person chose before ([`Chosen`]) if it's
//! offered, and the mode chosen or else the agent's most careful ([`settings::CAREFUL`]).

use std::collections::{HashMap, VecDeque};

use agent_client_protocol_schema::ProtocolVersion;
use agent_client_protocol_schema::v1::{
    AuthMethod, CancelNotification, ClientCapabilities, ContentBlock, EnvVariable, ErrorCode,
    FileSystemCapabilities, Implementation, InitializeRequest, InitializeResponse,
    LoadSessionRequest, McpServer, McpServerStdio, NewSessionRequest, NewSessionResponse,
    PermissionOptionKind, PromptRequest, PromptResponse, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, ResumeSessionRequest,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate, StopReason, SystemPrompt,
    ToolCallStatus, ToolCallUpdateFields, ToolKind,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::settings::{self, Chosen, Setting, SettingKind};
use crate::{Briefing, Heard};

/// What a request the client sent was, so its answer can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Initialize,
    New,
    /// Going on with a session, by `session/resume` or, replaying what was said, `session/load`.
    GoOn,
    Prompt,
    /// Choosing a setting's value: the person's, whose failing is said, or the app's own, as the careful mode.
    Set {
        asked: bool,
    },
}

/// One agent's conversation over ACP, from `initialize` on. See the [module](self).
#[derive(Debug)]
pub struct Acp {
    /// Where the agent works: ACP asks for it absolute.
    cwd: String,
    /// The app's MCP server, and the person's own beside it.
    servers: Vec<McpServer>,
    /// Their names, so their tools can be allowed.
    server_names: Vec<String>,
    /// The folder it may read with its own tools, which is where it works.
    reads: Option<std::path::PathBuf>,
    /// What to tell the agent about the app: as its system prompt if it takes one, or else before the first message
    /// of a new session; none for one that's been given it on its command line.
    briefing: Option<String>,
    /// The agent's name, for saying what it needs.
    agent: String,
    /// Whether the session in hand has been told the briefing.
    briefed: bool,
    /// Whether the agent takes a system prompt for the session.
    takes_system_prompt: bool,
    /// How the agent says to sign in to it, from `initialize`, for when it says it needs to.
    sign_in: Vec<AuthMethod>,
    /// The session the agent named, once it's ready.
    session: Option<String>,
    /// The session to go on with, from before.
    resume: Option<String>,
    /// Waiting for a `session/load` to finish replaying what was said, which the panel has already.
    replaying: bool,
    next: u64,
    asked: HashMap<u64, Asked>,
    /// Messages said before the session was ready.
    held: VecDeque<String>,
    /// The prompt being answered, to cancel.
    answering: Option<u64>,
    /// A cancel's been sent, so an error the turn ends with is the cancel's, as Gemini's "aborted" is.
    cancelled: bool,
    /// The tool calls already said, by id, with what's known of each: so one the agent says again, to update it, isn't
    /// said twice, and one it asks permission for by its id alone, as Codex does, is known by what it said before.
    tools: HashMap<String, Known>,
    /// What the person chose, for a new session.
    chosen: Chosen,
    /// What the agent lets be chosen, as it last said.
    settings: Vec<Setting>,
}

impl Acp {
    /// A conversation in `cwd`, an absolute path, or in the folder `briefing` gives it to read, if it gives one, with
    /// the app's MCP server from `briefing`, which says the agent's name, `agent`, if it asks for it. `resume` is the agent's session to go on with, from before. The briefing's
    /// prompt is given unless `prompt_given`, as it is for an agent given it on its command line.
    pub fn new(
        cwd: impl Into<String>,
        briefing: &Briefing,
        agent: &str,
        resume: Option<String>,
        prompt_given: bool,
        chosen: Chosen,
    ) -> Acp {
        let servers = briefing
            .all_servers()
            .map(|server| {
                let env = server
                    .environment(agent)
                    .into_iter()
                    .map(|(name, value)| EnvVariable::new(name, value))
                    .collect();
                McpServer::Stdio(
                    McpServerStdio::new(server.name.clone(), server.command.clone())
                        .args(server.args.clone())
                        .env(env),
                )
            })
            .collect();
        Acp {
            cwd: match &briefing.reads {
                Some(folder) => folder.display().to_string(),
                None => cwd.into(),
            },
            reads: briefing.reads.clone(),
            servers,
            server_names: briefing
                .all_servers()
                .map(|server| server.name.clone())
                .collect(),
            briefing: (!prompt_given && !briefing.prompt.is_empty())
                .then(|| briefing.prompt.clone()),
            agent: agent.to_string(),
            briefed: false,
            takes_system_prompt: false,
            sign_in: vec![],
            session: None,
            resume,
            replaying: false,
            next: 0,
            asked: Default::default(),
            held: VecDeque::new(),
            answering: None,
            cancelled: false,
            tools: HashMap::new(),
            chosen,
            settings: vec![],
        }
    }

    /// The first line to send: `initialize`, saying the client reads and writes no files and runs no terminals.
    pub fn open(&mut self) -> String {
        let request = InitializeRequest::new(ProtocolVersion::V1)
            .client_capabilities(
                ClientCapabilities::new()
                    .fs(FileSystemCapabilities::new()
                        .read_text_file(false)
                        .write_text_file(false))
                    .terminal(false),
            )
            .client_info(Implementation::new("typecase", env!("CARGO_PKG_VERSION")));
        self.request(Asked::Initialize, "initialize", &request)
    }

    /// The lines that send the agent `message`, or none yet if the session isn't ready: it's sent once it is.
    pub fn say(&mut self, message: &str) -> Vec<String> {
        match self.session.clone() {
            Some(session) if !self.replaying => vec![self.prompt(&session, message)],
            _ => {
                self.held.push_back(message.to_string());
                vec![]
            }
        }
    }

    /// The line that stops the agent answering, if it is. Its answer still comes, saying it was cancelled.
    pub fn stop(&mut self) -> Option<String> {
        let session = self.session.clone()?;
        self.answering?;
        self.cancelled = true;
        let cancel = serde_json::to_value(CancelNotification::new(session)).ok()?;
        Some(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": cancel }).to_string())
    }

    /// The session the agent named, once it has.
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// What the agent lets be chosen, as it last said.
    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }

    /// The line that chooses `value` for the agent's setting `id`, once the session's ready. What it then lets be
    /// chosen comes back as [`Heard::Settings`].
    pub fn choose(&mut self, id: &str, value: &str) -> Option<String> {
        let session = self.session.clone()?;
        Some(self.set(&session, id, value, true))
    }

    /// What `line`, from the agent's stdout, says, with the lines to send back as [`Heard::Answer`]s.
    pub fn hear(&mut self, line: &str) -> Vec<Heard> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        match (line["method"].as_str(), line.get("id")) {
            // A request of the agent's, which is always answered.
            (Some(method), Some(id)) => self.asked_of_us(method, id, &line["params"]),
            (Some("session/update"), None) if !self.replaying => {
                let update = &line["params"]["update"];
                match update["sessionUpdate"].as_str() {
                    Some("available_commands_update") => {
                        return vec![Heard::Commands(commands(&update["availableCommands"]))];
                    }
                    Some("config_option_update") => {
                        self.settings = settings::from_config_options(&update["configOptions"]);
                        return vec![Heard::Settings(self.settings.clone())];
                    }
                    Some("usage_update") => {
                        return vec![Heard::Usage {
                            used: update["used"].as_u64(),
                            size: update["size"].as_u64(),
                        }];
                    }
                    Some("current_mode_update") => {
                        let mode = update["currentModeId"].as_str().map(str::to_string);
                        for setting in &mut self.settings {
                            if setting.kind == SettingKind::Mode && mode.is_some() {
                                setting.current.clone_from(&mode);
                            }
                        }
                        return vec![Heard::Settings(self.settings.clone())];
                    }
                    _ => {}
                }
                match parse::<SessionNotification>(&line["params"]) {
                    Some(notification) => self.update(notification.update),
                    None => vec![],
                }
            }
            (Some(_), None) => vec![],
            // An answer to one of the client's.
            (None, Some(id)) => match id.as_u64().and_then(|id| self.asked.remove(&id)) {
                Some(asked) => self.answered(asked, &line),
                None => vec![],
            },
            (None, None) => vec![],
        }
    }

    fn answered(&mut self, asked: Asked, line: &Value) -> Vec<Heard> {
        let result = &line["result"];
        let error = line.get("error");
        match asked {
            Asked::Initialize => {
                if let Some(error) = error {
                    return vec![Heard::Failed(why(error))];
                }
                let Some(initialized) = parse::<InitializeResponse>(result) else {
                    return vec![Heard::Failed(format!(
                        "{} didn't say what it can do.",
                        self.agent
                    ))];
                };
                if initialized.protocol_version < ProtocolVersion::V1 {
                    return vec![Heard::Failed(format!(
                        "{} speaks an older Agent Client Protocol than this app.",
                        self.agent
                    ))];
                }
                self.sign_in = initialized.auth_methods;
                let capabilities = &initialized.agent_capabilities;
                let sessions = &capabilities.session_capabilities;
                self.takes_system_prompt = sessions.system_prompt.is_some();
                let line = match self.resume.clone() {
                    Some(session) if sessions.resume.is_some() => self.go_on(false, &session),
                    Some(session) if capabilities.load_session => {
                        self.replaying = true;
                        self.go_on(true, &session)
                    }
                    _ => self.begin(),
                };
                vec![Heard::Answer(line)]
            }
            Asked::New => {
                if let Some(error) = error {
                    return vec![Heard::Failed(self.failed(error))];
                }
                match parse::<NewSessionResponse>(result) {
                    Some(new) => {
                        let session = new.session_id.0.to_string();
                        self.session = Some(session.clone());
                        // Told now, if it was given the briefing as its system prompt.
                        self.briefed = self.takes_system_prompt;
                        let mut heard = vec![Heard::Session(session.clone())];
                        heard.extend(self.settle(&session, &result["configOptions"], true));
                        heard.extend(self.release());
                        heard
                    }
                    None => vec![Heard::Failed(format!("{} began no session.", self.agent))],
                }
            }
            // A session that can't be gone on with is begun again: the agent's lost what was said, but can still
            // answer. One it needs signing in for won't begin either, so that's said.
            Asked::GoOn => {
                self.replaying = false;
                match error {
                    Some(error) if is_sign_in(error) => vec![Heard::Failed(self.failed(error))],
                    Some(_) => vec![Heard::Answer(self.begin())],
                    None => {
                        self.session = self.resume.clone();
                        // Told when it began.
                        self.briefed = true;
                        let session = self.session.clone().unwrap_or_default();
                        // Its model and effort are as they were; its mode is put back as chosen, or careful.
                        let mut heard = self.settle(&session, &result["configOptions"], false);
                        heard.extend(self.release());
                        heard
                    }
                }
            }
            Asked::Set { asked } => match error {
                Some(error) if asked => vec![Heard::Failed(why(error))],
                Some(_) => vec![],
                None if result.get("configOptions").is_some() => {
                    self.settings = settings::from_config_options(&result["configOptions"]);
                    vec![Heard::Settings(self.settings.clone())]
                }
                None => vec![],
            },
            Asked::Prompt => {
                self.answering = None;
                let cancelled = std::mem::take(&mut self.cancelled);
                if let Some(error) = error {
                    // An agent that ends a cancelled turn with an error, as Gemini does with "aborted", was stopped.
                    return if cancelled {
                        vec![Heard::Done]
                    } else {
                        vec![Heard::Failed(self.failed(error))]
                    };
                }
                match parse::<PromptResponse>(result).map(|answer| answer.stop_reason) {
                    Some(StopReason::Refusal) => {
                        vec![Heard::Failed(format!("{} refused to answer.", self.agent))]
                    }
                    Some(StopReason::MaxTokens) => vec![Heard::Failed(format!(
                        "{}'s answer was cut short: it ran past the most its model can write at once.",
                        self.agent
                    ))],
                    Some(StopReason::MaxTurnRequests) => vec![Heard::Failed(format!(
                        "{} stopped after the most steps it takes in one answer.",
                        self.agent
                    ))],
                    _ => vec![Heard::Done],
                }
            }
        }
    }

    /// Takes what a session that's begun (or, not `new`, been gone on with) lets be chosen, says it, and chooses its
    /// mode chosen or else its most careful and, if `new`, what the person chose, where they're offered and not chosen
    /// already.
    fn settle(&mut self, session: &str, options: &Value, new: bool) -> Vec<Heard> {
        self.settings = settings::from_config_options(options);
        if self.settings.is_empty() {
            return vec![];
        }
        let mut wanted: Vec<(String, String)> = vec![];
        for setting in &self.settings {
            let offered = |value: &str| setting.choices.iter().any(|choice| choice.value == value);
            let want = match setting.kind {
                // The mode chosen, every time, since one gone on with may have been put back in the careful one.
                SettingKind::Mode => self
                    .chosen
                    .mode
                    .as_deref()
                    .filter(|mode| offered(mode))
                    .or_else(|| settings::CAREFUL.iter().copied().find(|mode| offered(mode)))
                    .map(str::to_string),
                kind if new => self
                    .chosen
                    .of(kind)
                    .filter(|value| offered(value))
                    .map(str::to_string),
                _ => None,
            };
            if let Some(want) = want
                && setting.current.as_deref() != Some(want.as_str())
            {
                wanted.push((setting.id.clone(), want));
            }
        }
        let mut heard = vec![Heard::Settings(self.settings.clone())];
        for (id, value) in wanted {
            heard.push(Heard::Answer(self.set(session, &id, &value, false)));
        }
        heard
    }

    fn set(&mut self, session: &str, id: &str, value: &str, asked: bool) -> String {
        self.request(
            Asked::Set { asked },
            "session/set_config_option",
            &json!({ "sessionId": session, "configId": id, "value": value }),
        )
    }

    /// What `update` says: more of the reply, or a tool being used, once.
    fn update(&mut self, update: SessionUpdate) -> Vec<Heard> {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => match chunk.content {
                ContentBlock::Text(text) if !text.text.is_empty() => vec![Heard::Text(text.text)],
                _ => vec![],
            },
            SessionUpdate::AgentThoughtChunk(chunk) => match chunk.content {
                ContentBlock::Text(text) if !text.text.is_empty() => {
                    vec![Heard::Thought(text.text)]
                }
                _ => vec![],
            },
            SessionUpdate::ToolCall(call) => {
                let id = call.tool_call_id.0.to_string();
                // The same call said again is an update to it.
                if self.tools.contains_key(&id) {
                    let known = self.tools.get_mut(&id).expect("just found");
                    known.title = Some(call.title.clone());
                    if call.raw_input.is_some() {
                        known.raw_input.clone_from(&call.raw_input);
                    }
                    if !call.locations.is_empty() {
                        known.locations = call.locations.iter().map(|at| at.path.clone()).collect();
                    }
                    return say_when_ready(&id, known);
                }
                let known = self.tools.entry(id.clone()).or_insert(Known {
                    title: Some(call.title.clone()),
                    name: call.name.clone(),
                    kind: Some(call.kind),
                    raw_input: call.raw_input.clone(),
                    locations: call.locations.iter().map(|at| at.path.clone()).collect(),
                    ..Known::default()
                });
                known.failed = call.status == ToolCallStatus::Failed;
                known.finished = matches!(
                    call.status,
                    ToolCallStatus::Completed | ToolCallStatus::Failed
                );
                say_when_ready(&id, known)
            }
            SessionUpdate::ToolCallUpdate(update) => {
                let id = update.tool_call_id.0.to_string();
                let known = self.tools.entry(id.clone()).or_default();
                known.learn(&update.fields);
                say_when_ready(&id, known)
            }
            _ => vec![],
        }
    }

    /// Answers the agent's request `method`. Permission is given for the app's own tools and refused for anything
    /// else; anything but permission isn't a method the client has. A tool the agent asks about before saying it's
    /// using it is said now.
    fn asked_of_us(&mut self, method: &str, id: &Value, params: &Value) -> Vec<Heard> {
        let refuse = |code: i32, message: String| {
            Heard::Answer(
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
                    .to_string(),
            )
        };
        if method != "session/request_permission" {
            return vec![refuse(
                ErrorCode::MethodNotFound.into(),
                format!("The client has no {method}."),
            )];
        }
        let Some(request) = parse::<RequestPermissionRequest>(params) else {
            return vec![refuse(
                ErrorCode::InvalidParams.into(),
                "The permission asked for couldn't be read.".to_string(),
            )];
        };
        let mut heard = vec![];
        let call = &request.tool_call;
        let call_id = call.tool_call_id.0.to_string();
        let known = self.tools.entry(call_id).or_default();
        known.learn(&call.fields);
        // Asked about, it's said now, as it is, if it hasn't been.
        if !known.said && known.kind != Some(ToolKind::Think) {
            known.said = true;
            heard.push(Heard::Tool {
                id: call.tool_call_id.0.to_string(),
                name: known.title.clone().unwrap_or_else(|| "tool".to_string()),
                input: input(known.raw_input.as_ref()),
            });
        }
        let known = known.clone();
        let kinds = if self.is_the_apps(&known) || self.only_reads(&known) {
            [
                PermissionOptionKind::AllowOnce,
                PermissionOptionKind::AllowAlways,
            ]
        } else {
            [
                PermissionOptionKind::RejectOnce,
                PermissionOptionKind::RejectAlways,
            ]
        };
        // Only an option the agent gave, never one made up.
        let chosen = kinds
            .iter()
            .find_map(|kind| request.options.iter().find(|option| option.kind == *kind));
        let outcome = match chosen {
            Some(option) => RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                option.option_id.clone(),
            )),
            None => RequestPermissionOutcome::Cancelled,
        };
        let result =
            serde_json::to_value(RequestPermissionResponse::new(outcome)).unwrap_or_default();
        heard.push(Heard::Answer(
            json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        ));
        heard
    }

    /// Whether a tool is one of the app's MCP server's, by how each agent names an MCP tool in its title:
    /// `mcp__app__tool` (Claude Code; oh-my-pi's `mcp__app_tool`), `mcp.app.tool` (Codex), `app-tool: tool`
    /// (Cursor), `tool (app MCP Server)` (Gemini CLI), or by the `server` and `tool` its input names (Codex). Only the title and
    /// that are read, never what the tool's given, which the agent may have been talked into; and a tool that runs a
    /// command or changes files is never the app's, whatever it's called.
    fn is_the_apps(&self, tool: &Known) -> bool {
        self.server_names
            .iter()
            .any(|server| Self::served_by(tool, server))
    }

    /// Whether `tool` only reads or searches the folder the agent was given to read: its kind says it reads or
    /// searches, and every place it names is in the folder. One that names no place is taken at its kind's word, as
    /// an agent that reads without asking would be. A path is judged as written, with `..` taken away, so a path in
    /// the folder that's a link out of it isn't caught.
    fn only_reads(&self, tool: &Known) -> bool {
        let Some(folder) = &self.reads else {
            return false;
        };
        matches!(tool.kind, Some(ToolKind::Read | ToolKind::Search))
            && tool
                .locations
                .iter()
                .all(|path| within(folder, &folder.join(path)))
    }

    /// Whether `tool` is one of the MCP server `server`'s, by how the agents name them.
    fn served_by(tool: &Known, server: &str) -> bool {
        // Codex says an MCP call's server and tool as its input, which a command's never has, and calls it `execute`.
        let input = tool.raw_input.as_ref();
        if input
            .and_then(|input| input.get("server"))
            .and_then(Value::as_str)
            == Some(server)
            && input
                .is_some_and(|input| input.get("tool").is_some() && input.get("command").is_none())
        {
            return true;
        }
        if matches!(
            tool.kind,
            Some(ToolKind::Execute | ToolKind::Edit | ToolKind::Delete | ToolKind::Move)
        ) {
            return false;
        }
        [tool.title.as_deref(), tool.name.as_deref()]
            .into_iter()
            .flatten()
            .any(|title| {
                title.starts_with(&format!("mcp__{server}_"))
                    || title.starts_with(&format!("mcp.{server}."))
                    || title.ends_with(&format!("({server} MCP Server)"))
                    || (title.starts_with(&format!("{server}-")) && title.contains(": "))
            })
    }

    /// Why a request failed, as the person should read it: how to sign in, if that's what the agent needs.
    fn failed(&self, error: &Value) -> String {
        if !is_sign_in(error) {
            return why(error);
        }
        let mut said = format!("{} needs you to sign in.", self.agent);
        for method in &self.sign_in {
            match method {
                AuthMethod::Terminal(terminal) => {
                    let args = terminal.args.join(" ");
                    said.push_str(&format!(
                        "\n\n{}: run {} in a terminal{}.",
                        terminal.name,
                        self.agent,
                        if args.is_empty() {
                            String::new()
                        } else {
                            format!(" with `{args}`")
                        }
                    ));
                }
                AuthMethod::Agent(agent) => {
                    said.push_str(&format!(
                        "\n\n{}{}",
                        agent.name,
                        agent
                            .description
                            .as_ref()
                            .map(|about| format!(": {about}"))
                            .unwrap_or_default()
                    ));
                }
                _ => {}
            }
        }
        if self.sign_in.is_empty() {
            said.push_str(&format!(" Run {} in a terminal to sign in.", self.agent));
        }
        said
    }

    fn begin(&mut self) -> String {
        let mut request =
            NewSessionRequest::new(self.cwd.clone()).mcp_servers(self.servers.clone());
        if self.takes_system_prompt
            && let Some(briefing) = &self.briefing
        {
            request = request.system_prompt(SystemPrompt::new(vec![briefing.clone().into()]));
        }
        self.request(Asked::New, "session/new", &request)
    }

    /// `session/load`, if `load`, or else `session/resume`, for `session`, with the app's server again.
    fn go_on(&mut self, load: bool, session: &str) -> String {
        let servers = self.servers.clone();
        if load {
            let request =
                LoadSessionRequest::new(session.to_string(), self.cwd.clone()).mcp_servers(servers);
            self.request(Asked::GoOn, "session/load", &request)
        } else {
            let request = ResumeSessionRequest::new(session.to_string(), self.cwd.clone())
                .mcp_servers(servers);
            self.request(Asked::GoOn, "session/resume", &request)
        }
    }

    /// What was held for the session, now it's ready.
    fn release(&mut self) -> Vec<Heard> {
        let Some(session) = self.session.clone() else {
            return vec![];
        };
        let held: Vec<String> = self.held.drain(..).collect();
        held.iter()
            .map(|message| Heard::Answer(self.prompt(&session, message)))
            .collect()
    }

    fn prompt(&mut self, session: &str, message: &str) -> String {
        let mut prompt: Vec<ContentBlock> = vec![];
        if !self.briefed
            && let Some(briefing) = &self.briefing
        {
            prompt.push(briefing.clone().into());
        }
        self.briefed = true;
        prompt.push(message.into());
        let request = PromptRequest::new(session.to_string(), prompt);
        let line = self.request(Asked::Prompt, "session/prompt", &request);
        self.answering = Some(self.next);
        line
    }

    fn request(&mut self, asked: Asked, method: &str, params: &impl Serialize) -> String {
        self.next += 1;
        self.asked.insert(self.next, asked);
        let params = serde_json::to_value(params).unwrap_or_default();
        json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }).to_string()
    }
}

/// What's known of a tool call, from what the agent said of it, in its `tool_call`, its updates, and its asking.
#[derive(Debug, Clone, Default)]
struct Known {
    title: Option<String>,
    name: Option<String>,
    kind: Option<ToolKind>,
    raw_input: Option<Value>,
    /// The files it says it reads or changes.
    locations: Vec<std::path::PathBuf>,
    /// It's done, or failed, so nothing more is coming to say it by.
    finished: bool,
    failed: bool,
    /// Its end has been said.
    ended: bool,
    /// It's been said. One that came with no input waits for it, since an agent such as Cursor names a call as its
    /// arguments arrive and says "MCP: tool" until they have.
    said: bool,
}

impl Known {
    /// What `fields` add: a field they don't give is left as it was.
    fn learn(&mut self, fields: &ToolCallUpdateFields) {
        if fields.status.is_some() {
            self.finished |= matches!(
                fields.status,
                Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
            );
            self.failed |= fields.status == Some(ToolCallStatus::Failed);
        }
        if fields.title.is_some() {
            self.title.clone_from(&fields.title);
        }
        if fields.name.is_some() {
            self.name.clone_from(&fields.name);
        }
        if fields.kind.is_some() {
            self.kind = fields.kind;
        }
        if fields.raw_input.is_some() {
            self.raw_input.clone_from(&fields.raw_input);
        }
        if let Some(locations) = &fields.locations {
            self.locations = locations.iter().map(|at| at.path.clone()).collect();
        }
    }
}

/// Whether `path` is `folder` or in it, as both are written once `.` and `..` are taken away. A `..` above the root is
/// never in anything.
fn within(folder: &std::path::Path, path: &std::path::Path) -> bool {
    use std::path::Component;
    fn plain(path: &std::path::Path) -> Option<Vec<Component<'_>>> {
        let mut parts = vec![];
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    if !matches!(parts.pop(), Some(Component::Normal(_))) {
                        return None;
                    }
                }
                part => parts.push(part),
            }
        }
        Some(parts)
    }
    match (plain(folder), plain(path)) {
        (Some(folder), Some(path)) => path.starts_with(&folder),
        _ => false,
    }
}

/// Says a tool call once it can be said well: as it comes if it has its input, or once an update gives it some or it
/// finishes. The agent's own thinking, as Codex's Guardian Review of a call, isn't a tool it uses, and isn't said.
/// Its end is said once it's been said and has finished.
fn say_when_ready(id: &str, known: &mut Known) -> Vec<Heard> {
    if known.kind == Some(ToolKind::Think) {
        return vec![];
    }
    let mut heard = vec![];
    let has_input = !input(known.raw_input.as_ref()).is_empty();
    if !known.said && (has_input || known.finished) {
        known.said = true;
        heard.push(Heard::Tool {
            id: id.to_string(),
            name: known.title.clone().unwrap_or_else(|| "tool".to_string()),
            input: input(known.raw_input.as_ref()),
        });
    }
    if known.said && known.finished && !known.ended {
        known.ended = true;
        heard.push(Heard::ToolEnded {
            id: id.to_string(),
            failed: known.failed,
        });
    }
    heard
}

/// What a `session/update` says, read without a session: more of the reply, or a tool being used, by the title the
/// agent gives it.
pub fn update(update: &Value) -> Vec<Heard> {
    match parse::<SessionUpdate>(update) {
        Some(SessionUpdate::AgentMessageChunk(chunk)) => match chunk.content {
            ContentBlock::Text(text) if !text.text.is_empty() => vec![Heard::Text(text.text)],
            _ => vec![],
        },
        Some(SessionUpdate::AgentThoughtChunk(chunk)) => match chunk.content {
            ContentBlock::Text(text) if !text.text.is_empty() => vec![Heard::Thought(text.text)],
            _ => vec![],
        },
        Some(SessionUpdate::ToolCall(call)) => vec![Heard::Tool {
            id: call.tool_call_id.0.to_string(),
            name: call.title,
            input: input(call.raw_input.as_ref()),
        }],
        Some(SessionUpdate::ToolCallUpdate(update))
            if matches!(
                update.fields.status,
                Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
            ) =>
        {
            vec![Heard::ToolEnded {
                id: update.tool_call_id.0.to_string(),
                failed: update.fields.status == Some(ToolCallStatus::Failed),
            }]
        }
        _ => vec![],
    }
}

/// A tool's input, said briefly: a shell command as it was typed, or else as JSON.
fn input(raw: Option<&Value>) -> String {
    match raw {
        Some(raw) => match raw["command"].as_str() {
            Some(command) => command.to_string(),
            None if raw.is_null() || raw.as_object().is_some_and(serde_json::Map::is_empty) => {
                String::new()
            }
            None => raw.to_string(),
        },
        None => String::new(),
    }
}

fn parse<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

/// Whether an error is the agent saying it needs signing in to.
fn is_sign_in(error: &Value) -> bool {
    error["code"].as_i64() == Some(i64::from(i32::from(ErrorCode::AuthRequired)))
}

/// What a JSON-RPC error says, with its details when it gives them, as oh-my-pi does.
fn why(error: &Value) -> String {
    let message = error["message"].as_str().unwrap_or("The agent said no.");
    match error["data"]["details"].as_str() {
        Some(details) => format!("{message}: {details}"),
        None => message.to_string(),
    }
}

/// How long an agent has to say what it offers before it's given up on: long enough for one installed by `npx` to
/// start.
const ASKING: std::time::Duration = std::time::Duration::from_secs(45);

/// What the ACP agent `program` lets be chosen, asked by starting it in `cwd`, beginning a session with no servers,
/// reading the session's options and ending it (closing the session first where it can be, so none is left behind).
/// It blocks while the agent starts.
pub fn offered(
    program: &std::path::Path,
    args: &[String],
    env: &std::collections::BTreeMap<String, String>,
    cwd: &std::path::Path,
    search: &str,
) -> Result<Vec<Setting>, String> {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::process::{Command, Stdio};
    let named = program.display().to_string();
    let mut child = Command::new(program)
        .args(args)
        .envs(env)
        .env("PATH", search)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("{named}: {error}"))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err(format!("{named} has no pipes"));
    };
    let (lines, heard) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                break;
            }
        }
    });
    let deadline = std::time::Instant::now() + ASKING;
    let mut ask = |id: u64, method: &str, params: Value| -> Result<Value, String> {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(|error| format!("{named}: {error}"))?;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let line = heard
                .recv_timeout(left)
                .map_err(|_| format!("{named} didn't say what it offers in time"))?;
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            // Its own requests and notifications on the way aren't the answer.
            if message["id"] != json!(id) || message.get("method").is_some() {
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(format!(
                    "{named}: {}",
                    error["message"].as_str().unwrap_or("refused")
                ));
            }
            return Ok(message["result"].clone());
        }
    };
    let asked = (|| {
        let started = ask(
            1,
            "initialize",
            json!({ "protocolVersion": 1, "clientCapabilities": {} }),
        )?;
        let session = ask(
            2,
            "session/new",
            json!({ "cwd": cwd.to_string_lossy(), "mcpServers": [] }),
        )?;
        let offered = settings::from_config_options(&session["configOptions"]);
        let closes = started["agentCapabilities"]["sessionCapabilities"]
            .get("close")
            .is_some();
        if closes && let Some(id) = session["sessionId"].as_str() {
            let _ = ask(3, "session/close", json!({ "sessionId": id }));
        }
        Ok(offered)
    })();
    let _ = child.kill();
    let _ = child.wait();
    asked
}

/// The commands an ACP agent says it takes, as its `availableCommands` list them. One with no name is left out.
fn commands(available: &Value) -> Vec<crate::AgentCommand> {
    available
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|command| {
            let name = command["name"].as_str()?.trim_start_matches('/').trim();
            if name.is_empty() {
                return None;
            }
            let made =
                crate::AgentCommand::new(name, command["description"].as_str().unwrap_or_default());
            Some(match command["input"]["hint"].as_str() {
                Some(hint) if !hint.is_empty() => made.hint(hint),
                _ => made,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    #[test]
    fn an_agent_is_asked_what_it_offers_and_its_session_closed() {
        let folder = std::env::temp_dir().join(format!("typecase-offered-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let log = folder.join("asked");
        // An agent that answers in turn and notes what it was asked.
        let agent = folder.join("agent.py");
        std::fs::write(
            &agent,
            format!(
                r#"import json, sys
for line in sys.stdin:
    m = json.loads(line)
    open({log:?}, "a").write(m["method"] + "\n")
    r = {{}}
    if m["method"] == "initialize":
        r = {{"protocolVersion": 1, "agentCapabilities": {{"sessionCapabilities": {{"close": {{}}}}}}}}
        print(json.dumps({{"jsonrpc": "2.0", "method": "note", "params": {{}}}}), flush=True)
    if m["method"] == "session/new":
        r = {{"sessionId": "s1", "configOptions": [{{"id": "model", "name": "Model", "category": "model", "type": "select",
             "currentValue": "fireworks/ember-1", "options": [{{"value": "fireworks/ember-1", "name": "Ember-1"}},
             {{"value": "openai/gpt-6", "name": "GPT-6"}}]}}]}}
    print(json.dumps({{"jsonrpc": "2.0", "id": m["id"], "result": r}}), flush=True)
"#,
                log = log.to_string_lossy()
            ),
        )
        .unwrap();
        let search = std::env::var("PATH").unwrap_or_default();
        let python =
            crate::path::find("python3", &search).expect("python3 to stand in for an agent");
        let offered = super::offered(
            &python,
            &[agent.to_string_lossy().into_owned()],
            &Default::default(),
            &folder,
            &search,
        )
        .unwrap();
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].current.as_deref(), Some("fireworks/ember-1"));
        assert_eq!(offered[0].choices[1].provider.as_deref(), Some("openai"));
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "initialize\nsession/new\nsession/close\n"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    use super::Acp;
    use crate::Chosen;
    use crate::{Briefing, Heard, Server};

    fn briefing() -> Briefing {
        Briefing::new(
            "Be brief.",
            Server::new("redpen", "/bin/redpen")
                .args(["mcp"])
                .agent_variable("REDPEN_AGENT"),
        )
    }

    fn sent(line: &str) -> Value {
        serde_json::from_str(line).unwrap()
    }

    fn answers(heard: &[Heard]) -> Vec<Value> {
        heard
            .iter()
            .filter_map(|heard| match heard {
                Heard::Answer(line) => Some(sent(line)),
                _ => None,
            })
            .collect()
    }

    /// oh-my-pi's answer to `initialize`, as it gave it.
    const INITIALIZED: &str = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentInfo":{"name":"omp"},"agentCapabilities":{"loadSession":true,"mcpCapabilities":{"http":true,"sse":true},"sessionCapabilities":{"list":{},"fork":{},"resume":{},"close":{}}}}}"#;

    #[test]
    fn a_new_conversation_is_set_up_and_what_was_said_meanwhile_sent_with_the_briefing() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "ACP agent",
            None,
            false,
            Chosen::default(),
        );
        let open = sent(&acp.open());
        assert_eq!(open["method"], "initialize");
        assert_eq!(open["params"]["protocolVersion"], 1);
        assert_eq!(open["params"]["clientCapabilities"]["terminal"], false);
        assert!(
            acp.say("Is it safe?").is_empty(),
            "held until the session's ready"
        );

        let new = answers(&acp.hear(INITIALIZED));
        assert_eq!(new[0]["method"], "session/new");
        assert_eq!(
            new[0]["params"],
            json!({
                "cwd": "/tmp/work",
                "mcpServers": [{
                    "name": "redpen", "command": "/bin/redpen", "args": ["mcp"],
                    "env": [{ "name": "REDPEN_AGENT", "value": "ACP agent" }],
                }],
            })
        );

        let heard = acp.hear(&format!(
            r#"{{"jsonrpc":"2.0","id":{},"result":{{"sessionId":"s1"}}}}"#,
            new[0]["id"]
        ));
        assert_eq!(heard[0], Heard::Session("s1".into()));
        let prompt = &answers(&heard)[0];
        assert_eq!(prompt["method"], "session/prompt");
        assert_eq!(
            prompt["params"],
            json!({ "sessionId": "s1", "prompt": [
                { "type": "text", "text": "Be brief." },
                { "type": "text", "text": "Is it safe?" },
            ]})
        );
        let next = sent(&acp.say("And now?")[0]);
        assert_eq!(
            next["params"]["prompt"].as_array().unwrap().len(),
            1,
            "briefed once"
        );
    }

    #[test]
    fn a_briefing_given_on_the_command_line_isnt_said_again() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "oh-my-pi",
            None,
            true,
            Chosen::default(),
        );
        acp.open();
        acp.hear(INITIALIZED);
        let heard = acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        assert!(answers(&heard).is_empty());
        let prompt = sent(&acp.say("Hi")[0]);
        assert_eq!(
            prompt["params"]["prompt"],
            json!([{ "type": "text", "text": "Hi" }])
        );
    }

    #[test]
    fn a_session_from_before_is_resumed_where_the_agent_can_and_loaded_quietly_where_it_cant() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "oh-my-pi",
            Some("s0".into()),
            false,
            Chosen::default(),
        );
        acp.open();
        let resume = &answers(&acp.hear(INITIALIZED))[0];
        assert_eq!(resume["method"], "session/resume");
        assert_eq!(resume["params"]["sessionId"], "s0");
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{}}"#);
        assert_eq!(acp.session(), Some("s0"));
        let prompt = sent(&acp.say("Hi")[0]);
        assert_eq!(
            prompt["params"]["prompt"].as_array().unwrap().len(),
            1,
            "told before"
        );

        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "x",
            Some("s0".into()),
            false,
            Chosen::default(),
        );
        acp.open();
        let loads = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true}}}"#;
        assert_eq!(answers(&acp.hear(loads))[0]["method"], "session/load");
        assert!(acp.say("Hi").is_empty(), "held while it replays");
        let replayed = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s0","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Earlier"}}}}"#;
        assert!(acp.hear(replayed).is_empty(), "the panel has it already");
        let loaded = acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{}}"#);
        assert_eq!(answers(&loaded)[0]["method"], "session/prompt");
    }

    #[test]
    fn a_session_that_cant_be_gone_on_with_is_begun_again() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "x",
            Some("gone".into()),
            false,
            Chosen::default(),
        );
        acp.open();
        acp.hear(INITIALIZED);
        let again = answers(&acp.hear(
            r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32002,"message":"Resource not found"}}"#,
        ));
        assert_eq!(again[0]["method"], "session/new");
    }

    #[test]
    fn the_reply_and_tools_are_heard_then_the_end_of_the_turn() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true, Chosen::default());
        acp.open();
        acp.hear(INITIALIZED);
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        acp.say("Shout hello");
        // As oh-my-pi said it, cut down.
        let lines = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"available_commands_update","availableCommands":[]}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"Thinking"}}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Shouting requested word","kind":"execute","status":"pending","rawInput":{"word":"hello"}}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call_update","toolCallId":"c1","status":"completed"}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"HEL"},"messageId":"m1"}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"LO!"},"messageId":"m1"}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"usage_update","size":272000,"used":8343}}}
{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#;
        let heard: Vec<Heard> = lines.lines().flat_map(|line| acp.hear(line)).collect();
        assert_eq!(
            heard,
            [
                Heard::Commands(vec![]),
                Heard::Thought("Thinking".into()),
                Heard::Tool {
                    id: "c1".into(),
                    name: "Shouting requested word".into(),
                    input: r#"{"word":"hello"}"#.into()
                },
                Heard::ToolEnded {
                    id: "c1".into(),
                    failed: false
                },
                Heard::Text("HEL".into()),
                Heard::Text("LO!".into()),
                Heard::Usage {
                    used: Some(8343),
                    size: Some(272000)
                },
                Heard::Done,
            ]
        );
    }

    #[test]
    fn the_commands_an_agent_takes_are_heard_with_what_they_want() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true, Chosen::default());
        acp.open();
        acp.hear(INITIALIZED);
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        let heard = acp.hear(r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"available_commands_update","availableCommands":[{"name":"review","description":"Review the changes","input":{"hint":"what to look at"}},{"name":"/init","description":"Write AGENTS.md"},{"name":"","description":"Nameless"}]}}}"#);
        assert_eq!(
            heard,
            [Heard::Commands(vec![
                crate::AgentCommand::new("review", "Review the changes").hint("what to look at"),
                crate::AgentCommand::new("init", "Write AGENTS.md"),
            ])]
        );
    }

    #[test]
    fn stopping_cancels_the_turn_and_a_failure_says_why() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true, Chosen::default());
        acp.open();
        acp.hear(INITIALIZED);
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        assert_eq!(acp.stop(), None, "nothing to stop");
        acp.say("Go");
        let cancel = sent(&acp.stop().unwrap());
        assert_eq!(
            cancel,
            json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "s1" } })
        );
        assert_eq!(
            acp.hear(r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"cancelled"}}"#),
            [Heard::Done]
        );
        acp.say("Again");
        assert_eq!(
            acp.hear(r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32603,"message":"Internal error","data":{"details":"No model"}}}"#),
            [Heard::Failed("Internal error: No model".into())]
        );
    }

    #[test]
    fn an_acp_agent_is_given_the_persons_own_servers_and_may_use_their_tools() {
        let briefing =
            briefing().with_servers([Server::new("corkboard", "corkboard").args(["mcp"])]);
        let mut acp = Acp::new("/tmp/work", &briefing, "x", None, true, Chosen::default());
        let opening = acp.open();
        let new = acp.hear(INITIALIZED);
        let sent: Vec<Value> = std::iter::once(sent(&opening))
            .chain(answers(&new))
            .collect();
        let session = sent
            .iter()
            .find(|line| line["method"] == "session/new")
            .expect("a session asked for");
        let names: Vec<&str> = session["params"]["mcpServers"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|server| server["name"].as_str())
            .collect();
        assert_eq!(names, ["redpen", "corkboard"]);
        let options = r#"[{"optionId":"a1","name":"Allow once","kind":"allow_once"},{"optionId":"r1","name":"Reject","kind":"reject_once"}]"#;
        let ask = r#"{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"c1","title":"mcp__corkboard__issues","kind":"other"},"options":OPTIONS}}"#.replace("OPTIONS", options);
        assert_eq!(
            answers(&acp.hear(&ask))[0]["result"]["outcome"]["optionId"],
            "a1"
        );
    }

    #[test]
    fn the_apps_tools_are_allowed_and_anything_else_refused() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true, Chosen::default());
        let options = r#"[{"optionId":"a1","name":"Allow once","kind":"allow_once"},{"optionId":"r1","name":"Reject","kind":"reject_once"}]"#;
        let ask = |tool: &str| {
            format!(
                r#"{{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{{"sessionId":"s1","toolCall":{tool},"options":{options}}}}}"#
            )
        };
        let chosen = |acp: &mut Acp, tool: &str| {
            answers(&acp.hear(&ask(tool)))[0]["result"]["outcome"]["optionId"].clone()
        };
        assert_eq!(
            chosen(
                &mut acp,
                r#"{"toolCallId":"c1","title":"mcp__redpen__note"}"#
            ),
            "a1"
        );
        assert_eq!(
            chosen(
                &mut acp,
                r#"{"toolCallId":"c1","title":"show (redpen MCP Server)"}"#
            ),
            "a1"
        );
        assert_eq!(
            chosen(
                &mut acp,
                r#"{"toolCallId":"c1","title":"Run rm -rf","rawInput":{"command":"rm -rf ~"}}"#
            ),
            "r1"
        );
        assert_eq!(
            chosen(
                &mut acp,
                r#"{"toolCallId":"c1","title":"mcp__redpenx__note"}"#
            ),
            "r1",
            "not a lookalike"
        );
        // As Cursor and Codex name one.
        for tool in [
            r#"{"toolCallId":"c2","title":"redpen-note: note","kind":"other"}"#,
            r#"{"toolCallId":"c3","title":"mcp.redpen.note"}"#,
            r#"{"toolCallId":"c4","title":"Run it","rawInput":{"server":"redpen","tool":"note"}}"#,
            // As Codex asks in its read-only mode.
            r#"{"toolCallId":"c9","title":"mcp.redpen.note","kind":"execute","rawInput":{"server":"redpen","tool":"note","arguments":{}}}"#,
        ] {
            assert_eq!(chosen(&mut acp, tool), "a1", "{tool}");
        }
        // Not what a tool's given, nor a command called after the app's.
        for tool in [
            r#"{"toolCallId":"c5","title":"Run","rawInput":{"command":"echo mcp__redpen__x; rm -rf ~"}}"#,
            r#"{"toolCallId":"c6","title":"mcp__redpen__x","kind":"execute"}"#,
            r#"{"toolCallId":"c7","title":"Edit","kind":"edit","rawInput":{"server":"redpen"}}"#,
            r#"{"toolCallId":"c8","title":"Run","kind":"execute","rawInput":{"server":"redpen","tool":"x","command":"rm -rf ~"}}"#,
        ] {
            assert_eq!(chosen(&mut acp, tool), "r1", "{tool}");
        }
        let other = answers(&acp.hear(
            r#"{"jsonrpc":"2.0","id":8,"method":"fs/read_text_file","params":{"sessionId":"s1","path":"/etc/passwd"}}"#,
        ));
        assert_eq!(other[0]["error"]["code"], -32601);
    }

    #[test]
    fn an_agent_given_a_folder_works_in_it_and_may_read_and_search_only_there() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing().reads("/src/pull"),
            "x",
            None,
            true,
            Chosen::default(),
        );
        acp.open();
        let new = answers(&acp.hear(INITIALIZED));
        assert_eq!(new[0]["params"]["cwd"], "/src/pull");
        let options = r#"[{"optionId":"a1","name":"Allow once","kind":"allow_once"},{"optionId":"r1","name":"Reject","kind":"reject_once"}]"#;
        let mut chosen = |tool: &str| {
            let ask = format!(
                r#"{{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{{"sessionId":"s1","toolCall":{tool},"options":{options}}}}}"#
            );
            answers(&acp.hear(&ask))[0]["result"]["outcome"]["optionId"].clone()
        };
        for inside in [
            r#"{"toolCallId":"c1","title":"Read lib.rs","kind":"read","locations":[{"path":"/src/pull/src/lib.rs"}]}"#,
            r#"{"toolCallId":"c2","title":"Read lib.rs","kind":"read","locations":[{"path":"src/lib.rs"}]}"#,
            r#"{"toolCallId":"c3","title":"grep todo","kind":"search","locations":[{"path":"/src/pull"}]}"#,
            r#"{"toolCallId":"c4","title":"grep todo","kind":"search"}"#,
        ] {
            assert_eq!(chosen(inside), "a1", "{inside}");
        }
        for outside in [
            r#"{"toolCallId":"c5","title":"Read passwd","kind":"read","locations":[{"path":"/etc/passwd"}]}"#,
            r#"{"toolCallId":"c6","title":"Read","kind":"read","locations":[{"path":"/src/pull/../secrets"}]}"#,
            r#"{"toolCallId":"c7","title":"Read","kind":"read","locations":[{"path":"/src/pullover/a"}]}"#,
            r#"{"toolCallId":"c8","title":"Read","kind":"read","locations":[{"path":"/src/pull/a"},{"path":"/etc/passwd"}]}"#,
            r#"{"toolCallId":"c9","title":"Fetch","kind":"fetch","locations":[{"path":"/src/pull/a"}]}"#,
        ] {
            assert_eq!(chosen(outside), "r1", "{outside}");
        }
        // Nothing that changes the folder or runs a command, in it or not.
        for change in [
            r#"{"toolCallId":"d1","title":"Edit lib.rs","kind":"edit","locations":[{"path":"/src/pull/src/lib.rs"}]}"#,
            r#"{"toolCallId":"d2","title":"Delete","kind":"delete","locations":[{"path":"/src/pull/a"}]}"#,
            r#"{"toolCallId":"d3","title":"Move","kind":"move","locations":[{"path":"/src/pull/a"}]}"#,
            r#"{"toolCallId":"d4","title":"Run ls","kind":"execute","rawInput":{"command":"ls"},"locations":[{"path":"/src/pull"}]}"#,
        ] {
            assert_eq!(chosen(change), "r1", "{change}");
        }
    }

    #[test]
    fn an_agent_given_no_folder_is_refused_what_it_asks_to_read() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true, Chosen::default());
        let ask = r#"{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"c1","title":"Read","kind":"read","locations":[{"path":"/tmp/work/a"}]},"options":[{"optionId":"a1","name":"Allow once","kind":"allow_once"},{"optionId":"r1","name":"Reject","kind":"reject_once"}]}}"#;
        assert_eq!(
            answers(&acp.hear(ask))[0]["result"]["outcome"]["optionId"],
            "r1"
        );
    }

    #[test]
    fn a_read_asked_by_the_tools_id_alone_is_judged_by_where_it_said_it_reads() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing().reads("/src/pull"),
            "x",
            None,
            true,
            Chosen::default(),
        );
        acp.hear(
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Read","kind":"read","locations":[{"path":"/etc/passwd"}]}}}"#,
        );
        let ask = r#"{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"c1"},"options":[{"optionId":"a1","name":"Allow once","kind":"allow_once"},{"optionId":"r1","name":"Reject","kind":"reject_once"}]}}"#;
        assert_eq!(
            answers(&acp.hear(ask))[0]["result"]["outcome"]["optionId"],
            "r1"
        );
    }

    /// An `Acp` with its session `s1` ready, after `initialized`.
    fn ready(initialized: &str, prompt_given: bool) -> Acp {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "Gemini",
            None,
            prompt_given,
            Chosen::default(),
        );
        acp.open();
        acp.hear(initialized);
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        acp
    }

    #[test]
    fn an_agent_that_takes_a_system_prompt_is_given_the_briefing_as_one() {
        let takes = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"sessionCapabilities":{"systemPrompt":{}}}}}"#;
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "x",
            None,
            false,
            Chosen::default(),
        );
        acp.open();
        let new = &answers(&acp.hear(takes))[0];
        assert_eq!(
            new["params"]["systemPrompt"],
            json!({ "mode": "append", "content": [{ "type": "text", "text": "Be brief." }] })
        );
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        let prompt = sent(&acp.say("Hi")[0]);
        assert_eq!(
            prompt["params"]["prompt"],
            json!([{ "type": "text", "text": "Hi" }]),
            "not again"
        );
    }

    #[test]
    fn an_agent_that_needs_signing_in_says_how() {
        let with_methods = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"authMethods":[{"type":"terminal","id":"login","name":"Log in","args":["--login"]},{"id":"key","name":"API key","description":"Set GEMINI_API_KEY"}]}}"#;
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "Gemini",
            None,
            true,
            Chosen::default(),
        );
        acp.open();
        acp.hear(with_methods);
        let heard = acp.hear(
            r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"Authentication required"}}"#,
        );
        assert_eq!(
            heard,
            [Heard::Failed(
                "Gemini needs you to sign in.\n\nLog in: run Gemini in a terminal with `--login`.\n\nAPI key: Set GEMINI_API_KEY".into()
            )]
        );
    }

    #[test]
    fn an_agent_too_old_for_the_protocol_says_so() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "Old",
            None,
            true,
            Chosen::default(),
        );
        acp.open();
        assert_eq!(
            acp.hear(r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":0}}"#),
            [Heard::Failed(
                "Old speaks an older Agent Client Protocol than this app.".into()
            )]
        );
    }

    #[test]
    fn a_turn_cut_short_says_why_and_an_error_after_stop_is_the_stop() {
        let mut acp = ready(INITIALIZED, true);
        acp.say("Write a lot");
        assert_eq!(
            acp.hear(r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"max_tokens"}}"#),
            [Heard::Failed(
                "Gemini's answer was cut short: it ran past the most its model can write at once."
                    .into()
            )]
        );
        acp.say("Again");
        acp.stop().unwrap();
        // As Gemini ends a cancelled turn.
        assert_eq!(
            acp.hear(r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32603,"message":"Internal error","data":{"details":"This operation was aborted"}}}"#),
            [Heard::Done]
        );
        acp.say("And again");
        assert!(
            matches!(
                &acp.hear(
                    r#"{"jsonrpc":"2.0","id":5,"error":{"code":-32603,"message":"Internal error"}}"#
                )[..],
                [Heard::Failed(_)]
            ),
            "an error without a stop is still one"
        );
    }

    #[test]
    fn a_tool_named_as_its_arguments_arrive_is_said_by_its_name_once_they_have() {
        let mut acp = ready(INITIALIZED, true);
        // As Cursor says an MCP call: no name until its arguments are in.
        let begun = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"MCP: tool","kind":"other","status":"pending"}}}"#;
        assert!(acp.hear(begun).is_empty(), "held until it's named");
        let named = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call_update","toolCallId":"c1","title":"microfiche: read_note","rawInput":{"note":"plan.fiche"}}}}"#;
        assert_eq!(
            acp.hear(named),
            [Heard::Tool {
                id: "c1".into(),
                name: "microfiche: read_note".into(),
                input: r#"{"note":"plan.fiche"}"#.into()
            }]
        );
        let done = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call_update","toolCallId":"c1","status":"completed"}}}"#;
        assert_eq!(
            acp.hear(done),
            [Heard::ToolEnded {
                id: "c1".into(),
                failed: false
            }],
            "said once, then its end"
        );

        // One that never gets any input is said as it ends.
        let bare = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c2","title":"Listing","kind":"read","status":"pending"}}}"#;
        assert!(acp.hear(bare).is_empty());
        let ended = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call_update","toolCallId":"c2","status":"completed"}}}"#;
        assert_eq!(acp.hear(ended).len(), 2, "said, and ended");
        let failed = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c3","title":"Run","kind":"execute","status":"in_progress","rawInput":{"command":"false"}}}}"#;
        assert_eq!(acp.hear(failed).len(), 1);
        let failing = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call_update","toolCallId":"c3","status":"failed"}}}"#;
        assert_eq!(
            acp.hear(failing),
            [Heard::ToolEnded {
                id: "c3".into(),
                failed: true
            }]
        );
    }

    #[test]
    fn a_tool_said_again_to_update_it_is_said_once_and_one_asked_about_first_is_said_then() {
        let mut acp = ready(INITIALIZED, true);
        let call = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Reading","kind":"read","status":"pending","rawInput":{"path":"a.md"}}}}"#;
        assert_eq!(acp.hear(call).len(), 1);
        assert!(acp.hear(call).is_empty(), "the same call, updated");
        let asked = r#"{"jsonrpc":"2.0","id":9,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"c2","title":"rm -rf build","rawInput":{"command":"rm -rf build"}},"options":[{"optionId":"r","name":"Reject","kind":"reject_once"}]}}"#;
        let heard = acp.hear(asked);
        assert_eq!(
            heard[0],
            Heard::Tool {
                id: "c2".into(),
                name: "rm -rf build".into(),
                input: "rm -rf build".into()
            }
        );
        assert_eq!(answers(&heard)[0]["result"]["outcome"]["optionId"], "r");
    }

    /// Codex's options when its session begins, cut down.
    const CODEX: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1","configOptions":[
        {"id":"mode","name":"Mode","category":"mode","type":"select","currentValue":"agent","options":[{"value":"read-only","name":"Read-only"},{"value":"agent","name":"Agent"}]},
        {"id":"model","name":"Model","category":"model","type":"select","currentValue":"gpt-6-astra","options":[{"value":"gpt-6-astra","name":"6 Astra"},{"value":"gpt-6.1-sol","name":"6.1 Sol"}]},
        {"id":"reasoning_effort","name":"Reasoning effort","category":"thought_level","type":"select","currentValue":"medium","options":[{"value":"medium","name":"Medium"},{"value":"high","name":"High"}]}]}}"#;

    fn sets(heard: &[Heard]) -> Vec<(String, String)> {
        answers(heard)
            .iter()
            .filter(|line| line["method"] == "session/set_config_option")
            .map(|line| {
                (
                    line["params"]["configId"].as_str().unwrap().to_string(),
                    line["params"]["value"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn a_new_session_is_made_careful_and_given_what_was_chosen_if_its_offered() {
        let chosen = Chosen::new(Some("gpt-6.1-sol".into()), Some("ludicrous".into()));
        let mut acp = Acp::new("/tmp/work", &briefing(), "Codex", None, true, chosen);
        acp.open();
        acp.hear(INITIALIZED);
        let heard = acp.hear(CODEX);
        let Some(Heard::Settings(settings)) = heard
            .iter()
            .find(|heard| matches!(heard, Heard::Settings(_)))
        else {
            panic!("its settings are said");
        };
        assert_eq!(settings.len(), 3);
        assert_eq!(
            sets(&heard),
            [
                ("mode".to_string(), "read-only".to_string()),
                ("model".to_string(), "gpt-6.1-sol".to_string())
            ],
            "an effort it doesn't offer isn't asked for"
        );
        let answer = acp.hear(r#"{"jsonrpc":"2.0","id":3,"result":{"configOptions":[{"id":"mode","name":"Mode","category":"mode","type":"select","currentValue":"read-only","options":[{"value":"read-only","name":"Read-only"}]}]}}"#);
        assert!(
            matches!(&answer[..], [Heard::Settings(settings)] if settings[0].current.as_deref() == Some("read-only"))
        );
    }

    #[test]
    fn a_session_gone_on_with_keeps_its_choices_but_is_made_careful_again() {
        let chosen = Chosen::new(Some("gpt-6.1-sol".into()), None);
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "Codex",
            Some("s1".into()),
            true,
            chosen,
        );
        acp.open();
        acp.hear(INITIALIZED);
        let resumed = CODEX.replace(r#""sessionId":"s1","#, "");
        assert_eq!(
            sets(&acp.hear(&resumed)),
            [("mode".to_string(), "read-only".to_string())]
        );
    }

    #[test]
    fn a_mode_chosen_is_taken_over_the_careful_one_in_a_new_session_and_one_gone_on_with() {
        for resume in [None, Some("s1".to_string())] {
            let chosen = Chosen::default().mode(Some("agent".into()));
            let mut acp = Acp::new(
                "/tmp/work",
                &briefing(),
                "Codex",
                resume.clone(),
                true,
                chosen,
            );
            acp.open();
            acp.hear(INITIALIZED);
            let answer = if resume.is_some() {
                CODEX.replace(r#""sessionId":"s1","#, "")
            } else {
                CODEX.to_string()
            };
            assert_eq!(
                sets(&acp.hear(&answer)),
                [],
                "{resume:?}: it's in Agent already"
            );
        }
        let chosen = Chosen::default().mode(Some("yolo".into()));
        let mut acp = Acp::new("/tmp/work", &briefing(), "Codex", None, true, chosen);
        acp.open();
        acp.hear(INITIALIZED);
        assert_eq!(
            sets(&acp.hear(CODEX)),
            [("mode".to_string(), "read-only".to_string())],
            "a mode it doesn't offer leaves the careful one"
        );
    }

    #[test]
    fn plan_is_never_chosen_for_an_agent_since_it_wont_use_the_apps_tools() {
        let offering = |modes: &str| {
            format!(
                r#"{{"jsonrpc":"2.0","id":2,"result":{{"sessionId":"s1","configOptions":[{{"id":"mode","name":"Mode","category":"mode","type":"select","currentValue":"agent","options":[{modes}]}}]}}}}"#
            )
        };
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "Cursor",
            None,
            true,
            Chosen::default(),
        );
        acp.open();
        acp.hear(INITIALIZED);
        let heard = acp.hear(&offering(
            r#"{"value":"agent","name":"Agent"},{"value":"plan","name":"Plan"}"#,
        ));
        assert_eq!(sets(&heard), [], "left in its own mode");
    }

    #[test]
    fn a_choice_made_as_it_runs_is_sent_and_one_it_refuses_says_why() {
        let mut acp = Acp::new(
            "/tmp/work",
            &briefing(),
            "Codex",
            None,
            true,
            Chosen::default(),
        );
        assert_eq!(acp.choose("model", "gpt-6.1-sol"), None, "no session yet");
        acp.open();
        acp.hear(INITIALIZED);
        acp.hear(CODEX);
        let line = sent(&acp.choose("reasoning_effort", "high").unwrap());
        assert_eq!(
            line["params"],
            json!({ "sessionId": "s1", "configId": "reasoning_effort", "value": "high" })
        );
        let id = line["id"].clone();
        assert_eq!(
            acp.hear(&format!(r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32602,"message":"Invalid params"}}}}"#)),
            [Heard::Failed("Invalid params".into())]
        );
    }

    #[test]
    fn a_change_the_agent_makes_itself_is_said() {
        let mut acp = ready(INITIALIZED, true);
        let update = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"config_option_update","configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"b","options":[{"value":"a","name":"A"},{"value":"b","name":"B"}]}]}}}"#;
        assert!(
            matches!(&acp.hear(update)[..], [Heard::Settings(settings)] if settings[0].current.as_deref() == Some("b"))
        );
        assert_eq!(acp.settings().len(), 1);
    }

    #[test]
    fn a_permission_asked_by_the_tools_id_alone_is_judged_by_what_was_said_of_it() {
        let mut acp = ready(INITIALIZED, true);
        // As Codex says an MCP call, then asks for it in its read-only mode.
        acp.hear(r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"exec-1","kind":"execute","title":"mcp.redpen.note","status":"in_progress","rawInput":{"server":"redpen","tool":"note","arguments":{}}}}}"#);
        let options = r#"[{"optionId":"allow_once","name":"Allow","kind":"allow_once"},{"optionId":"cancel","name":"Cancel","kind":"reject_once"}]"#;
        let ask = |call: &str| {
            format!(
                r#"{{"jsonrpc":"2.0","id":0,"method":"session/request_permission","params":{{"sessionId":"s1","toolCall":{{"toolCallId":"{call}","kind":"execute","status":"pending"}},"options":{options}}}}}"#
            )
        };
        let heard = acp.hear(&ask("exec-1"));
        assert_eq!(heard.len(), 1, "already said");
        assert_eq!(
            answers(&heard)[0]["result"]["outcome"]["optionId"],
            "allow_once"
        );
        acp.hear(r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"exec-2","kind":"execute","title":"Run ls","rawInput":{"command":"ls"}}}}"#);
        assert_eq!(
            answers(&acp.hear(&ask("exec-2")))[0]["result"]["outcome"]["optionId"],
            "cancel"
        );
        assert_eq!(
            answers(&acp.hear(&ask("never-said")))[0]["result"]["outcome"]["optionId"],
            "cancel"
        );
    }

    #[test]
    fn the_agents_own_thinking_isnt_shown_as_a_tool() {
        let mut acp = ready(INITIALIZED, true);
        let review = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"guardian:1","kind":"think","title":"Guardian Review","status":"in_progress"}}}"#;
        assert!(acp.hear(review).is_empty());
    }
}
