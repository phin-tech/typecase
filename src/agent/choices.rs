//! The agent's model and effort: what it offers, the header's pickers for them, and what's chosen.

use super::*;

impl AgentPanel {
    /// Keeps the header in step with the agent: asks it what it offers if that isn't known yet, and makes a picker for
    /// each model and effort setting it has, dropping those it no longer has. Runs whenever the panel changes.
    pub(super) fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    pub(super) fn shown_settings(&self, kind: AgentKind, cx: &App) -> Vec<Setting> {
        self.settings(kind, cx)
            .into_iter()
            .filter(|setting| matches!(setting.kind, SettingKind::Model | SettingKind::Effort))
            .filter(|setting| !setting.choices.is_empty())
            .collect()
    }

    /// What tells one agent's offer from another's: its kind, and an ACP agent's command, which can change.
    pub(super) fn agent_key(&self, kind: AgentKind, cx: &App) -> String {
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

    /// What's chosen for `kind`: what was chosen while the panel's been open, or else what the app kept.
    pub(super) fn chosen_for(&self, kind: AgentKind, cx: &App) -> Chosen {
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
    pub(super) fn settings(&self, kind: AgentKind, cx: &App) -> Vec<Setting> {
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

    /// The ACP agent the app's settings name, if `kind` is one.
    pub(super) fn acp_agent(&self, kind: AgentKind, cx: &App) -> Option<AcpAgent> {
        if kind != AgentKind::Acp {
            return None;
        }
        self.setup.acp.as_ref().and_then(|acp| acp(cx))
    }

    /// What `kind` is called: an ACP agent by the name it's given.
    pub(super) fn label(&self, kind: AgentKind, cx: &App) -> String {
        self.acp_agent(kind, cx)
            .map_or_else(|| kind.label().to_string(), |acp| acp.label)
    }
}
