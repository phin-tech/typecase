//! Drawing the panel: its header, the conversation showing, and where you type.

use super::slash::{SlashKey, SlashLine};
use super::*;

/// What dragging the panel's edge carries, and draws as nothing, since the edge itself follows the pointer.
#[derive(Clone)]
struct Resize;

impl Render for Resize {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// The floating panel being dragged by its header.
#[derive(Clone)]
struct Move;

impl Render for Move {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl AgentPanel {
    /// The agent's name in the header, as a menu of the agents if they're offered.
    fn agent_name(&self, kind: AgentKind, label: String, cx: &mut Context<Self>) -> AnyElement {
        if !self.offer_agents {
            return label.into_any_element();
        }
        let view = cx.entity();
        let names: Vec<(AgentKind, String)> = AgentKind::ALL
            .iter()
            .map(|&each| (each, self.label(each, cx)))
            .collect();
        Button::new("agent-kind")
            .ghost()
            .xsmall()
            .label(label)
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for (each, name) in &names {
                    let (view, each) = (view.clone(), *each);
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(each == kind)
                            .on_click(move |_, _, cx| {
                                view.update(cx, |_, cx| cx.emit(AgentEvent::ChoseAgent(each)));
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    /// What the header's info icon says: how `kind`, called `label`, reaches the app's tools.
    fn connection_said(&self, kind: AgentKind, label: &str) -> String {
        let server = &self.setup.briefing.server.name;
        let command = self
            .setup
            .command
            .as_ref()
            .map_or("", |(name, _)| name.as_str());
        let values = [("agent", label), ("server", server), ("command", command)];
        let wording = &self.setup.wording;
        match reaches(kind, self.builtin_mcp.get(&kind).copied()) {
            Reaches::Mcp => wording.say(
                "%{agent} reaches the tools through the app's MCP server, %{server}.",
                &values,
            ),
            Reaches::Command => wording.say(
                "This %{agent} has no MCP built in, so it reaches the tools by running the app's command, %{command}, the only one it may run.",
                &values,
            ),
            Reaches::Either => wording.say(
                "%{agent} reaches the tools through the app's MCP server, %{server}, if it has MCP built in, or else by running the app's command, %{command}. Which is decided when it starts.",
                &values,
            ),
            Reaches::Acp => wording.say(
                "%{agent} is spoken to over the Agent Client Protocol (ACP), which hands it the app's MCP server, %{server}, for the tools.",
                &values,
            ),
        }
    }

    /// What the header shows to switch conversations, as [`GeneralSwitch`] says.
    fn general_switch(
        &self,
        shown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let wording = &self.setup.wording;
        let general = self.general;
        let toggle = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.switch_general(cx);
        };
        let to_general = wording.say("The conversation about everything", &[]);
        Some(match &self.general_switch {
            GeneralSwitch::Hidden => return None,
            GeneralSwitch::Arrows => {
                let (label, tooltip, icon) = if general {
                    (
                        shown,
                        wording.say("Back to this one's conversation", &[]),
                        IconName::ArrowLeft,
                    )
                } else {
                    (wording.general.clone(), to_general, IconName::ArrowRight)
                };
                Button::new("agent-switch")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(icon).xsmall())
                    .label(label)
                    .tooltip(tooltip)
                    .on_click(cx.listener(toggle))
                    .into_any_element()
            }
            GeneralSwitch::Toggle => Button::new("agent-switch")
                .ghost()
                .xsmall()
                .selected(general)
                .label(wording.general.clone())
                .tooltip(to_general)
                .on_click(cx.listener(toggle))
                .into_any_element(),
            GeneralSwitch::Custom(draw) => {
                let switching = Switching {
                    general,
                    topic: shown,
                    general_name: wording.general.clone(),
                };
                div()
                    .id("agent-switch")
                    .cursor_pointer()
                    .on_click(cx.listener(toggle))
                    .child(draw(&switching, window, cx))
                    .into_any_element()
            }
        })
    }

    /// Follows a drag of the panel's inner edge, keeping it between its narrowest and what leaves the window room.
    fn resize(&mut self, event: &DragMoveEvent<Resize>, window: &Window, cx: &mut Context<Self>) {
        let pointer = f32::from(event.event.position.x);
        let widest = (f32::from(window.viewport_size().width) - LEAVES).max(NARROWEST);
        let width = match self.place.side {
            Side::Right => f32::from(event.bounds.right()) - pointer,
            Side::Left => pointer - f32::from(event.bounds.left()),
        }
        .clamp(NARROWEST, widest);
        self.width = Some(width);
        cx.emit(AgentEvent::Resized(self.width));
        cx.notify();
    }
}

/// Whether `url` is for the web, which opens by itself; anything else is the app's to handle.
pub(super) fn for_the_web(url: &str) -> bool {
    ["https:", "http:", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.header(window, cx);
        let pickers = self.pickers_row(cx);
        let found = self.found_app(cx);
        let conversation = self.conversation(cx);
        let focused = self.has_focus(window, cx);
        let composer = self.composer(focused, cx);
        let edge = self.edge(cx);
        let theme = cx.theme();
        let Place {
            side,
            floating,
            has_edge,
        } = self.place;
        let panel = v_flex()
            .id("agent")
            .key_context("AgentPanel")
            .on_action(cx.listener(|this, _: &SlashUp, window, cx| {
                this.slash_key(SlashKey::Up, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SlashDown, window, cx| {
                this.slash_key(SlashKey::Down, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SlashChoose, window, cx| {
                this.slash_key(SlashKey::Choose, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SlashClose, window, cx| {
                this.slash_key(SlashKey::Close, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Recall, window, cx| this.recall(window, cx)))
            .relative()
            .h_full()
            .map(|panel| match self.width {
                Some(width) => panel.w(px(width)),
                None => panel.w(rems(OWN_WIDTH)),
            })
            .flex_none()
            // Floating, it's over the app's view: a click or scroll on it is the panel's, not that view's under it.
            .occlude()
            // Docked too it has a background of its own and keeps to its bounds, so in a narrow window, where the
            // app's view runs on under it, that view doesn't show through.
            .bg(theme.background)
            .overflow_hidden()
            .border_color(theme.border)
            .map(|panel| match (floating, side) {
                (true, _) => panel.border_1().rounded_lg().shadow_lg(),
                (false, _) if !has_edge => panel,
                (false, Side::Right) => panel.border_l_1(),
                (false, Side::Left) => panel.border_r_1(),
            })
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<Resize>, window, cx| {
                    this.resize(event, window, cx);
                }),
            )
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Move>, _, cx| {
                this.drag_by_header(event.event.position, cx);
            }))
            // Where it's been dragged to, floating, from where the app put it.
            .when(floating, |panel| {
                panel.left(self.offset.x).top(self.offset.y)
            })
            .child(edge)
            .child(header)
            .children(pickers)
            .children(found)
            .child(conversation)
            .child(composer);
        self.sliding(panel, window)
    }
}

/// The parts of the panel as it's drawn, each reading the panel's state and building its elements.
impl AgentPanel {
    /// What the conversation is about, the agent, the switch to the general conversation and back, how the agent
    /// reaches the tools, how full its context is, and what's answering here and elsewhere.
    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        // To the general conversation and back, when the app shows something to have one about.
        let switch = self
            .app_topic
            .clone()
            .and_then(|shown| self.general_switch(shown, window, cx));
        let kind = (self.setup.agent)(cx);
        let label = self.label(kind, cx);
        let agent_name = self.agent_name(kind, label.clone(), cx);
        let connection = self.connection(kind, &label);
        let context = self.context_meter(cx);
        let wording = &self.setup.wording;
        let topic = &self.looking_at;
        let busy = self.busy();
        let answered_elsewhere = self
            .threads
            .iter()
            .filter(|(other, thread)| *other != topic && thread.unseen)
            .count();
        let answering_elsewhere = self
            .threads
            .iter()
            .filter(|(other, thread)| *other != topic && thread.busy)
            .count();
        let title = topic.clone().unwrap_or_else(|| wording.general.clone());
        let elsewhere = wording.say(
            "%{count} answering elsewhere",
            &[("count", &answering_elsewhere.to_string())],
        );
        let answering = wording.answering.clone();
        let place = self.place_button(cx);
        let floating = self.place.floating;
        let theme = cx.theme();
        h_flex()
            .id("agent-header")
            .px_3()
            .py_2()
            .gap_2()
            .justify_between()
            .text_sm()
            .text_color(theme.muted_foreground)
            // Floating, it's dragged by its header out of the way of what's under it, and a double click puts it back.
            .when(floating, |header| {
                header
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, _| {
                            this.dragged_from = Some(event.position);
                        }),
                    )
                    .on_drag(Move, |drag, _, _, cx| cx.new(|_| drag.clone()))
                    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                        if event.click_count() == 2 {
                            this.put_back(cx);
                        }
                    }))
            })
            .child(
                // Shrinks, its title cut short, so what's after it in the header keeps its room.
                h_flex()
                    .flex_1()
                    .gap_2()
                    .min_w_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(title),
                    )
                    .child(agent_name)
                    .children(switch)
                    .child(connection),
            )
            .children(context)
            .when(busy, |header| header.child(answering))
            .when(!busy && answering_elsewhere > 0, |header| {
                header.child(elsewhere)
            })
            .when(answered_elsewhere > 0, |header| {
                header.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.accent_foreground)
                        .child(wording.say(
                            "%{count} answered elsewhere",
                            &[("count", &answered_elsewhere.to_string())],
                        )),
                )
            })
            .children(place)
    }

    /// The header's button to float the panel or dock it, for an app that keeps the choice ([`AgentSetup::on_place`]).
    fn place_button(&self, cx: &Context<Self>) -> Option<Button> {
        self.setup.on_place.as_ref()?;
        let wording = &self.setup.wording;
        let (icon, tooltip) = if self.place.floating {
            (IconName::Pin, wording.say("Dock the panel", &[]))
        } else {
            (
                IconName::PictureInPicture2,
                wording.say("Float the panel", &[]),
            )
        };
        Some(
            Button::new("agent-place")
                .ghost()
                .xsmall()
                .flex_none()
                .icon(icon)
                .tooltip(tooltip)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_floating(window, cx))),
        )
    }

    /// A small button for the app to show in place of the hidden floating panel, which it brings back with a click the
    /// app adds: "Ask" and the agent's name, with a dot while it's answering or has answered in a conversation not yet
    /// looked at. The app places it, as it does the panel.
    pub fn pill(&self, cx: &App) -> Stateful<Div> {
        let kind = (self.setup.agent)(cx);
        let label = self.label(kind, cx);
        let waiting = self.busy() || self.threads.values().any(|thread| thread.unseen);
        let theme = cx.theme();
        h_flex()
            .id("agent-pill")
            .px_3()
            .py_1p5()
            .gap_2()
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_md()
            .cursor_pointer()
            .text_sm()
            .text_color(theme.foreground)
            .hover(|pill| pill.bg(theme.accent))
            .child(
                Icon::new(IconName::MessageCircle)
                    .small()
                    .text_color(theme.muted_foreground),
            )
            .child(self.setup.wording.say("Ask %{agent}", &[("agent", &label)]))
            .when(waiting, |pill| {
                pill.child(div().size_2().rounded_full().bg(theme.primary))
            })
    }

    /// The header's info icon, which says on hover how `kind`, called `label`, reaches the app's tools.
    fn connection(&self, kind: AgentKind, label: &str) -> Stateful<Div> {
        let said = self.connection_said(kind, label);
        let title = self
            .setup
            .wording
            .say("How %{agent} reaches the tools", &[("agent", label)]);
        div()
            .id("agent-connection")
            // A small panel on hover: what it is, and the sentence that says.
            .tooltip(move |window, cx| {
                let (title, said) = (title.clone(), said.clone());
                Tooltip::element(move |_, cx| {
                    v_flex()
                        .max_w(rems(17.))
                        .py_1()
                        .gap_0p5()
                        .child(div().font_semibold().child(title.clone()))
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(said.clone()),
                        )
                })
                .build(window, cx)
            })
            .child(
                Button::new("agent-connection-icon")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Info).small()),
            )
    }

    /// How full the agent's context is: a share and a bar where it says how much it holds, or the tokens alone.
    fn context_meter(&self, cx: &App) -> Option<AnyElement> {
        let thread = self.threads.get(&self.looking_at)?;
        let used = thread.context?;
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let tokens = if used >= 1000 {
            format!("{}k", used / 1000)
        } else {
            used.to_string()
        };
        Some(match thread.window.filter(|window| *window > 0) {
            Some(window) => {
                let share = (used as f32 / window as f32).min(1.);
                let color = if share >= 0.8 {
                    theme.danger
                } else {
                    theme.muted_foreground
                };
                h_flex()
                    .id("agent-context")
                    .flex_none()
                    .gap_1()
                    .text_xs()
                    .text_color(color)
                    .child(
                        div()
                            .w(rems(2.5))
                            .h(rems(0.3))
                            .rounded_full()
                            .bg(theme.border)
                            .child(div().h_full().w(relative(share)).rounded_full().bg(color)),
                    )
                    .child(format!("{}%", (share * 100.).round()))
                    .tooltip({
                        let said = wording.say(
                            "%{tokens} of %{window} tokens of context used",
                            &[
                                ("tokens", &tokens),
                                ("window", &format!("{}k", window / 1000)),
                            ],
                        );
                        move |window, cx| Tooltip::new(said.clone()).build(window, cx)
                    })
                    .into_any_element()
            }
            None => div()
                .flex_none()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(wording.say("%{tokens} tokens", &[("tokens", &tokens)]))
                .into_any_element(),
        })
    }

    /// The model and effort pickers under the header, if the agent offers either.
    fn pickers_row(&self, cx: &App) -> Option<Div> {
        let kind = (self.setup.agent)(cx);
        // The pickers are made by `sync`; this only shows them, in the order the agent gives its settings.
        let menus: Vec<AnyElement> = self
            .shown_settings(kind, cx)
            .iter()
            .filter_map(|setting| self.pickers.get(&setting.id))
            .map(|(picker, _)| picker.clone().into_any_element())
            .collect();
        (!menus.is_empty()).then(|| h_flex().px_2().pb_1().gap_1().children(menus))
    }

    /// Another app found on this Mac, not yet answered about: asked about at the top, once, until it's answered.
    fn found_app(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        use typecase_agent::discovery::Answer;
        let app = self
            .setup
            .found
            .as_ref()
            .map(|found| found(cx))
            .unwrap_or_default()
            .into_iter()
            .find(|app| !self.not_now.contains(&app.id))?;
        let label = self.label((self.setup.agent)(cx), cx);
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let answer = |answer: Answer, id: String| {
            cx.listener(move |this, _, _, cx| {
                if answer == Answer::NotNow {
                    this.not_now.insert(id.clone());
                }
                cx.emit(AgentEvent::Found {
                    id: id.clone(),
                    answer,
                });
                cx.notify();
            })
        };
        Some(
            v_flex()
                .id("agent-found")
                .mx_4()
                .mb_2()
                .p_3()
                .gap_2()
                .rounded_lg()
                .border_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .text_sm()
                .child(wording.say(
                    "%{app} is on this Mac. Let %{agent} use %{app}'s tools too?",
                    &[("app", &app.title), ("agent", &label)],
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("found-allow")
                                .debug_selector(|| "found-allow".into())
                                .small()
                                .primary()
                                .label(wording.say("Allow", &[]))
                                .on_click(answer(Answer::Allow, app.id.clone())),
                        )
                        .child(
                            Button::new("found-not-now")
                                .debug_selector(|| "found-not-now".into())
                                .small()
                                .label(wording.say("Not now", &[]))
                                .on_click(answer(Answer::NotNow, app.id.clone())),
                        )
                        .child(
                            Button::new("found-never")
                                .debug_selector(|| "found-never".into())
                                .small()
                                .ghost()
                                .label(wording.say("Never", &[]))
                                .on_click(answer(Answer::Never, app.id.clone())),
                        ),
                ),
        )
    }

    /// The conversation showing, scrolled: what's been said, what the agent's doing, and what's waiting to be sent.
    fn conversation(&self, cx: &Context<Self>) -> Stateful<Div> {
        v_flex()
            .id("agent-said")
            .flex_1()
            .min_h_0()
            .px_4()
            .pb_3()
            .gap_4()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            // Drawn again as it's scrolled, so the button back to the end comes and goes.
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .children(self.empty(cx))
            .children(self.said(cx))
            .children(self.working(cx))
            .children(self.waiting(cx))
    }

    /// What an empty conversation says, inviting the first message, and the app's first few commands to start with,
    /// each a card that does what choosing it from the `/` menu does.
    fn empty(&self, cx: &Context<Self>) -> Option<Div> {
        let said = self.threads.get(&self.looking_at);
        if said.is_some_and(|thread| !thread.said.is_empty()) {
            return None;
        }
        let label = self.label((self.setup.agent)(cx), cx);
        let starters = self.starters(cx);
        let wording = &self.setup.wording;
        let theme = cx.theme();
        Some(
            v_flex()
                .gap_3()
                .child(div().text_sm().text_color(theme.muted_foreground).child(
                    match &self.looking_at {
                        Some(topic) => {
                            fill(&wording.empty_topic, &[("agent", &label), ("topic", topic)])
                        }
                        None => fill(&wording.empty_general, &[("agent", &label)]),
                    },
                ))
                .when(!starters.is_empty(), |empty| {
                    empty.child(
                        v_flex()
                            .gap_1p5()
                            .children(starters.into_iter().map(|line| {
                                let chosen = line.clone();
                                v_flex()
                                    // By its name, which is its own among the app's commands.
                                    .id(SharedString::from(format!("starter-{}", line.name)))
                                    .debug_selector({
                                        let name = line.name.clone();
                                        move || format!("starter-{name}")
                                    })
                                    .px_3()
                                    .py_2()
                                    .gap_0p5()
                                    .rounded(theme.radius)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.group_box)
                                    .cursor_pointer()
                                    .hover(|card| card.bg(theme.accent))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(format!("/{}", line.name)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(line.description),
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.choose_slash(chosen.clone(), window, cx);
                                    }))
                            })),
                    )
                }),
        )
    }

    /// Each thing said in the conversation showing, with a run of tool calls as one.
    fn said(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(thread) = self.threads.get(&self.looking_at) else {
            return Vec::new();
        };
        let said_list = &thread.said;
        let mut said = Vec::new();
        let mut index = 0;
        while index < said_list.len() {
            // A run of tool calls is one line, opened with a click to show each.
            let run = said_list[index..]
                .iter()
                .take_while(|said| matches!(said, Said::Tool { .. }))
                .count();
            if run > 1 {
                said.push(self.tool_run(index, &said_list[index..index + run], cx));
                index += run;
                continue;
            }
            // A conversation is only ever added to, so a message's index is its number in it, and keys its element.
            let last = index + 1 == said_list.len();
            said.push(self.message(index, &said_list[index], last, cx));
            index += 1;
        }
        said
    }

    /// One thing said, the `index`th in the conversation, `last` if nothing's been said since.
    fn message(&self, index: usize, said: &Said, last: bool, cx: &Context<Self>) -> AnyElement {
        let topic = &self.looking_at;
        let theme = cx.theme();
        match said {
            Said::Tool {
                name, input, state, ..
            } => self
                .tool_line(index, name, input, *state, cx)
                .into_any_element(),
            Said::Thought(text) => self.thought(index, text, last, cx),
            Said::You(text) => self.hoverable(index, text, true, self.yours(index, text, cx), cx),
            Said::Agent(text) => {
                self.hoverable(index, text, false, self.answer(index, text, cx), cx)
            }
            Said::Failed(why) => div()
                .text_color(theme.danger)
                .child(
                    TextView::markdown(
                        SharedString::from(format!("failed {topic:?} {index}")),
                        why.clone(),
                    )
                    .selectable(true),
                )
                .into_any_element(),
        }
    }

    /// A tool call, on a line. Selectable, as everything in the conversation is, so its input can be copied.
    fn tool_line(&self, index: usize, name: &str, input: &str, state: ToolState, cx: &App) -> Div {
        let topic = &self.looking_at;
        let theme = cx.theme();
        // Its input as a person reads it, its values rather than the JSON, which the tooltip keeps.
        let label = typecase_agent::tool_label(input);
        let line = if label.is_empty() {
            name.to_string()
        } else {
            format!("{name} · {label}")
        };
        let raw = (label != input).then(|| format!("{name} {input}"));
        // Where the call has got to: running while the agent's still answering, then done or failed.
        let mark = match state {
            ToolState::Running if self.busy() => Spinner::new()
                .xsmall()
                .color(theme.muted_foreground)
                .into_any_element(),
            ToolState::Failed => Icon::new(IconName::Close)
                .xsmall()
                .text_color(theme.danger)
                .into_any_element(),
            ToolState::Done => Icon::new(IconName::Check)
                .xsmall()
                .text_color(theme.muted_foreground)
                .into_any_element(),
            ToolState::Running => div().child("›").into_any_element(),
        };
        h_flex()
            .items_start()
            .gap_1p5()
            .text_sm()
            .font_family(theme.mono_font_family.clone())
            .text_color(theme.muted_foreground)
            .child(div().flex_none().mt_0p5().child(mark))
            .child(
                div()
                    .id(SharedString::from(format!("tool-line {topic:?} {index}")))
                    .min_w_0()
                    // The call as it came, when the line says it otherwise.
                    .when_some(raw, |line, raw| {
                        line.tooltip(move |window, cx| Tooltip::new(raw.clone()).build(window, cx))
                    })
                    .child(
                        TextView::markdown(
                            SharedString::from(format!("tool {topic:?} {index}")),
                            literally(&line),
                        )
                        .selectable(true),
                    ),
            )
    }

    /// A run of `tools` called one after another from the `first`th thing said, as one line a click opens to show
    /// each.
    fn tool_run(&self, first: usize, tools: &[Said], cx: &Context<Self>) -> AnyElement {
        let topic = &self.looking_at;
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let run = tools.len();
        let open = self.tools_open.contains(&(topic.clone(), first));
        let last_name = match &tools[run - 1] {
            Said::Tool { name, .. } => name.as_str(),
            _ => "",
        };
        let summary = wording.say("%{count} tool calls", &[("count", &run.to_string())]);
        let failed = tools
            .iter()
            .filter(|said| {
                matches!(
                    said,
                    Said::Tool {
                        state: ToolState::Failed,
                        ..
                    }
                )
            })
            .count();
        let failed = (failed > 0).then(|| {
            div()
                .flex_none()
                .text_color(theme.danger)
                .child(wording.say("%{count} failed", &[("count", &failed.to_string())]))
        });
        let key = (topic.clone(), first);
        let header = h_flex()
            .id(SharedString::from(format!("agent-tools {topic:?} {first}")))
            .debug_selector(move || format!("agent-tools-{first}"))
            .gap_1()
            .text_sm()
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            .hover(|style| style.text_color(theme.foreground))
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .xsmall(),
            )
            .child(summary)
            .children(failed)
            .when(!open, |header| {
                header.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family(theme.mono_font_family.clone())
                        .child(format!("· {last_name}")),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.tools_open.remove(&key) {
                    this.tools_open.insert(key.clone());
                }
                cx.notify();
            }));
        v_flex()
            .gap_1()
            .child(header)
            .when(open, |run| {
                run.children(
                    tools
                        .iter()
                        .enumerate()
                        .filter_map(|(at, said)| match said {
                            Said::Tool {
                                name, input, state, ..
                            } => Some(self.tool_line(first + at, name, input, *state, cx).pl_4()),
                            _ => None,
                        }),
                )
            })
            .into_any_element()
    }

    /// The agent's thinking, the `index`th thing said, folded to a line which a click opens, as a run of tools is.
    /// It's still thinking if it's answering and this is the `last` thing said.
    fn thought(&self, index: usize, text: &str, last: bool, cx: &Context<Self>) -> AnyElement {
        let topic = &self.looking_at;
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let key = (topic.clone(), index);
        let open = self.tools_open.contains(&key);
        let label = if self.busy() && last {
            wording.say("Thinking…", &[])
        } else {
            wording.say("Thought", &[])
        };
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .id(SharedString::from(format!(
                        "agent-thought {topic:?} {index}"
                    )))
                    .debug_selector(move || format!("agent-thought-{index}"))
                    .gap_1()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|style| style.text_color(theme.foreground))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall(),
                    )
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.tools_open.remove(&key) {
                            this.tools_open.insert(key.clone());
                        }
                        cx.notify();
                    })),
            )
            .when(open, |thought| {
                thought.child(
                    div()
                        .pl_4()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(
                            TextView::markdown(
                                SharedString::from(format!("thought {topic:?} {index}")),
                                text.to_string(),
                            )
                            .selectable(true),
                        ),
                )
            })
            .into_any_element()
    }

    /// What you said, the `index`th thing said, on the right in a bubble, shown as written.
    fn yours(&self, index: usize, text: &str, cx: &App) -> AnyElement {
        let topic = &self.looking_at;
        let reading = relative(self.setup.line_height);
        h_flex()
            .justify_end()
            .child(
                div()
                    .max_w(relative(0.85))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(cx.theme().secondary)
                    .line_height(reading)
                    .child(
                        TextView::markdown(
                            SharedString::from(format!("you {topic:?} {index}")),
                            literally(text),
                        )
                        .line_height(reading)
                        .selectable(true),
                    ),
            )
            .into_any_element()
    }

    /// The agent's answer, the `index`th thing said, as Markdown whose tasks can be ticked and whose links open.
    fn answer(&self, index: usize, text: &str, cx: &Context<Self>) -> AnyElement {
        let panel = cx.entity().downgrade();
        let topic = self.looking_at.clone();
        let reading = relative(self.setup.line_height);
        rich(TextView::markdown(
            SharedString::from(format!("agent {topic:?} {index}")),
            text.to_string(),
        ))
        // Code sits close in its block, a panel's width being narrow, and without the language's label, whose room in
        // the corner left a blank line above the code.
        .style(
            TextViewStyle::default().code_block(
                StyleRefinement::default()
                    .px(rems(0.75))
                    .pt(rems(0.5))
                    .pb(rems(0.5)),
            ),
        )
        .code_block_actions(|_, _, _| div())
        .line_height(reading)
        .selectable(true)
        // A task's box can be ticked, which the agent hears with the next message.
        .on_task_toggle({
            let panel = panel.clone();
            move |event, _, cx| {
                let _ = panel.update(cx, |panel, cx| {
                    panel.tick(
                        &topic,
                        index,
                        event.marker_range().start,
                        event.item_range(),
                        event.checked(),
                        cx,
                    );
                });
            }
        })
        .on_link_click(move |url, _, _, cx| {
            if for_the_web(url) {
                cx.open_url(url);
            } else {
                let url = url.clone();
                let _ = panel.update(cx, |_, cx| cx.emit(AgentEvent::Link(url)));
            }
        })
        .into_any_element()
    }

    /// `message`, the `index`th thing said, with buttons that show over it while the pointer's on it: copy `text`, and
    /// if it can be sent `again`, send it again.
    fn hoverable(
        &self,
        index: usize,
        text: &str,
        again: bool,
        message: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let group = SharedString::from(format!("said-{index}"));
        let copied = text.to_string();
        let copy = Button::new(SharedString::from(format!("agent-copy-{index}")))
            .ghost()
            .xsmall()
            .icon(IconName::Copy)
            .tooltip(wording.say("Copy", &[]))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            });
        let resend = again.then(|| {
            let (panel, text) = (cx.entity().downgrade(), text.to_string());
            Button::new(SharedString::from(format!("agent-again-{index}")))
                .ghost()
                .xsmall()
                .icon(IconName::RotateCcw)
                .tooltip(wording.say("Send again", &[]))
                .on_click(move |_, _, cx| {
                    let text = text.clone();
                    let _ = panel.update(cx, |panel, cx| panel.send(text, cx));
                })
        });
        div()
            .group(group.clone())
            .debug_selector(move || format!("agent-said-{index}"))
            .relative()
            .child(message)
            .child(
                h_flex()
                    .absolute()
                    .top(rems(-0.8))
                    .right_0()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .invisible()
                    .group_hover(group, |style| style.visible())
                    .children(resend)
                    .child(copy),
            )
            .into_any_element()
    }

    /// While it answers, a line at the foot of the conversation, where the answer comes in, says what it's doing.
    fn working(&self, cx: &App) -> Option<Div> {
        let thread = self.threads.get(&self.looking_at)?;
        if !thread.busy {
            return None;
        }
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let doing = match thread.said.last() {
            Some(Said::Tool { name, .. }) => wording.say("Using %{tool}…", &[("tool", name)]),
            Some(Said::Agent(_)) => wording.say("Writing…", &[]),
            Some(Said::Thought(_)) => wording.say("Thinking…", &[]),
            _ => wording.say("Thinking…", &[]),
        };
        Some(
            h_flex()
                .gap_2()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall().color(theme.muted_foreground))
                .child(div().min_w_0().truncate().child(doing))
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .child(wording.say("⌘. stops", &[])),
                ),
        )
    }

    /// Queued while the agent answers, after the conversation and apart from it, until each is said.
    fn waiting(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(thread) = self.threads.get(&self.looking_at) else {
            return Vec::new();
        };
        let panel = cx.entity().downgrade();
        let wording = &self.setup.wording;
        let theme = cx.theme();
        let reading = relative(self.setup.line_height);
        let busy = thread.busy;
        let waiting_label = wording.say("Waiting to send", &[]);
        let take_back = wording.say("Don't send it", &[]);
        let change_it = wording.say("Change it", &[]);
        let send_now = wording.say("Send it now", &[]);
        let first_waiting = thread.waiting.front().map(|(number, _)| *number);
        thread
            .waiting
            .iter()
            .cloned()
            .map(|(number, text)| {
                let panel = panel.clone();
                v_flex()
                    .items_end()
                    .gap_1()
                    .child(
                        div()
                            .max_w(relative(0.85))
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .border_1()
                            .border_dashed()
                            .border_color(theme.border)
                            .text_color(theme.muted_foreground)
                            .line_height(reading)
                            .child(text),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(waiting_label.clone())
                            .when(!busy && first_waiting == Some(number), |row| {
                                let panel = panel.clone();
                                row.child(
                                    Button::new("agent-send-waiting")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Send)
                                        .tooltip(send_now.clone())
                                        .on_click(move |_, _, cx| {
                                            let _ = panel
                                                .update(cx, |panel, cx| panel.send_waiting(cx));
                                        }),
                                )
                            })
                            .child({
                                let panel = panel.clone();
                                Button::new(SharedString::from(format!(
                                    "agent-edit-queued-{number}"
                                )))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Pencil)
                                .tooltip(change_it.clone())
                                .on_click(
                                    move |_, window, cx| {
                                        let _ = panel.update(cx, |panel, cx| {
                                            panel.edit_queued(number, window, cx);
                                        });
                                    },
                                )
                            })
                            .child(
                                Button::new(SharedString::from(format!("agent-unqueue-{number}")))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .tooltip(take_back.clone())
                                    .on_click(move |_, _, cx| {
                                        let _ =
                                            panel.update(cx, |panel, cx| panel.unqueue(number, cx));
                                    }),
                            ),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Where you type, with the `/` menu above it while one's being typed, and the button back to the latest. Its
    /// frame is the panel's own, so having the keys tints its edge rather than ringing it in the accent, which the
    /// app's primary buttons have.
    fn composer(&self, focused: bool, cx: &Context<Self>) -> Div {
        let slash = self.slash_lines(cx);
        let slash_open = !slash.is_empty();
        let input_empty = self.input.read(cx).value().is_empty();
        let latest = self.latest(cx);
        let slash_menu = self.slash_menu(slash, cx);
        let theme = cx.theme();
        // The button back to the latest floats just above the input, over the end of the conversation.
        div()
            .relative()
            .p_2()
            .border_t_1()
            .border_color(theme.border)
            .children(latest)
            .when(slash_open, |input| input.key_context(SLASH))
            .when(!slash_open && input_empty, |input| {
                input.key_context(RECALL)
            })
            .children(slash_menu)
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(if focused {
                        theme.ring.opacity(0.45)
                    } else {
                        theme.input
                    })
                    .bg(theme.background)
                    .child(Textarea::new(&self.input).appearance(false)),
            )
    }

    /// The `/` menu, showing `slash`, if there's anything to show.
    fn slash_menu(&self, slash: Vec<SlashLine>, cx: &Context<Self>) -> Option<Div> {
        if slash.is_empty() {
            return None;
        }
        let slash_at = self.slash_at.min(slash.len() - 1);
        let theme = cx.theme();
        Some(
            v_flex()
                .mb_1()
                .py_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .children(slash.into_iter().enumerate().map(|(row, line)| {
                    let chosen = line.clone();
                    h_flex()
                        // By its name, which is its own while the menu shows.
                        .id(SharedString::from(format!("slash-{}", line.name)))
                        .px_2()
                        .py_0p5()
                        .gap_2()
                        .cursor_pointer()
                        .when(row == slash_at, |line| line.bg(theme.accent))
                        .child(
                            div()
                                .flex_none()
                                .font_semibold()
                                .child(format!("/{}", line.name)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(line.description),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_slash(chosen.clone(), window, cx);
                        }))
                })),
        )
    }

    /// Scrolled up from the end, a button goes back down to it, and follows the answer again.
    fn latest(&self, cx: &Context<Self>) -> Option<Div> {
        if self.at_bottom() {
            return None;
        }
        Some(
            div()
                .absolute()
                .bottom_full()
                .mb_2()
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    Button::new("agent-latest")
                        .small()
                        .icon(IconName::ArrowDown)
                        .label(self.setup.wording.say("Latest", &[]))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.scroll.scroll_to_bottom();
                            cx.notify();
                        })),
                ),
        )
    }

    /// The edge towards the app's view, to drag the panel wider or narrower.
    fn edge(&self, cx: &Context<Self>) -> AnyElement {
        let inner = match self.place.side {
            Side::Right => HandleEdge::Leading,
            Side::Left => HandleEdge::Trailing,
        };
        resize_handle::<Resize, Resize>("agent-edge", Axis::Horizontal)
            .inside(inner)
            .on_drag(Resize, |drag, _, _, cx| cx.new(|_| drag.clone()))
            // A double click gives it back its own width.
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.width = None;
                    cx.emit(AgentEvent::Resized(None));
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// `panel`, sliding in or out from its side if it's floating and was told to.
    fn sliding(&self, panel: Stateful<Div>, window: &Window) -> AnyElement {
        let Some((way, slides)) = self.slide else {
            return panel.into_any_element();
        };
        // How far it travels sliding: its width and a little more, so the shadow goes too.
        let travel = self
            .width
            .unwrap_or_else(|| OWN_WIDTH * f32::from(window.rem_size()))
            + 24.;
        let offset = self.offset;
        // Towards its side is out of sight.
        let away = match self.place.side {
            Side::Left => -travel,
            Side::Right => travel,
        };
        panel
            .with_animation(
                ("agent-slide", slides as usize),
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| {
                    let gone = match way {
                        Slide::In => 1. - delta,
                        Slide::Out => delta,
                    };
                    panel.left(offset.x + px(away * gone))
                },
            )
            .into_any_element()
    }
}

/// How an agent reaches the app's tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reaches {
    /// Through the app's MCP server, which it's started with.
    Mcp,
    /// By running the app's command, since it has no MCP.
    Command,
    /// Over the Agent Client Protocol, which gives it the MCP server.
    Acp,
    /// Pi and Pi in Go before they've started, when whether they have MCP isn't known yet.
    Either,
}

/// How `kind` reaches the app's tools, given whether it has MCP built in if it's a Pi or Pi in Go that has started.
pub(super) fn reaches(kind: AgentKind, builtin_mcp: Option<bool>) -> Reaches {
    match kind {
        AgentKind::Claude => Reaches::Mcp,
        AgentKind::Omp | AgentKind::Acp => Reaches::Acp,
        AgentKind::Pi | AgentKind::Pig => match builtin_mcp {
            Some(true) => Reaches::Mcp,
            Some(false) => Reaches::Command,
            None => Reaches::Either,
        },
    }
}

/// `view` drawing math and Mermaid diagrams, with the `rich-answers` feature.
#[cfg(feature = "rich-answers")]
fn rich(view: TextView) -> TextView {
    view.markdown_extensions(crate::rich::extensions())
}

/// `view` as it is: without the `rich-answers` feature, math and diagrams show as they were written.
#[cfg(not(feature = "rich-answers"))]
fn rich(view: TextView) -> TextView {
    view
}
