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

use std::collections::{HashSet, VecDeque};

use agent_client_protocol_schema::ProtocolVersion;
use agent_client_protocol_schema::v1::{
    AuthMethod, CancelNotification, ClientCapabilities, ContentBlock, EnvVariable, ErrorCode,
    FileSystemCapabilities, Implementation, InitializeRequest, InitializeResponse,
    LoadSessionRequest, McpServer, McpServerStdio, NewSessionRequest, NewSessionResponse,
    PermissionOptionKind, PromptRequest, PromptResponse, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, ResumeSessionRequest,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate, StopReason, SystemPrompt,
    ToolCallUpdateFields, ToolKind,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Briefing, Heard};

/// What a request the client sent was, so its answer can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Initialize,
    New,
    /// Going on with a session, by `session/resume` or, replaying what was said, `session/load`.
    GoOn,
    Prompt,
}

/// One agent's conversation over ACP, from `initialize` on. See the [module](self).
#[derive(Debug)]
pub struct Acp {
    /// Where the agent works: ACP asks for it absolute.
    cwd: String,
    /// The app's MCP server.
    server: McpServer,
    /// Its name, so its tools can be allowed.
    server_name: String,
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
    asked: std::collections::HashMap<u64, Asked>,
    /// Messages said before the session was ready.
    held: VecDeque<String>,
    /// The prompt being answered, to cancel.
    answering: Option<u64>,
    /// A cancel's been sent, so an error the turn ends with is the cancel's, as Gemini's "aborted" is.
    cancelled: bool,
    /// The tool calls already said, so one the agent says again, to update it, isn't said twice.
    tools: HashSet<String>,
}

impl Acp {
    /// A conversation in `cwd`, an absolute path, with the app's MCP server from `briefing`, which says the agent's
    /// name, `agent`, if it asks for it. `resume` is the agent's session to go on with, from before. The briefing's
    /// prompt is given unless `prompt_given`, as it is for an agent given it on its command line.
    pub fn new(
        cwd: impl Into<String>,
        briefing: &Briefing,
        agent: &str,
        resume: Option<String>,
        prompt_given: bool,
    ) -> Acp {
        let server = &briefing.server;
        let env = server
            .agent_variable
            .iter()
            .map(|variable| EnvVariable::new(variable.clone(), agent))
            .collect();
        Acp {
            cwd: cwd.into(),
            server: McpServer::Stdio(
                McpServerStdio::new(server.name.clone(), server.command.clone())
                    .args(server.args.clone())
                    .env(env),
            ),
            server_name: server.name.clone(),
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
            tools: HashSet::new(),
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

    /// What `line`, from the agent's stdout, says, with the lines to send back as [`Heard::Answer`]s.
    pub fn hear(&mut self, line: &str) -> Vec<Heard> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        match (line["method"].as_str(), line.get("id")) {
            // A request of the agent's, which is always answered.
            (Some(method), Some(id)) => self.asked_of_us(method, id, &line["params"]),
            (Some("session/update"), None) if !self.replaying => {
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
                        let mut heard = vec![Heard::Session(session)];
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
                        self.release()
                    }
                }
            }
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

    /// What `update` says: more of the reply, or a tool being used, once.
    fn update(&mut self, update: SessionUpdate) -> Vec<Heard> {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => match chunk.content {
                ContentBlock::Text(text) if !text.text.is_empty() => vec![Heard::Text(text.text)],
                _ => vec![],
            },
            SessionUpdate::ToolCall(call) => {
                if !self.tools.insert(call.tool_call_id.0.to_string()) {
                    return vec![];
                }
                vec![Heard::Tool {
                    name: call.title,
                    input: input(call.raw_input.as_ref()),
                }]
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
        if self.tools.insert(call.tool_call_id.0.to_string()) {
            heard.push(Heard::Tool {
                name: call
                    .fields
                    .title
                    .clone()
                    .unwrap_or_else(|| "tool".to_string()),
                input: input(call.fields.raw_input.as_ref()),
            });
        }
        let kinds = if self.is_the_apps(&call.fields) {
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
    /// (Cursor), `tool (app MCP Server)` (Gemini CLI), or by the `server` its input names (Codex). Only the title and
    /// that are read, never what the tool's given, which the agent may have been talked into; and a tool that runs a
    /// command or changes files is never the app's, whatever it's called.
    fn is_the_apps(&self, tool: &ToolCallUpdateFields) -> bool {
        let server = self.server_name.as_str();
        if matches!(
            tool.kind,
            Some(ToolKind::Execute | ToolKind::Edit | ToolKind::Delete | ToolKind::Move)
        ) {
            return false;
        }
        let names = tool
            .raw_input
            .as_ref()
            .and_then(|input| input.get("server"))
            .and_then(Value::as_str);
        if names == Some(server) {
            return true;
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
            NewSessionRequest::new(self.cwd.clone()).mcp_servers(vec![self.server.clone()]);
        if self.takes_system_prompt
            && let Some(briefing) = &self.briefing
        {
            request = request.system_prompt(SystemPrompt::new(vec![briefing.clone().into()]));
        }
        self.request(Asked::New, "session/new", &request)
    }

    /// `session/load`, if `load`, or else `session/resume`, for `session`, with the app's server again.
    fn go_on(&mut self, load: bool, session: &str) -> String {
        let servers = vec![self.server.clone()];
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

/// What a `session/update` says, read without a session: more of the reply, or a tool being used, by the title the
/// agent gives it.
pub fn update(update: &Value) -> Vec<Heard> {
    match parse::<SessionUpdate>(update) {
        Some(SessionUpdate::AgentMessageChunk(chunk)) => match chunk.content {
            ContentBlock::Text(text) if !text.text.is_empty() => vec![Heard::Text(text.text)],
            _ => vec![],
        },
        Some(SessionUpdate::ToolCall(call)) => vec![Heard::Tool {
            name: call.title,
            input: input(call.raw_input.as_ref()),
        }],
        _ => vec![],
    }
}

/// A tool's input, said briefly: a shell command as it was typed, or else as JSON.
fn input(raw: Option<&Value>) -> String {
    match raw {
        Some(raw) => match raw["command"].as_str() {
            Some(command) => command.to_string(),
            None if raw.is_null() || raw.as_object().is_some_and(|raw| raw.is_empty()) => {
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::Acp;
    use crate::{Briefing, Heard, Server};

    fn briefing() -> Briefing {
        Briefing {
            prompt: "Be brief.".into(),
            server: Server {
                name: "redpen".into(),
                command: "/bin/redpen".into(),
                args: vec!["mcp".into()],
                agent_variable: Some("REDPEN_AGENT".into()),
            },
        }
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
        let mut acp = Acp::new("/tmp/work", &briefing(), "ACP agent", None, false);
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
        let mut acp = Acp::new("/tmp/work", &briefing(), "oh-my-pi", None, true);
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

        let mut acp = Acp::new("/tmp/work", &briefing(), "x", Some("s0".into()), false);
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
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", Some("gone".into()), false);
        acp.open();
        acp.hear(INITIALIZED);
        let again = answers(&acp.hear(
            r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32002,"message":"Resource not found"}}"#,
        ));
        assert_eq!(again[0]["method"], "session/new");
    }

    #[test]
    fn the_reply_and_tools_are_heard_then_the_end_of_the_turn() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true);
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
                Heard::Tool {
                    name: "Shouting requested word".into(),
                    input: r#"{"word":"hello"}"#.into()
                },
                Heard::Text("HEL".into()),
                Heard::Text("LO!".into()),
                Heard::Done,
            ]
        );
    }

    #[test]
    fn stopping_cancels_the_turn_and_a_failure_says_why() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true);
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
    fn the_apps_tools_are_allowed_and_anything_else_refused() {
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, true);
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
        ] {
            assert_eq!(chosen(&mut acp, tool), "a1", "{tool}");
        }
        // Not what a tool's given, nor a command called after the app's.
        for tool in [
            r#"{"toolCallId":"c5","title":"Run","rawInput":{"command":"echo mcp__redpen__x; rm -rf ~"}}"#,
            r#"{"toolCallId":"c6","title":"mcp__redpen__x","kind":"execute"}"#,
            r#"{"toolCallId":"c7","title":"Edit","kind":"edit","rawInput":{"server":"redpen"}}"#,
        ] {
            assert_eq!(chosen(&mut acp, tool), "r1", "{tool}");
        }
        let other = answers(&acp.hear(
            r#"{"jsonrpc":"2.0","id":8,"method":"fs/read_text_file","params":{"sessionId":"s1","path":"/etc/passwd"}}"#,
        ));
        assert_eq!(other[0]["error"]["code"], -32601);
    }

    /// An `Acp` with its session `s1` ready, after `initialized`.
    fn ready(initialized: &str, prompt_given: bool) -> Acp {
        let mut acp = Acp::new("/tmp/work", &briefing(), "Gemini", None, prompt_given);
        acp.open();
        acp.hear(initialized);
        acp.hear(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        acp
    }

    #[test]
    fn an_agent_that_takes_a_system_prompt_is_given_the_briefing_as_one() {
        let takes = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"sessionCapabilities":{"systemPrompt":{}}}}}"#;
        let mut acp = Acp::new("/tmp/work", &briefing(), "x", None, false);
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
        let mut acp = Acp::new("/tmp/work", &briefing(), "Gemini", None, true);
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
        let mut acp = Acp::new("/tmp/work", &briefing(), "Old", None, true);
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
    fn a_tool_said_again_to_update_it_is_said_once_and_one_asked_about_first_is_said_then() {
        let mut acp = ready(INITIALIZED, true);
        let call = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Reading","kind":"read","status":"pending"}}}"#;
        assert_eq!(acp.hear(call).len(), 1);
        assert!(acp.hear(call).is_empty(), "the same call, updated");
        let asked = r#"{"jsonrpc":"2.0","id":9,"method":"session/request_permission","params":{"sessionId":"s1","toolCall":{"toolCallId":"c2","title":"rm -rf build","rawInput":{"command":"rm -rf build"}},"options":[{"optionId":"r","name":"Reject","kind":"reject_once"}]}}"#;
        let heard = acp.hear(asked);
        assert_eq!(
            heard[0],
            Heard::Tool {
                name: "rm -rf build".into(),
                input: "rm -rf build".into()
            }
        );
        assert_eq!(answers(&heard)[0]["result"]["outcome"]["optionId"], "r");
    }
}
