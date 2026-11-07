//! The Agent Client Protocol (<https://agentclientprotocol.com>), which oh-my-pi speaks as `omp acp` and many other
//! agents speak themselves or through an adapter: JSON-RPC 2.0, a line each way, the app the client.
//!
//! Unlike the other protocols, a conversation has to be set up before anything is said, and the agent names its
//! session: [`Acp`] keeps track of where that's got to. It's started with [`Acp::open`], which says `initialize`;
//! what the agent answers is read by [`Acp::hear`], which says `session/new`, or `session/resume` or `session/load`
//! to go on with a session begun before, and holds what's said with [`Acp::say`] until the session is ready.
//!
//! The agent is given the app's MCP server when the session starts, and asks nothing of the client but permission:
//! the app's own tools are allowed, and anything else is turned down, since the panel has no way to ask the person.
//! It's told it can't read or write files or run terminals through the client, so it never asks to.

use std::collections::{HashMap, VecDeque};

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
    /// The app's MCP server, as `session/new` takes it.
    servers: Value,
    /// The app's MCP server's name, so its tools can be allowed.
    server: String,
    /// What to tell the agent about the app before the first message of a new session, for an agent that can't be
    /// given it any other way; none for one that's been given it on its command line.
    briefing: Option<String>,
    /// Whether the session in hand has been told the briefing.
    briefed: bool,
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
}

impl Acp {
    /// A conversation in `cwd`, an absolute path, with the app's MCP server from `briefing`, which says the agent's
    /// name, `agent`, if it asks for it. `resume` is the agent's session to go on with, from before. The briefing's
    /// prompt is put before the first message unless `prompt_given`, as it is for an agent given it on its command
    /// line.
    pub fn new(
        cwd: impl Into<String>,
        briefing: &Briefing,
        agent: &str,
        resume: Option<String>,
        prompt_given: bool,
    ) -> Acp {
        let server = &briefing.server;
        let env: Vec<Value> = server
            .agent_variable
            .iter()
            .map(|variable| json!({ "name": variable, "value": agent }))
            .collect();
        Acp {
            cwd: cwd.into(),
            servers: json!([{
                "name": server.name,
                "command": server.command,
                "args": server.args,
                "env": env,
            }]),
            server: server.name.clone(),
            briefing: (!prompt_given && !briefing.prompt.is_empty())
                .then(|| briefing.prompt.clone()),
            briefed: false,
            session: None,
            resume,
            replaying: false,
            next: 0,
            asked: HashMap::new(),
            held: VecDeque::new(),
            answering: None,
        }
    }

    /// The first line to send: `initialize`, saying the client reads and writes no files and runs no terminals.
    pub fn open(&mut self) -> String {
        self.request(
            Asked::Initialize,
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false,
                },
                "clientInfo": { "name": "typecase", "version": env!("CARGO_PKG_VERSION") },
            }),
        )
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

    /// The line that stops the agent answering, if it is.
    pub fn stop(&mut self) -> Option<String> {
        let session = self.session.as_ref()?;
        self.answering.take()?;
        Some(
            json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } })
                .to_string(),
        )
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
            // A request of the agent's.
            (Some(method), Some(id)) => {
                vec![Heard::Answer(self.answer(method, id, &line["params"]))]
            }
            (Some("session/update"), None) if !self.replaying => update(&line["params"]["update"]),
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
        let failed = line.get("error").map(why);
        match (asked, failed) {
            (Asked::Initialize, Some(why)) => vec![Heard::Failed(why)],
            (Asked::Initialize, None) => {
                let capabilities = &result["agentCapabilities"];
                let resumes = capabilities["sessionCapabilities"].get("resume").is_some();
                let loads = capabilities["loadSession"] == true;
                let line = match self.resume.clone() {
                    Some(session) if resumes => self.go_on("session/resume", &session),
                    Some(session) if loads => {
                        self.replaying = true;
                        self.go_on("session/load", &session)
                    }
                    _ => self.begin(),
                };
                vec![Heard::Answer(line)]
            }
            (Asked::New, Some(why)) => vec![Heard::Failed(why)],
            (Asked::New, None) => match result["sessionId"].as_str() {
                Some(session) => {
                    self.session = Some(session.to_string());
                    self.briefed = false;
                    let mut heard = vec![Heard::Session(session.to_string())];
                    heard.extend(self.release());
                    heard
                }
                None => vec![Heard::Failed("The agent began no session.".to_string())],
            },
            // A session that can't be gone on with is begun again: the agent's lost what was said, but can still
            // answer.
            (Asked::GoOn, Some(_)) => {
                self.replaying = false;
                vec![Heard::Answer(self.begin())]
            }
            (Asked::GoOn, None) => {
                self.replaying = false;
                self.session = self.resume.clone();
                // Told when it began.
                self.briefed = true;
                self.release()
            }
            (Asked::Prompt, failed) => {
                self.answering = None;
                match (failed, result["stopReason"].as_str()) {
                    (Some(why), _) => vec![Heard::Failed(why)],
                    (None, Some("refusal")) => {
                        vec![Heard::Failed("The agent refused to answer.".to_string())]
                    }
                    (None, _) => vec![Heard::Done],
                }
            }
        }
    }

    /// The answer to the agent's request `method`. Permission is given for the app's own tools and refused for
    /// anything else; anything but permission isn't a method the client has.
    fn answer(&mut self, method: &str, id: &Value, params: &Value) -> String {
        let result = match method {
            "session/request_permission" => {
                let kinds: &[&str] = if self.is_the_apps(&params["toolCall"]) {
                    &["allow_once", "allow_always"]
                } else {
                    &["reject_once", "reject_always"]
                };
                let chosen = params["options"].as_array().and_then(|options| {
                    kinds
                        .iter()
                        .find_map(|kind| options.iter().find(|option| option["kind"] == *kind))
                });
                match chosen {
                    Some(option) => json!({
                        "outcome": { "outcome": "selected", "optionId": option["optionId"] }
                    }),
                    None => json!({ "outcome": { "outcome": "cancelled" } }),
                }
            }
            _ => {
                return json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("The client has no {method}.") },
                })
                .to_string();
            }
        };
        json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
    }

    /// Whether `tool` is one of the app's MCP server's, by its name as agents give an MCP tool's: `mcp__app__tool`
    /// (Claude Code, oh-my-pi's `mcp__app_tool`) or `tool (app MCP Server)` (Gemini CLI).
    fn is_the_apps(&self, tool: &Value) -> bool {
        let said = tool.to_string();
        said.contains(&format!("mcp__{}_", self.server))
            || said.contains(&format!("({} MCP Server)", self.server))
    }

    fn begin(&mut self) -> String {
        self.request(
            Asked::New,
            "session/new",
            json!({ "cwd": self.cwd, "mcpServers": self.servers }),
        )
    }

    fn go_on(&mut self, method: &str, session: &str) -> String {
        self.request(
            Asked::GoOn,
            method,
            json!({ "sessionId": session, "cwd": self.cwd, "mcpServers": self.servers }),
        )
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
        let mut prompt = vec![];
        if !self.briefed
            && let Some(briefing) = &self.briefing
        {
            prompt.push(json!({ "type": "text", "text": briefing }));
        }
        self.briefed = true;
        prompt.push(json!({ "type": "text", "text": message }));
        let line = self.request(
            Asked::Prompt,
            "session/prompt",
            json!({ "sessionId": session, "prompt": prompt }),
        );
        self.answering = Some(self.next);
        line
    }

    fn request(&mut self, asked: Asked, method: &str, params: Value) -> String {
        self.next += 1;
        self.asked.insert(self.next, asked);
        json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }).to_string()
    }
}

/// What a `session/update` says: more of the reply, or a tool being used, by the title the agent gives it.
pub fn update(update: &Value) -> Vec<Heard> {
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => match &update["content"] {
            content if content["type"] == "text" => content["text"]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(|text| Heard::Text(text.to_string()))
                .into_iter()
                .collect(),
            _ => vec![],
        },
        Some("tool_call") => {
            let input = &update["rawInput"];
            let input = match input["command"].as_str() {
                Some(command) => command.to_string(),
                None if input.is_null()
                    || input.as_object().is_some_and(|input| input.is_empty()) =>
                {
                    String::new()
                }
                None => input.to_string(),
            };
            vec![Heard::Tool {
                name: update["title"].as_str().unwrap_or("tool").to_string(),
                input,
            }]
        }
        _ => vec![],
    }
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
        let other = answers(&acp.hear(
            r#"{"jsonrpc":"2.0","id":8,"method":"fs/read_text_file","params":{"sessionId":"s1","path":"/etc/passwd"}}"#,
        ));
        assert_eq!(other[0]["error"]["code"], -32601);
    }
}
