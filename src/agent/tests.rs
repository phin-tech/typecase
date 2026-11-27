use super::render::{Reaches, for_the_web, reaches};
use super::thread::{Said, entry, load};
use super::wording::fill;
use typecase_agent::{AgentKind, transcript};

#[test]
fn every_agent_is_told_what_the_panel_shows_after_what_the_app_says() {
    let app = super::Briefing::new("You're in Red Pen.", super::Server::new("redpen", "redpen"));
    let briefed = super::briefing::briefed(&app);
    assert!(
        briefed
            .prompt
            .starts_with("You're in Red Pen.\n\nYour answers are shown as Markdown")
    );
    assert!(briefed.prompt.contains("tick the boxes"));
    assert_eq!(briefed.server, app.server);
    let quiet = super::Briefing::new("", super::Server::new("app", "app"));
    assert!(
        super::briefing::briefed(&quiet)
            .prompt
            .starts_with("Your answers")
    );
}

#[test]
fn a_ticked_task_is_named_without_its_dash_or_box() {
    let text = "Steps:\n\n- [x] Write the tests\n  more about them\n- [ ] Ship";
    let item = text.find("- [x]").unwrap()..text.find("- [ ] Ship").unwrap();
    assert_eq!(super::briefing::task(text, item), "Write the tests");
    assert_eq!(
        super::briefing::task(text, 0..1000),
        "",
        "a range past the end names nothing"
    );
}

#[test]
fn the_agent_hears_what_was_ticked_and_unticked_before_the_message() {
    assert_eq!(super::briefing::with_ticks("Next?", &[]), "Next?");
    let ticks = [
        (3, 2, true, "Write the tests".to_string()),
        (3, 20, false, "Ship".to_string()),
        (5, 2, true, "Tag it".to_string()),
    ];
    assert_eq!(
        super::briefing::with_ticks("Next?", &ticks),
        "(Since you last heard from me, I've ticked \"Write the tests\", \"Tag it\" and unticked \"Ship\" in \
         your answers' task lists.)\n\nNext?"
    );
}

#[test]
fn each_agent_is_said_to_reach_the_tools_as_it_does() {
    assert_eq!(reaches(AgentKind::Claude, None), Reaches::Mcp);
    assert_eq!(reaches(AgentKind::Omp, None), Reaches::Acp);
    assert_eq!(reaches(AgentKind::Acp, None), Reaches::Acp);
    // A Pi's way is known once it has started, and until then it could be either.
    assert_eq!(reaches(AgentKind::Pi, None), Reaches::Either);
    assert_eq!(reaches(AgentKind::Pi, Some(true)), Reaches::Mcp);
    assert_eq!(reaches(AgentKind::Pig, Some(false)), Reaches::Command);
}

#[test]
fn the_panels_words_are_filled_in_after_they_are_translated() {
    assert_eq!(
        fill(
            "Ask %{agent} about %{topic}.",
            &[("agent", "Pi"), ("topic", "plan.md")]
        ),
        "Ask Pi about plan.md."
    );
}

#[test]
fn links_to_the_web_open_and_the_rest_go_to_the_app() {
    assert!(for_the_web("https://example.com"));
    assert!(for_the_web("mailto:sam@example.com"));
    assert!(!for_the_web("redpen:note/12"));
}

#[test]
fn a_conversation_is_read_back_as_it_was_said_and_its_session_resumed() {
    let folder = std::env::temp_dir().join(format!("typecase-panel-{}", std::process::id()));
    let file = transcript::file(&folder, Some("acme/api#12"));
    let said = [
        Said::You("What changed?".into()),
        Said::Tool {
            id: String::new(),
            name: "diff".into(),
            input: String::new(),
            state: super::thread::ToolState::Done,
        },
        Said::Agent("The pool.".into()),
    ];
    transcript::append(
        &file,
        &[transcript::Entry::Session {
            agent: AgentKind::Pi,
            id: "s1".into(),
        }],
    )
    .unwrap();
    transcript::append(&file, &said.iter().filter_map(entry).collect::<Vec<_>>()).unwrap();
    let thread = load(Some(file));
    assert_eq!(thread.said, said);
    assert_eq!(thread.saved, 3);
    let (agent, session) = thread.session.unwrap();
    assert_eq!(agent, AgentKind::Pi);
    assert!(session.begun, "resumed, not begun again");
    std::fs::remove_dir_all(folder).unwrap();
}

/// A panel for Claude Code, in a window, with what it says.
fn claude_panel(
    cx: &mut gpui_kit::TestAppContext,
) -> (
    gpui_kit::Entity<super::AgentPanel>,
    std::rc::Rc<std::cell::RefCell<Vec<super::AgentEvent>>>,
    &mut gpui_kit::VisualTestContext,
) {
    panel_for(AgentKind::Claude, cx)
}

/// What a panel for `kind` is set up with in a test: no conversations kept, and Claude Code's model chosen.
fn setup(kind: AgentKind) -> super::AgentSetup {
    let folder = std::env::temp_dir().join(format!("typecase-panel-menus-{}", std::process::id()));
    super::AgentSetup::new(
        super::Briefing::new("", super::Server::new("app", "app")),
        folder,
        move |_| kind,
        super::Wording::english("Ask", "All", "Ask %{agent}.", "Ask %{agent}.", "Answering"),
    )
    .chosen(|_, _| super::Chosen::new(Some("sonnet".into()), None))
    .commands(|_| {
        vec![
            super::SlashCommand::new("summarize", "Summarize it"),
            super::SlashCommand::new("save", "Keep it as a view"),
        ]
    })
}

/// A panel for `kind`, in a window, with what it says.
fn panel_for(
    kind: AgentKind,
    cx: &mut gpui_kit::TestAppContext,
) -> (
    gpui_kit::Entity<super::AgentPanel>,
    std::rc::Rc<std::cell::RefCell<Vec<super::AgentEvent>>>,
    &mut gpui_kit::VisualTestContext,
) {
    use gpui_kit::AppContext as _;
    use std::rc::Rc;
    cx.update(gpui_kit::init);
    let said = Rc::new(std::cell::RefCell::new(vec![]));
    let heard = said.clone();
    let kept = Rc::new(std::cell::RefCell::new(None));
    let keep = kept.clone();
    let (_, cx) = cx.add_window_view(
        move |window, cx: &mut gpui_kit::Context<gpui_kit::base::Root>| {
            let setup = setup(kind);
            let panel = cx.new(|cx| super::AgentPanel::new(setup, window, cx));
            cx.subscribe(&panel, move |_, _, event: &super::AgentEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
            *keep.borrow_mut() = Some(panel.clone());
            gpui_kit::base::Root::new(panel, window, cx)
        },
    );
    let panel = kept.borrow_mut().take().unwrap();
    cx.run_until_parked();
    (panel, said, cx)
}

/// The names the `/` menu offers now.
fn slash_names(
    panel: &gpui_kit::Entity<super::AgentPanel>,
    cx: &mut gpui_kit::VisualTestContext,
) -> Vec<String> {
    panel.read_with(cx, |panel, cx| {
        panel
            .slash_lines(cx)
            .into_iter()
            .map(|line| line.name)
            .collect()
    })
}

#[gpui_kit::test]
fn slash_offers_the_apps_commands_then_the_panels_and_return_tells_the_app(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::AgentEvent;
    let (panel, said, cx) = claude_panel(cx);
    cx.update(|window, cx| {
        let input = panel.read(cx).input.clone();
        gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
    });
    cx.simulate_input("/s");
    assert_eq!(slash_names(&panel, cx), ["summarize", "save", "stop"]);
    cx.simulate_keystrokes("down enter");
    assert_eq!(*said.borrow(), [AgentEvent::Slash("save".into())]);
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.input.read(cx).value().as_ref(),
            "",
            "nothing was sent"
        );
        assert!(panel.threads.values().all(|thread| thread.said.is_empty()));
    });
    // A space means the name is written, so the menu goes and Return sends as ever.
    cx.simulate_input("/summarize now");
    assert!(slash_names(&panel, cx).is_empty());
}

#[gpui_kit::test]
fn an_agents_command_is_written_in_for_the_rest_and_escape_closes_the_menu(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, _| {
        let topic = panel.looking_at.clone();
        panel.thread(&topic).commands =
            vec![super::AgentCommand::new("review", "Review the changes").hint("what to look at")];
    });
    cx.update(|window, cx| {
        let input = panel.read(cx).input.clone();
        gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
    });
    cx.simulate_input("/re");
    assert_eq!(slash_names(&panel, cx), ["review"]);
    cx.simulate_keystrokes("tab");
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.input.read(cx).value().as_ref(), "/review ");
    });
    cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel
                .input
                .update(cx, |input, cx| input.set_value("", window, cx));
        });
    });
    cx.simulate_input("/n");
    assert_eq!(slash_names(&panel, cx), ["new"]);
    cx.simulate_keystrokes("escape");
    assert!(
        slash_names(&panel, cx).is_empty(),
        "closed until it changes"
    );
    cx.simulate_input("e");
    assert_eq!(slash_names(&panel, cx), ["new"]);
}

#[gpui_kit::test]
fn a_message_sent_while_the_agent_answers_waits_apart_and_can_be_taken_back(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::thread::Said;
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, _| {
        let topic = panel.looking_at.clone();
        let thread = panel.thread(&topic);
        thread.said = vec![
            Said::You("First".into()),
            Said::Agent("Half an answ".into()),
        ];
        thread.busy = true;
    });
    cx.update(|window, cx| {
        let input = panel.read(cx).input.clone();
        gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
    });
    for message in ["Second", "Third"] {
        cx.simulate_input(message);
        cx.simulate_keystrokes("enter");
    }
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.input.read(cx).value().as_ref(),
            "",
            "taken from the box"
        );
        let thread = &panel.threads[&panel.looking_at];
        assert_eq!(thread.said.len(), 2, "the answer isn't split");
        let waiting: Vec<&str> = thread
            .waiting
            .iter()
            .map(|(_, text)| text.as_str())
            .collect();
        assert_eq!(waiting, ["Second", "Third"]);
    });

    let second = panel.read_with(cx, |panel, _| panel.threads[&panel.looking_at].waiting[0].0);
    panel.update(cx, |panel, cx| panel.unqueue(second, cx));
    panel.update(cx, |panel, cx| panel.stop(cx));
    panel.read_with(cx, |panel, _| {
        let thread = &panel.threads[&panel.looking_at];
        assert!(thread.waiting.is_empty());
        assert!(
            matches!(thread.said.last(), Some(Said::You(text)) if text == "Third"),
            "what was still waiting is shown, to say again"
        );
        assert!(
            !thread
                .said
                .iter()
                .any(|said| matches!(said, Said::You(text) if text == "Second")),
            "taken back"
        );
    });
}

#[gpui_kit::test]
fn a_conversations_agent_is_given_its_folder_to_read_and_started_again_when_it_changes(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::AppContext as _;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt as _;
    use std::rc::Rc;
    let root = std::env::temp_dir().join(format!("typecase-panel-reads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (one, two) = (root.join("one"), root.join("two"));
    for folder in [&one, &two] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let (one, two) = (one.canonicalize().unwrap(), two.canonicalize().unwrap());
    // A Claude Code that writes down how it was started, then listens.
    let record = root.join("started");
    let fake = root.join("fake-claude");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\ncat > /dev/null\n",
            record.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let starts = || {
        std::fs::read_to_string(&record)
            .map(|text| text.lines().map(str::to_string).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    // The agent writes as it starts, on a process of its own.
    let wait_for = |count: usize| {
        for _ in 0..100 {
            if starts().len() >= count {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        starts()
    };

    cx.update(gpui_kit::init);
    let reads = Rc::new(RefCell::new(one.clone()));
    let current = reads.clone();
    let mut setup = setup(AgentKind::Claude)
        .command("claude", &fake)
        .reads(move |_, _| Some(current.borrow().clone()));
    setup.folder = root.join("agent");
    let kept = Rc::new(RefCell::new(None));
    let keep = kept.clone();
    let (_, cx) = cx.add_window_view(
        move |window, cx: &mut gpui_kit::Context<gpui_kit::base::Root>| {
            let panel = cx.new(|cx| super::AgentPanel::new(setup, window, cx));
            *keep.borrow_mut() = Some(panel.clone());
            gpui_kit::base::Root::new(panel, window, cx)
        },
    );
    let panel = kept.borrow_mut().take().unwrap();
    let started = |cx: &mut gpui_kit::VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            panel.threads[&panel.looking_at]
                .running
                .as_ref()
                .map(|running| running.start)
        })
    };
    let send = |text: &str, cx: &mut gpui_kit::VisualTestContext| {
        panel.update(cx, |panel, cx| {
            let topic = panel.looking_at.clone();
            panel.thread(&topic).busy = false;
            panel.send(text.into(), cx);
        });
    };

    send("Hi", cx);
    let first = wait_for(1);
    assert!(
        first[0].contains(&format!(
            "--add-dir {} --tools Read,Grep,Glob",
            one.display()
        )),
        "{first:?}"
    );
    let running = started(cx);
    send("And now?", cx);
    assert_eq!(started(cx), running, "the same folder keeps the same agent");

    *reads.borrow_mut() = two.clone();
    send("And the new head?", cx);
    let both = wait_for(2);
    assert!(
        both[1].contains(&format!("--add-dir {}", two.display())),
        "{both:?}"
    );
    assert!(both[1].contains("--resume"), "going on with its session");
    for folder in [&one, &two] {
        assert!(
            std::fs::read_dir(folder).unwrap().next().is_none(),
            "nothing is written in {}",
            folder.display()
        );
    }
    drop(panel);
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui_kit::test]
fn a_click_ticks_a_task_in_an_answer_and_ticking_it_back_leaves_nothing_to_tell(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{Modifiers, point, px};
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        let topic = panel.looking_at.clone();
        panel.thread(&topic).said = vec![
            Said::You("Plan?".into()),
            Said::Thought("Two steps.".into()),
            Said::Agent("- [ ] Write the tests\n- [ ] Ship".into()),
        ];
        cx.notify();
    });
    cx.run_until_parked();
    let answer = cx.debug_bounds("agent-said-2").expect("the answer");
    // Each box is at the start of its line.
    let first = point(answer.left() + px(6.), answer.top() + px(8.));
    let second = point(first.x, first.y + answer.size.height / 2.);
    let state = |cx: &mut gpui_kit::VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            let thread = &panel.threads[&panel.looking_at];
            let Said::Agent(text) = &thread.said[2] else {
                unreachable!()
            };
            let ticks: Vec<(bool, String)> = thread
                .ticks
                .iter()
                .map(|tick| (tick.2, tick.3.clone()))
                .collect();
            (text.clone(), ticks)
        })
    };
    for at in [first, second] {
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }
    assert_eq!(
        state(cx),
        (
            "- [x] Write the tests\n- [x] Ship".to_string(),
            vec![(true, "Write the tests".into()), (true, "Ship".into())]
        )
    );
    cx.simulate_click(first, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(
        state(cx),
        (
            "- [ ] Write the tests\n- [x] Ship".to_string(),
            vec![(true, "Ship".into())]
        ),
        "ticked and unticked again is as it was"
    );
}

#[test]
fn an_answer_is_read_back_as_it_was_ticked() {
    let folder = std::env::temp_dir().join(format!("typecase-panel-ticks-{}", std::process::id()));
    let file = transcript::file(&folder, Some("plan"));
    transcript::append(
        &file,
        &[
            transcript::Entry::You("Plan?".into()),
            transcript::Entry::Agent("- [ ] Write the tests".into()),
            transcript::Entry::Ticked {
                answer: 0,
                at: 2,
                checked: true,
            },
        ],
    )
    .unwrap();
    let thread = load(Some(file));
    assert_eq!(
        thread.said,
        [
            Said::You("Plan?".into()),
            Said::Agent("- [x] Write the tests".into())
        ]
    );
    assert_eq!(thread.saved, 2, "the tick isn't a message to keep again");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn what_you_said_is_shown_as_written_not_as_markdown() {
    assert_eq!(super::wording::literally("*not* bold"), "\\*not\\* bold");
    assert_eq!(super::wording::literally("one\ntwo"), "one  \ntwo");
    assert_eq!(super::wording::literally("a_b `c`"), "a\\_b \\`c\\`");
}

#[test]
fn what_was_queued_is_still_waiting_after_a_quit() {
    let folder = std::env::temp_dir().join(format!("typecase-panel-queue-{}", std::process::id()));
    let file = transcript::file(&folder, Some("acme/api#3"));
    transcript::write_queue(&file, &["Then the tests".into(), "And the docs".into()]).unwrap();
    let thread = load(Some(file));
    let waiting: Vec<&str> = thread
        .waiting
        .iter()
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(waiting, ["Then the tests", "And the docs"]);
    assert_eq!(
        thread.queued, 2,
        "a message queued next is numbered after them"
    );
    assert!(!thread.busy, "and nothing's said until it's asked for");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_agents_thinking_is_shown_but_not_kept() {
    assert_eq!(entry(&Said::Thought("Hmm.".into())), None);
    assert!(entry(&Said::Agent("Done.".into())).is_some());
}

#[gpui_kit::test]
fn the_agents_thinking_is_one_line_that_a_click_opens(cx: &mut gpui_kit::TestAppContext) {
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        let topic = panel.looking_at.clone();
        panel.thread(&topic).said = vec![
            Said::You("Look".into()),
            Said::Thought("First the diff, then the tests.".into()),
            Said::Agent("Done.".into()),
        ];
        cx.notify();
    });
    cx.run_until_parked();
    let line = cx.debug_bounds("agent-thought-1").expect("its line");
    cx.simulate_click(line.center(), gpui_kit::Modifiers::default());
    assert!(panel.read_with(cx, |panel, _| {
        panel.tools_open.contains(&(panel.looking_at.clone(), 1))
    }));
}

#[gpui_kit::test]
fn up_in_an_empty_box_brings_back_what_you_last_said_and_a_queued_message_can_be_changed(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, _| {
        let topic = panel.looking_at.clone();
        let thread = panel.thread(&topic);
        thread.said = vec![
            Said::You("First".into()),
            Said::Agent("One".into()),
            Said::You("Second".into()),
            Said::Agent("Two".into()),
        ];
        thread.busy = true;
    });
    cx.update(|window, cx| {
        let input = panel.read(cx).input.clone();
        gpui_kit::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
    });
    cx.simulate_keystrokes("up");
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.input.read(cx).value().as_ref(), "Second");
    });

    cx.simulate_keystrokes("enter");
    let queued = panel.read_with(cx, |panel, _| panel.threads[&panel.looking_at].waiting[0].0);
    cx.update(|window, cx| {
        panel.update(cx, |panel, cx| panel.edit_queued(queued, window, cx));
    });
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.input.read(cx).value().as_ref(), "Second");
        assert!(panel.threads[&panel.looking_at].waiting.is_empty());
    });
}

#[gpui_kit::test]
fn an_answer_can_be_selected_and_copied(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        let topic = panel.looking_at.clone();
        panel.thread(&topic).said = vec![
            Said::You("Look".into()),
            Said::Agent("The pool moves onto tokio.".into()),
        ];
        // Still answering, so the spinner draws the panel again each frame meanwhile.
        panel.thread(&topic).busy = true;
        cx.notify();
    });
    cx.run_until_parked();
    let said = cx.debug_bounds("agent-said-1").expect("the answer");
    let (from, to) = (
        point(said.left() + px(2.), said.center().y),
        point(said.right() - px(2.), said.center().y),
    );
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert!(
        copied.as_deref().is_some_and(|text| text.contains("pool")),
        "copied {copied:?}"
    );
}

#[gpui_kit::test]
fn another_app_found_is_asked_about_until_its_answered(cx: &mut gpui_kit::TestAppContext) {
    use super::AgentEvent;
    use typecase_agent::Server;
    use typecase_agent::discovery::{Announced, Answer};
    let (panel, said, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        panel.setup.found = Some(std::rc::Rc::new(|_| {
            vec![
                Announced::new("corkboard", "Corkboard", &Server::new("x", "/bin/sh")),
                Announced::new("microfiche", "Microfiche", &Server::new("x", "/bin/sh")),
            ]
        }));
        cx.notify();
    });
    cx.run_until_parked();
    let click = |name: &'static str, cx: &mut gpui_kit::VisualTestContext| {
        let bounds = cx.debug_bounds(name).expect(name);
        cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        cx.run_until_parked();
    };
    click("found-not-now", cx);
    assert_eq!(
        *said.borrow(),
        [AgentEvent::Found {
            id: "corkboard".into(),
            answer: Answer::NotNow
        }]
    );
    // The next is asked about now, and Corkboard not again while the app runs.
    click("found-allow", cx);
    assert_eq!(
        said.borrow().last(),
        Some(&AgentEvent::Found {
            id: "microfiche".into(),
            answer: Answer::Allow
        })
    );
}

#[gpui_kit::test]
fn a_run_of_tool_calls_is_one_line_that_a_click_opens_and_closes(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::thread::Said;
    let (panel, _, cx) = claude_panel(cx);
    let tool = |name: &str| Said::Tool {
        id: String::new(),
        name: name.into(),
        input: String::new(),
        state: super::thread::ToolState::Done,
    };
    panel.update(cx, |panel, cx| {
        let topic = panel.looking_at.clone();
        panel.thread(&topic).said = vec![
            Said::You("Look".into()),
            tool("Read"),
            Said::Agent("Then".into()),
            tool("Read"),
            tool("Grep"),
            tool("Read"),
        ];
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("agent-tools-1").is_none(),
        "one call is shown as it is"
    );
    let header = cx.debug_bounds("agent-tools-3").expect("the run of three");
    let open = |panel: &gpui_kit::Entity<super::AgentPanel>,
                cx: &mut gpui_kit::VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            panel.tools_open.contains(&(panel.looking_at.clone(), 3))
        })
    };
    assert!(!open(&panel, cx));
    cx.simulate_click(header.center(), gpui_kit::Modifiers::default());
    assert!(open(&panel, cx));
    cx.simulate_click(header.center(), gpui_kit::Modifiers::default());
    assert!(!open(&panel, cx));
}

#[gpui_kit::test]
fn a_docked_panel_goes_at_once_and_a_floating_one_once_it_has_slid_out(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::{AgentEvent, Place, SLIDE, Side};
    let (panel, said, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| panel.slide_out(cx));
    assert_eq!(*said.borrow(), [AgentEvent::SlidOut], "docked");
    said.borrow_mut().clear();

    let floating = Place::new(Side::Left, true);
    panel.update(cx, |panel, cx| {
        panel.set_place(floating, cx);
        panel.slide_in(cx);
        panel.slide_out(cx);
    });
    cx.run_until_parked();
    assert!(said.borrow().is_empty(), "still sliding");
    cx.executor().advance_clock(SLIDE);
    cx.run_until_parked();
    assert_eq!(*said.borrow(), [AgentEvent::SlidOut]);
    assert_eq!(panel.read_with(cx, |panel, _| panel.place()), floating);
}

#[gpui_kit::test]
fn sliding_back_in_keeps_a_floating_panel_that_was_sliding_out(cx: &mut gpui_kit::TestAppContext) {
    use super::{Place, SLIDE, Side};
    let (panel, said, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        panel.set_place(Place::new(Side::Right, true), cx);
        panel.slide_out(cx);
        panel.slide_in(cx);
    });
    cx.executor().advance_clock(SLIDE * 2);
    cx.run_until_parked();
    assert!(said.borrow().is_empty());
}

/// The app's view, which scrolls, with a floating panel over its right side.
struct UnderPanel {
    scroll: gpui_kit::ScrollHandle,
    panel: gpui_kit::Entity<super::AgentPanel>,
}

impl gpui_kit::Render for UnderPanel {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{
            InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
            Styled as _, div, px,
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("under")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(div().h(px(4000.))),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .child(self.panel.clone()),
            )
    }
}

#[gpui_kit::test]
fn a_scroll_over_a_floating_panel_leaves_the_view_under_it_where_it_was(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{AppContext as _, Modifiers, ScrollDelta, ScrollEvent, point, px, size};
    cx.update(gpui_kit::init);
    let kept = std::rc::Rc::new(std::cell::RefCell::new(None));
    let keep = kept.clone();
    let (_, cx) = cx.add_window_view(
        move |window, cx: &mut gpui_kit::Context<gpui_kit::base::Root>| {
            let setup = setup(AgentKind::Claude).place(super::Place::new(super::Side::Right, true));
            let panel = cx.new(|cx| super::AgentPanel::new(setup, window, cx));
            let view = cx.new(|_| UnderPanel {
                scroll: gpui_kit::ScrollHandle::new(),
                panel,
            });
            *keep.borrow_mut() = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        },
    );
    let view = kept.borrow_mut().take().unwrap();
    cx.simulate_window_resize(cx.windows()[0], size(px(1000.), px(600.)));
    cx.run_until_parked();
    let under =
        |cx: &mut gpui_kit::VisualTestContext| view.read_with(cx, |view, _| view.scroll.offset().y);
    let scroll_at = |x: f32, cx: &mut gpui_kit::VisualTestContext| {
        let at = point(px(x), px(300.));
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(-200.))),
            ..ScrollEvent::default()
        });
        cx.run_until_parked();
    };
    scroll_at(980., cx);
    assert_eq!(under(cx), px(0.), "the scroll over the panel stayed in it");
    scroll_at(100., cx);
    assert!(under(cx) < px(0.), "beside it, the view scrolls");
}

#[gpui_kit::test]
fn the_general_conversation_is_switched_to_and_back_whatever_the_app_shows(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        panel.look_at(Some("plan.md".into()), cx);
        panel.switch_general(cx);
        panel.look_at(Some("notes.md".into()), cx);
    });
    panel.read_with(cx, |panel, _| {
        assert!(panel.on_general());
        assert_eq!(panel.looking_at, None, "stays general as the app moves on");
    });
    panel.update(cx, |panel, cx| panel.switch_general(cx));
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.looking_at.as_deref(), Some("notes.md"));
    });
}

#[gpui_kit::test]
fn an_app_can_hide_the_switch_or_draw_its_own(cx: &mut gpui_kit::TestAppContext) {
    use super::{GeneralSwitch, Switching};
    use gpui_kit::{IntoElement as _, div};
    use std::cell::RefCell;
    use std::rc::Rc;
    let (panel, _, cx) = claude_panel(cx);
    let seen: Rc<RefCell<Vec<Switching>>> = Rc::default();
    let saw = seen.clone();
    panel.update(cx, |panel, cx| {
        panel.look_at(Some("plan.md".into()), cx);
        panel.set_general_switch(
            GeneralSwitch::Custom(Rc::new(move |switching, _, _| {
                saw.borrow_mut().push(switching.clone());
                div().into_any_element()
            })),
            cx,
        );
    });
    cx.run_until_parked();
    let last = seen.borrow().last().cloned().expect("drawn");
    assert_eq!(
        last,
        Switching {
            general: false,
            topic: "plan.md".into(),
            general_name: "All".into()
        }
    );

    seen.borrow_mut().clear();
    panel.update(cx, |panel, cx| {
        panel.set_general_switch(GeneralSwitch::Hidden, cx);
    });
    cx.run_until_parked();
    assert!(seen.borrow().is_empty(), "hidden draws nothing");
}

#[gpui_kit::test]
fn an_agent_chosen_from_the_header_is_said_for_the_app_to_keep(cx: &mut gpui_kit::TestAppContext) {
    use super::{AgentEvent, AgentKind};
    let (panel, said, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| panel.offer_agents(true, cx));
    cx.run_until_parked();
    // The menu's item says this when clicked.
    panel.update(cx, |_, cx| cx.emit(AgentEvent::ChoseAgent(AgentKind::Pi)));
    assert_eq!(*said.borrow(), [AgentEvent::ChoseAgent(AgentKind::Pi)]);
    let label = panel.read_with(cx, |panel, cx| panel.label(AgentKind::Acp, cx));
    assert_eq!(label, "ACP agent", "by its kind while the app names none");
}

#[gpui_kit::test]
fn a_choice_before_an_acp_agent_starts_is_shown_and_kept_for_its_start(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::{AgentKind, Setting, SettingKind};
    use typecase_agent::Choice;
    let (panel, _, cx) = panel_for(AgentKind::Omp, cx);
    let choice = |value: &str| Choice::new(value, value);
    let model = Setting::new(
        "model",
        "Model",
        SettingKind::Model,
        vec![choice("a/one"), choice("b/two")],
    )
    .current("a/one");
    panel.update(cx, |panel, cx| {
        let key = panel.agent_key(AgentKind::Omp, cx);
        panel.asking.clear();
        panel.offered.insert(key, vec![model.clone()]);
        panel.look_at(Some("plan.md".into()), cx);
        panel.choose(&model, Some("b/two".into()), cx);
    });
    panel.read_with(cx, |panel, cx| {
        let shown = panel.settings(AgentKind::Omp, cx);
        assert_eq!(
            shown[0].current.as_deref(),
            Some("b/two"),
            "before it starts"
        );
        let thread = &panel.threads[&Some("plan.md".to_string())];
        assert_eq!(thread.pending, [("model".to_string(), "b/two".to_string())]);
    });
}

#[gpui_kit::test]
fn the_header_has_a_picker_for_each_setting_offered_once_told_the_agent_changed(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::{AgentKind, Setting, SettingKind};
    use typecase_agent::Choice;
    let (panel, _, cx) = panel_for(AgentKind::Omp, cx);
    let pickers = |panel: &gpui_kit::Entity<super::AgentPanel>,
                   cx: &mut gpui_kit::VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            let mut ids: Vec<String> = panel.pickers.keys().cloned().collect();
            ids.sort();
            ids
        })
    };
    assert!(pickers(&panel, cx).is_empty(), "it offers nothing yet");

    let model = Setting::new(
        "model",
        "Model",
        SettingKind::Model,
        vec![Choice::new("a/one", "a/one")],
    );
    panel.update(cx, |panel, cx| {
        let key = panel.agent_key(AgentKind::Omp, cx);
        panel.offered.insert(key, vec![model]);
        panel.agent_changed(cx);
    });
    cx.run_until_parked();
    assert_eq!(pickers(&panel, cx), ["model"]);

    panel.update(cx, |panel, cx| {
        panel.offered.clear();
        panel.agent_changed(cx);
    });
    cx.run_until_parked();
    assert!(pickers(&panel, cx).is_empty(), "dropped with the offer");
}

#[gpui_kit::test]
fn an_acp_agents_mode_has_a_picker_and_a_mode_chosen_is_kept_for_the_next_conversation(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::{AgentEvent, AgentKind, Setting, SettingKind};
    use typecase_agent::Choice;
    let (panel, said, cx) = panel_for(AgentKind::Omp, cx);
    let mode = Setting::new(
        "mode",
        "Mode",
        SettingKind::Mode,
        vec![
            Choice::new("default", "Default"),
            Choice::new("agent", "Agent"),
        ],
    )
    .current("default");
    panel.update(cx, |panel, cx| {
        let key = panel.agent_key(AgentKind::Omp, cx);
        panel.asking.clear();
        panel.offered.insert(key, vec![mode.clone()]);
        panel.agent_changed(cx);
    });
    cx.run_until_parked();
    panel.read_with(cx, |panel, _| {
        assert!(panel.pickers.contains_key("mode"), "the header has one");
    });
    said.borrow_mut().clear();
    panel.update(cx, |panel, cx| {
        panel.choose(&mode, Some("agent".into()), cx);
    });
    let said = said.borrow();
    let [AgentEvent::Chose { agent, chosen }] = &said[..] else {
        panic!("the choice is said, to be kept: {said:?}");
    };
    assert_eq!(*agent, AgentKind::Omp);
    assert_eq!(chosen.mode.as_deref(), Some("agent"));
}

#[gpui_kit::test]
fn claude_codes_model_and_effort_are_offered_and_a_choice_kept_for_its_next_start(
    cx: &mut gpui_kit::TestAppContext,
) {
    use super::{AgentEvent, AgentKind, Chosen, SettingKind};
    let (panel, said, cx) = claude_panel(cx);
    let settings = panel.read_with(cx, |panel, cx| panel.settings(AgentKind::Claude, cx));
    let model = settings
        .iter()
        .find(|setting| setting.kind == SettingKind::Model)
        .unwrap()
        .clone();
    assert_eq!(
        model.current.as_deref(),
        Some("sonnet"),
        "as the app kept it"
    );
    panel.update(cx, |panel, cx| {
        panel.choose(&model, Some("opus".into()), cx);
    });
    assert_eq!(
        *said.borrow(),
        [AgentEvent::Chose {
            agent: AgentKind::Claude,
            chosen: Chosen::new(Some("opus".into()), None)
        }]
    );
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.chosen_for(AgentKind::Claude, cx).model.as_deref(),
            Some("opus")
        );
        assert!(panel.threads[&None].stale, "started again with it");
    });
    let effort = settings
        .iter()
        .find(|setting| setting.kind == SettingKind::Effort)
        .unwrap()
        .clone();
    panel.update(cx, |panel, cx| {
        panel.choose(&effort, Some("high".into()), cx);
    });
    panel.update(cx, |panel, cx| panel.choose(&model, None, cx));
    assert_eq!(
        said.borrow().last(),
        Some(&AgentEvent::Chose {
            agent: AgentKind::Claude,
            chosen: Chosen::new(None, Some("high".into()))
        }),
        "back to its own model, keeping the effort"
    );
}

#[test]
fn a_docked_panel_has_its_edge_unless_the_app_frames_it() {
    use super::{Place, Side};
    assert!(Place::default().has_edge);
    assert!(Place::new(Side::Left, false).has_edge);
    assert!(!Place::new(Side::Right, false).edge(false).has_edge);
}

#[gpui_kit::test]
fn the_panel_says_it_has_the_keys_while_its_input_does(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::Focusable as _;
    let (panel, _, cx) = claude_panel(cx);
    let has = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| panel.read(cx).has_focus(window, cx))
    };
    let elsewhere = cx.update(|_, cx| cx.focus_handle());
    cx.update(|window, cx| elsewhere.focus(window, cx));
    assert!(!has(cx));
    cx.update(|window, cx| {
        let input = panel.read(cx).input.read(cx).focus_handle(cx);
        input.focus(window, cx);
    });
    assert!(has(cx));
}

#[gpui_kit::test]
fn an_empty_conversation_offers_the_apps_commands_to_start_with(cx: &mut gpui_kit::TestAppContext) {
    use super::AgentEvent;
    let (_panel, said, cx) = claude_panel(cx);
    cx.run_until_parked();
    let card = cx
        .debug_bounds("starter-summarize")
        .expect("a card for the app's first command");
    assert!(cx.debug_bounds("starter-save").is_some());
    cx.simulate_click(card.center(), gpui_kit::Modifiers::default());
    assert!(
        said.borrow()
            .contains(&AgentEvent::Slash("summarize".into()))
    );
}

#[gpui_kit::test]
fn the_headers_button_floats_or_docks_the_panel_and_tells_the_app(
    cx: &mut gpui_kit::TestAppContext,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    let (panel, _, cx) = claude_panel(cx);
    let kept: Rc<RefCell<Vec<bool>>> = Rc::default();
    let keep = kept.clone();
    panel.update(cx, |panel, cx| {
        panel.setup.on_place = Some(Rc::new(move |place: super::Place, _, _| {
            keep.borrow_mut().push(place.floating);
        }));
        cx.notify();
    });
    cx.update(|window, cx| panel.update(cx, |panel, cx| panel.toggle_floating(window, cx)));
    cx.update(|window, cx| panel.update(cx, |panel, cx| panel.toggle_floating(window, cx)));
    assert_eq!(*kept.borrow(), [true, false]);
    assert!(!panel.read_with(cx, |panel, _| panel.place().floating));
}

#[gpui_kit::test]
fn a_floating_panel_is_dragged_by_its_header_and_put_back(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::{point, px};
    let (panel, _, cx) = claude_panel(cx);
    panel.update(cx, |panel, cx| {
        panel.set_place(super::Place::new(super::Side::Right, true), cx);
        panel.dragged_from = Some(point(px(100.), px(100.)));
        panel.drag_by_header(point(px(80.), px(130.)), cx);
        panel.drag_by_header(point(px(70.), px(140.)), cx);
    });
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.offset),
        point(px(-30.), px(40.))
    );
    panel.update(cx, |panel, cx| panel.put_back(cx));
    assert_eq!(
        panel.read_with(cx, |panel, _| panel.offset),
        gpui_kit::Point::default()
    );
}
