//! An agent's process: starting it for a conversation, hearing what it says, and its end.

use super::*;

/// An agent's process, while it runs. Dropping it ends the agent.
pub(super) struct Running {
    pub(super) kind: AgentKind,
    /// What it's called, an ACP agent by its own name.
    pub(super) label: String,
    pub(super) talk: Talk,
    /// Which start of the agent this is, so the end of one that's been replaced isn't taken for the new one's.
    pub(super) start: u64,
    /// The folder it was given to read, so it's started again when the conversation's changes.
    pub(super) reads: Option<PathBuf>,
    pub(super) child: Child,
    pub(super) stdin: ChildStdin,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Writes `line` to `thread`'s agent.
pub(super) fn write(thread: &mut Thread, line: &str) -> std::io::Result<()> {
    let Some(running) = &mut thread.running else {
        return Err(std::io::ErrorKind::NotConnected.into());
    };
    writeln!(running.stdin, "{line}")?;
    running.stdin.flush()
}

impl AgentPanel {
    /// Starts `kind` for `topic`'s conversation in the app's folder, in the conversation's session, and listens to it
    /// until it ends. Says why it couldn't.
    pub(super) fn start(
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

    pub(super) fn hear(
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

    /// An agent's output has ended: it's stopped, whether asked to or not.
    pub(super) fn ended(&mut self, topic: &Topic, start: u64, cx: &mut Context<Self>) {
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
}
