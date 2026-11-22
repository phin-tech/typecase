//! Making the panel, what the app tells it, and its conversations: sending, queueing, keeping and stopping.

use super::*;

impl AgentPanel {
    pub fn new(setup: AgentSetup, window: &mut Window, cx: &mut Context<Self>) -> Self {
        bind_slash(cx);
        let placeholder = setup.wording.placeholder.clone();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(placeholder)
        });
        let typed = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            // The `/` menu follows what's typed, from its first line. The input says it changed when only its cursor
            // moved, as ↓ moves it, so only new text starts the menu again.
            if let InputEvent::Change = event {
                let text = input.read(cx).value().to_string();
                if text != this.slash_text {
                    this.slash_at = 0;
                    if this.slash_closed.as_deref() != Some(text.as_str()) {
                        this.slash_closed = None;
                    }
                    this.slash_text = text;
                    cx.notify();
                }
            }
            if let InputEvent::PressEnter { shift: false, .. } = event {
                let text = input.read(cx).value().trim().to_string();
                // While the agent answers, it's queued, and said when the agent is done.
                if text.is_empty() {
                    return;
                }
                input.update(cx, |input, cx| input.set_value("", window, cx));
                this.send(text, cx);
            }
        });
        let place = setup.place;
        // What the header offers follows the panel's state, kept in step here rather than as it's drawn.
        let synced = cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.sync(window, cx);
        });
        cx.defer_in(window, |this, window, cx| this.sync(window, cx));
        AgentPanel {
            input,
            width: setup.width,
            setup,
            threads: HashMap::new(),
            looking_at: None,
            app_topic: None,
            general: false,
            clock: 0,
            scroll: ScrollHandle::new(),
            chosen: HashMap::new(),
            models: HashMap::new(),
            builtin_mcp: HashMap::new(),
            offered: HashMap::new(),
            asking: HashSet::new(),
            pickers: HashMap::new(),
            place,
            general_switch: GeneralSwitch::default(),
            tools_open: HashSet::new(),
            not_now: HashSet::new(),
            offer_agents: false,
            slide: None,
            offset: Point::default(),
            dragged_from: None,
            _slid: None,
            _input: typed,
            slash_at: 0,
            slash_closed: None,
            slash_text: String::new(),
            _synced: synced,
        }
    }

    /// Tells it the app's agent, or the ACP agent its settings name, has changed, as after keeping
    /// [`AgentEvent::ChoseAgent`] or saving its settings. It reads [`AgentSetup::agent`] and [`AgentSetup::acp`] again,
    /// asks the agent what it offers, and shows that in the header.
    pub fn agent_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Tells it the person's own MCP servers ([`AgentSetup::servers`]) have changed. Each agent running is started
    /// again at its next message, going on with its session, so it's given them as they are now.
    pub fn servers_changed(&mut self, cx: &mut Context<Self>) {
        for thread in self.threads.values_mut() {
            if thread.running.is_some() {
                thread.stale = true;
            }
        }
        cx.notify();
    }
    /// Moves it to another side, or between docked and floating.
    pub fn set_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    /// Slides it in from its side, if it floats. The app starts drawing it first.
    pub fn slide_in(&mut self, cx: &mut Context<Self>) {
        self._slid = None;
        let slides = self.slide.map_or(0, |(_, slides)| slides + 1);
        self.slide = (self.place.floating && !cx.reduce_motion()).then_some((Slide::In, slides));
        cx.notify();
    }

    /// Slides it out to its side, if it floats, and then says [`AgentEvent::SlidOut`]; docked, it says so at once.
    /// Its conversations and their agents stay, for when it's back.
    pub fn slide_out(&mut self, cx: &mut Context<Self>) {
        if !self.place.floating || cx.reduce_motion() {
            self.slide = None;
            cx.emit(AgentEvent::SlidOut);
            return cx.notify();
        }
        let slides = self.slide.map_or(0, |(_, slides)| slides + 1);
        self.slide = Some((Slide::Out, slides));
        self._slid = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLIDE).await;
            let _ = this.update(cx, |this, cx| {
                this.slide = None;
                cx.emit(AgentEvent::SlidOut);
            });
        }));
        cx.notify();
    }

    /// Where it is, and how it's drawn there.
    pub fn place(&self) -> Place {
        self.place
    }

    /// Floats the panel if it's docked, or docks it if it floats, as the header's button does, and tells the app to
    /// keep it ([`AgentSetup::on_place`]).
    pub fn toggle_floating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = Place {
            floating: !self.place.floating,
            ..self.place
        };
        self.offset = Point::default();
        self.set_place(place, cx);
        if let Some(keep) = self.setup.on_place.clone() {
            keep(place, window, cx);
        }
    }

    /// Moves the floating panel with the pointer dragging its header, from where it last was.
    pub(super) fn drag_by_header(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(from) = self.dragged_from.replace(to)
            && self.place.floating
        {
            self.offset += to - from;
            cx.notify();
        }
    }

    /// Puts the floating panel back where the app put it, as a double click on its header does.
    pub(super) fn put_back(&mut self, cx: &mut Context<Self>) {
        if self.offset != Point::default() {
            self.offset = Point::default();
            cx.notify();
        }
    }

    /// Whether the keys are in the panel, in its input, for an app that marks the part of its window that has them.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.input
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
    }

    /// Shows the conversation about `topic`, or the one about nothing in particular, scrolled to its end. The app can
    /// call it as it draws: it asks to be drawn again only when the conversation showing changes.
    /// While [`AgentPanel::switch_general`] has it on the general conversation, that one shows instead.
    pub fn look_at(&mut self, topic: Option<String>, cx: &mut Context<Self>) {
        self.app_topic = topic;
        let topic = if self.general {
            None
        } else {
            self.app_topic.clone()
        };
        // Read now, so what was said before shows, and it's been seen.
        self.thread(&topic).unseen = false;
        if self.looking_at != topic {
            self.looking_at = topic;
            self.scroll.scroll_to_bottom();
            cx.notify();
        }
    }

    /// Switches between the conversation about what the app shows and the one about nothing in particular, as the
    /// button in the header does. The general one stays until switched back, whatever the app shows meanwhile.
    pub fn switch_general(&mut self, cx: &mut Context<Self>) {
        self.general = !self.general;
        self.look_at(self.app_topic.clone(), cx);
        cx.notify();
    }

    /// Makes the agent's name in the header a menu of the agents, so one can be chosen there. Choosing says
    /// [`AgentEvent::ChoseAgent`], and the app keeps it. An ACP agent is offered by the name the app's settings give it.
    pub fn offer_agents(&mut self, offer: bool, cx: &mut Context<Self>) {
        self.offer_agents = offer;
        cx.notify();
    }
    /// Chooses what the header shows to switch to the general conversation and back.
    pub fn set_general_switch(&mut self, switch: GeneralSwitch, cx: &mut Context<Self>) {
        self.general_switch = switch;
        cx.notify();
    }

    /// Whether it's on the general conversation by [`AgentPanel::switch_general`].
    pub fn on_general(&self) -> bool {
        self.general
    }

    /// Starts a message with `text`, for you to finish.
    pub fn draft(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.input.read(cx).focus_handle(cx).focus(window, cx);
    }

    /// Whether the conversation showing is waiting on its agent.
    pub fn busy(&self) -> bool {
        self.threads
            .get(&self.looking_at)
            .is_some_and(|thread| thread.busy)
    }
    /// Sends `message` in the conversation showing.
    pub fn send(&mut self, message: String, cx: &mut Context<Self>) {
        self.send_in(self.looking_at.clone(), message, cx);
    }

    /// Sends `message` in the conversation about `topic`, whether or not it's showing, naming the topic for the agent.
    /// While its agent is answering, it waits its turn.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "public; taking a reference would break the apps"
    )]
    pub fn send_in(&mut self, topic: Option<String>, message: String, cx: &mut Context<Self>) {
        if topic == self.looking_at {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
        let thread = self.thread(&topic);
        if thread.busy {
            thread.queued += 1;
            let number = thread.queued;
            thread.waiting.push_back((number, message));
            self.save_queue(&topic);
            return;
        }
        thread.said.push(Said::You(message.clone()));
        self.deliver(&topic, message, cx);
        self.save(&topic);
    }

    /// Ticks or unticks the task whose box is at byte `at` of the answer at `index` in `topic`'s conversation, keeps
    /// that in the conversation's file, and notes it for the agent to hear with the next message. Ticking it back
    /// leaves nothing to tell.
    pub(super) fn tick(
        &mut self,
        topic: &Topic,
        index: usize,
        at: usize,
        item: std::ops::Range<usize>,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let file = self.file(topic);
        let thread = self.thread(topic);
        let Some(Said::Agent(text)) = thread.said.get_mut(index) else {
            return;
        };
        if !transcript::tick(text, at, checked) {
            return;
        }
        let task = task(text, item);
        // Answers are kept in order, so which answer this is names it in the file, where thinking isn't kept.
        let answer = thread.said[..index]
            .iter()
            .filter(|said| matches!(said, Said::Agent(_)))
            .count();
        match thread
            .ticks
            .iter()
            .position(|tick| (tick.0, tick.1) == (index, at))
        {
            Some(again) => {
                thread.ticks.remove(again);
            }
            None => thread.ticks.push((index, at, checked, task)),
        }
        if let Some(file) = file {
            let _ = transcript::append(
                &file,
                &[Entry::Ticked {
                    answer,
                    at,
                    checked,
                }],
            );
        }
        cx.notify();
    }

    /// Writes `message` to `topic`'s agent, starting it if it isn't running, or if another agent's been chosen since.
    pub(super) fn deliver(&mut self, topic: &Topic, message: String, cx: &mut Context<Self>) {
        let kind = (self.setup.agent)(cx);
        self.clock += 1;
        let clock = self.clock;
        let reads = self.reads(topic, cx);
        let thread = self.thread(topic);
        thread.used = clock;
        if thread.stale
            || thread
                .running
                .as_ref()
                .is_some_and(|running| running.kind != kind || running.reads != reads)
        {
            thread.running = None;
            thread.stale = false;
        }
        let mut message = message;
        if self.threads[topic].running.is_none() {
            if let Err(why) = self.start(topic, kind, cx) {
                self.thread(topic).said.push(Said::Failed(why));
                return;
            }
            self.end_spare(topic);
            // An agent that can't pick up its session is told what was said before, which it doesn't remember.
            let thread = self.thread(topic);
            let before = thread.said.len().saturating_sub(1);
            if !kind.resumes() && before > 0 {
                let earlier: Vec<Entry> = thread.said[..before].iter().filter_map(entry).collect();
                message = format!(
                    "Earlier in this conversation, which you don't remember:\n\n{}\n\nNow: {message}",
                    transcript::recap(&earlier, RECAP)
                );
            }
        }
        // What was ticked in its answers since, so it knows where the person has got to.
        let ticks = std::mem::take(&mut self.thread(topic).ticks);
        let message = with_ticks(&message, &ticks);
        let stopped = self.setup.wording.say("The agent stopped listening", &[]);
        let thread = self.thread(topic);
        let lines = match &mut thread.running {
            Some(running) => running.talk.say(&about(&message, topic.as_deref())),
            None => vec![],
        };
        for line in lines {
            if let Err(error) = write(thread, &line) {
                thread.running = None;
                thread
                    .said
                    .push(Said::Failed(format!("{stopped}: {error}")));
                return;
            }
        }
        thread.busy = true;
    }

    /// The folder `topic`'s agent may read, as the app says now, as an absolute path without links where it can be
    /// found.
    pub(super) fn reads(&self, topic: &Topic, cx: &App) -> Option<PathBuf> {
        let folder = (self.setup.reads.as_ref()?)(cx, topic.as_deref())?;
        Some(std::fs::canonicalize(&folder).unwrap_or(folder))
    }

    /// `topic`'s conversation, read from its file the first time it's wanted.
    pub(super) fn thread(&mut self, topic: &Topic) -> &mut Thread {
        let file = self.file(topic);
        self.threads
            .entry(topic.clone())
            .or_insert_with(|| load(file))
    }
    /// Where `topic`'s conversation is kept, if conversations are.
    pub(super) fn file(&self, topic: &Topic) -> Option<PathBuf> {
        let folder = self.setup.conversations.as_ref()?;
        Some(transcript::file(folder, topic.as_deref()))
    }

    /// Keeps `topic`'s queue beside its conversation, so what was waiting is still there after a quit.
    pub(super) fn save_queue(&mut self, topic: &Topic) {
        let Some(file) = self.file(topic) else {
            return;
        };
        let queued: Vec<String> = self.threads.get(topic).map_or_else(Vec::new, |thread| {
            thread
                .waiting
                .iter()
                .map(|(_, text)| text.clone())
                .collect()
        });
        // A folder that can't be written is said once, by the conversation's own saving, so it isn't again here.
        let _ = transcript::write_queue(&file, &queued);
    }

    /// Says the first message queued in the conversation showing now, as when a queue kept from before is waiting
    /// on an agent that isn't answering.
    pub(super) fn send_waiting(&mut self, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        if thread.busy {
            return;
        }
        let Some((_, message)) = thread.waiting.pop_front() else {
            return;
        };
        thread.said.push(Said::You(message.clone()));
        self.deliver(&topic, message, cx);
        self.save(&topic);
        self.save_queue(&topic);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Adds to `topic`'s file what's been said since it was last saved, except an answer still arriving. If it can't
    /// be written, the conversation says so once.
    pub(super) fn save(&mut self, topic: &Topic) {
        let file = self.file(topic);
        let unkept = self
            .setup
            .wording
            .say("This conversation can't be kept", &[]);
        let Some(thread) = self.threads.get_mut(topic) else {
            return;
        };
        let end = match thread.said.last() {
            Some(Said::Agent(_)) if thread.busy => thread.said.len() - 1,
            _ => thread.said.len(),
        };
        if end <= thread.saved {
            return;
        }
        let entries: Vec<Entry> = thread.said[thread.saved..end]
            .iter()
            .filter_map(entry)
            .collect();
        thread.saved = end;
        if let Some(file) = file
            && let Err(error) = transcript::append(&file, &entries)
            && !thread.unkept
        {
            thread.unkept = true;
            thread.said.push(Said::Failed(format!("{unkept}: {error}")));
        }
    }

    /// Ends the agents past [`MOST_RUNNING`], those used longest ago first, leaving `keep`'s and any answering.
    fn end_spare(&mut self, keep: &Topic) {
        let mut idle: Vec<(u64, Topic)> = self
            .threads
            .iter()
            .filter(|(topic, thread)| thread.running.is_some() && !thread.busy && *topic != keep)
            .map(|(topic, thread)| (thread.used, topic.clone()))
            .collect();
        let running = self
            .threads
            .values()
            .filter(|thread| thread.running.is_some())
            .count();
        idle.sort();
        for (_, topic) in idle.into_iter().take(running.saturating_sub(MOST_RUNNING)) {
            self.thread(&topic).running = None;
        }
    }

    /// Stops the agent answering in the conversation showing. Claude Code has no way to be stopped short, so it's
    /// ended, and resumed at the next message.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let stopped = self.setup.wording.say("Stopped.", &[]);
        let thread = self.thread(&topic);
        if !thread.busy {
            return;
        }
        match thread
            .running
            .as_mut()
            .and_then(|running| running.talk.stop())
        {
            Some(line) => {
                let _ = write(thread, &line);
            }
            None => {
                thread.running = None;
                thread.said.push(Said::Failed(stopped));
            }
        }
        thread.busy = false;
        thread.unqueue_all();
        self.save(&topic);
        self.save_queue(&topic);
        cx.notify();
    }

    /// Takes back the message queued as `number` in the conversation showing, before it's said.
    pub fn unqueue(&mut self, number: u64, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        thread.waiting.retain(|(queued, _)| *queued != number);
        self.save_queue(&topic);
        cx.notify();
    }

    /// Takes the message queued as `number` back into the box to change, before what's there already.
    pub(super) fn edit_queued(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        let topic = self.looking_at.clone();
        let thread = self.thread(&topic);
        let Some(at) = thread
            .waiting
            .iter()
            .position(|(queued, _)| *queued == number)
        else {
            return;
        };
        let (_, text) = thread.waiting.remove(at).expect("just found");
        self.save_queue(&topic);
        let typed = self.input.read(cx).value().trim().to_string();
        let text = if typed.is_empty() {
            text
        } else {
            format!("{text}\n\n{typed}")
        };
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    /// Puts what you last said in the conversation showing back in the box, as ↑ does in an empty one.
    pub(super) fn recall(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.threads.get(&self.looking_at).and_then(|thread| {
            thread.said.iter().rev().find_map(|said| match said {
                Said::You(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(text) = last {
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    /// Forgets the conversation showing, and ends its agent, so the next message starts a new one. Its file is put
    /// aside, not deleted, so it can still be read.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.threads.remove(&self.looking_at);
        if let Some(file) = self.file(&self.looking_at) {
            let _ = transcript::put_aside(&file, SystemTime::now());
            let _ = transcript::write_queue(&file, &[]);
        }
        // Read again, it's empty, rather than read when it's next drawn.
        self.threads
            .insert(self.looking_at.clone(), Thread::default());
        cx.notify();
    }
    /// Whether the conversation is scrolled to its end, or near enough, or has nothing to scroll.
    pub(super) fn at_bottom(&self) -> bool {
        let (offset, most) = (self.scroll.offset().y, self.scroll.max_offset().y);
        most <= px(0.) || -offset >= most - px(24.)
    }
}
