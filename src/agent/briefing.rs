//! What every agent is told beside the app's briefing, and what it hears of the tasks ticked in its answers.

use super::*;

/// What the panel shows of an answer, told to every agent after what the app says, since it's the panel, not the app,
/// that decides it.
const SHOWN: &str = "Your answers are shown as Markdown in a narrow panel beside the app. Tables, code blocks, \
    footnotes and images show as they do on GitHub; keep tables and lines of code narrow, as the panel is. The person \
    can tick the boxes of a task list (`- [ ]`), and their next message says what they ticked, so give steps they'll \
    work through as one.";

/// What the panel does with math and diagrams, with the `rich-answers` feature.
#[cfg(feature = "rich-answers")]
const DRAWN: &str = "Math is typeset: `$…$` in a line, `$$…$$` on lines of its own. A code block in `mermaid` is \
    shown as its diagram.";

/// What the panel does with math and diagrams, without the `rich-answers` feature.
#[cfg(not(feature = "rich-answers"))]
const DRAWN: &str = "Math and diagrams show as they're written, not typeset or drawn, so put a formula in words or \
    plain text, and draw a diagram in text in a code block, rather than in `$…$` or Mermaid.";

/// `briefing` with what the panel shows after what the app says.
pub(super) fn briefed(briefing: &Briefing) -> Briefing {
    let mut briefed = briefing.clone();
    let shown = format!("{SHOWN} {DRAWN}");
    briefed.prompt = if briefing.prompt.is_empty() {
        shown
    } else {
        format!("{}\n\n{shown}", briefing.prompt)
    };
    briefed
}

/// The task a list item says, on one line, without its dash and box: `- [x] Write tests` says `Write tests`.
pub(super) fn task(text: &str, item: std::ops::Range<usize>) -> String {
    let line = text
        .get(item)
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or_default();
    line.find(']')
        .map_or(line, |close| &line[close + 1..])
        .trim()
        .to_string()
}

/// `message`, after what was ticked and unticked in the agent's answers since it last heard from the person, if
/// anything was.
pub(super) fn with_ticks(message: &str, ticks: &[Tick]) -> String {
    let tasks = |checked: bool| {
        ticks
            .iter()
            .filter(|tick| tick.2 == checked)
            .map(|tick| format!("\"{}\"", tick.3))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let done: Vec<String> = [(true, "ticked"), (false, "unticked")]
        .into_iter()
        .filter_map(|(checked, did)| {
            let tasks = tasks(checked);
            (!tasks.is_empty()).then(|| format!("{did} {tasks}"))
        })
        .collect();
    if done.is_empty() {
        return message.to_string();
    }
    format!(
        "(Since you last heard from me, I've {} in your answers' task lists.)\n\n{message}",
        done.join(" and ")
    )
}
