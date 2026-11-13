//! A terminal on libghostty-vt, and a scripted one that shows how a command line is used: a command typed a key at a
//! time, what it prints, a pause, the next, as a tool's documentation would show it.
//!
//! The terminal is gpui-cn's, vendored for gpui-kit 0.9 (`vendor/gpui-cn-terminal`), and everything of it is here:
//! [`TerminalState`] and the [`Terminal`] element, a local shell with [`TerminalState::local`], a stream the app
//! feeds with [`StreamSource`]. [`ScriptedTerminal`] plays a [`Script`] into one, with a Replay button and one to copy
//! its commands. With reduced motion on, it shows the end at once.
//!
//! Behind the `terminal` feature. Building it needs Zig 0.17 on the `PATH`, and the first build fetches Ghostty's
//! source.

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::{IconName, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub use gpui_cn_terminal::shell;
pub use gpui_cn_terminal::terminal::*;

/// How long between keys while a command's typed.
pub const TYPING: Duration = Duration::from_millis(45);
/// How long a typed command waits before Return.
pub const BEFORE_RETURN: Duration = Duration::from_millis(400);
/// How long the prompt waits before the next command's typed.
pub const AT_PROMPT: Duration = Duration::from_millis(700);
/// How long a command takes to print, after Return.
pub const BEFORE_OUTPUT: Duration = Duration::from_millis(150);
/// How long the end stays before a script that repeats starts again.
pub const BEFORE_REPEAT: Duration = Duration::from_secs(4);

/// `ESC[0m`, then home, clear the screen and the scrollback.
const CLEAR: &str = "\x1b[0m\x1b[H\x1b[2J\x1b[3J";

/// What a [`ScriptedTerminal`] plays: commands, what they print, comments and pauses, in order.
///
/// ```
/// use typecase::terminal::{Script, ansi};
///
/// let script = Script::new()
///     .comment("Add a task, due Friday")
///     .run("microfiche add 'Pay rent' due:fri")
///     .output(format!("{} Added #12 Pay rent, due Fri 14 Nov", ansi::green("✓")))
///     .run("microfiche ls --due week")
///     .output("#12  Pay rent      Fri 14 Nov\n#9   Renew passport  Sun 16 Nov");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    steps: Vec<Step>,
    prompt: String,
    typing: Duration,
    repeats: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Run(String),
    Output(String),
    Comment(String),
    Pause(Duration),
    Clear,
}

/// Bytes for the terminal, and how long to wait before writing them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Beat {
    pub after: Duration,
    pub bytes: String,
}

impl Beat {
    /// Writes `bytes` once `after` has gone by.
    pub fn new(after: Duration, bytes: impl Into<String>) -> Self {
        Self {
            after,
            bytes: bytes.into(),
        }
    }
}

impl Default for Script {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            prompt: format!("{} ", ansi::green("$")),
            typing: TYPING,
            repeats: false,
        }
    }
}

impl Script {
    /// An empty script, with a green `$ ` for its prompt.
    pub fn new() -> Self {
        Self::default()
    }

    /// The prompt before each command, which may have colours: `ansi::blue("~/notes ❯ ")`.
    pub fn prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = prompt.into();
        self
    }

    /// A command, typed a key at a time after the prompt, then Return.
    pub fn run(mut self, command: impl Into<String>) -> Self {
        self.steps.push(Step::Run(command.into()));
        self
    }

    /// What the last command printed, a line to each `\n`. It may have colours, as [`ansi`] makes them, or any
    /// escape a terminal reads.
    pub fn output(mut self, text: impl Into<String>) -> Self {
        self.steps.push(Step::Output(text.into()));
        self
    }

    /// A dimmed `# …` line saying what comes next, printed rather than typed.
    pub fn comment(mut self, text: impl Into<String>) -> Self {
        self.steps.push(Step::Comment(text.into()));
        self
    }

    /// A wait before the next step, on top of the usual.
    pub fn pause(mut self, wait: Duration) -> Self {
        self.steps.push(Step::Pause(wait));
        self
    }

    /// Clears the screen, for a script in parts.
    pub fn clear(mut self) -> Self {
        self.steps.push(Step::Clear);
        self
    }

    /// How long between keys while a command's typed, [`TYPING`] unless set.
    pub fn typing(mut self, between_keys: Duration) -> Self {
        self.typing = between_keys;
        self
    }

    /// Starts again after the end, [`BEFORE_REPEAT`] later, until it's stopped.
    pub fn repeats(mut self) -> Self {
        self.repeats = true;
        self
    }

    pub fn is_repeating(&self) -> bool {
        self.repeats
    }

    /// The commands, in order, as typed: what a Copy button copies.
    pub fn commands(&self) -> impl Iterator<Item = &str> {
        self.steps.iter().filter_map(|step| match step {
            Step::Run(command) => Some(command.as_str()),
            _ => None,
        })
    }

    /// The script as bytes for the terminal, each with how long to wait before it. Each command's prompt shows as
    /// it's about to be typed, and the script ends at one.
    pub fn beats(&self) -> Vec<Beat> {
        let mut beats = Vec::new();
        let mut wait = Duration::ZERO;
        let mut push = |wait: &mut Duration, bytes: String| {
            beats.push(Beat {
                after: std::mem::take(wait),
                bytes,
            });
        };
        for step in &self.steps {
            match step {
                Step::Run(command) => {
                    push(&mut wait, self.prompt.clone());
                    wait += AT_PROMPT;
                    for key in command.chars() {
                        push(&mut wait, key.to_string());
                        wait += self.typing;
                    }
                    wait = wait.saturating_sub(self.typing) + BEFORE_RETURN;
                    push(&mut wait, "\r\n".into());
                    wait += BEFORE_OUTPUT;
                }
                Step::Output(text) => push(&mut wait, lines(text)),
                Step::Comment(text) => push(&mut wait, lines(&ansi::dim(format!("# {text}")))),
                Step::Pause(pause) => wait += *pause,
                Step::Clear => push(&mut wait, CLEAR.into()),
            }
        }
        push(&mut wait, self.prompt.clone());
        beats
    }

    /// The whole script at once, as reduced motion shows it.
    pub fn all_at_once(&self) -> String {
        self.beats().into_iter().map(|beat| beat.bytes).collect()
    }
}

/// `text` with each line ended by `\r\n`, as a program's output reaches a terminal.
fn lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for line in text.split_inclusive('\n') {
        out.push_str(
            line.strip_suffix('\n')
                .unwrap_or(line)
                .trim_end_matches('\r'),
        );
        out.push_str("\r\n");
    }
    if text.is_empty() {
        out.push_str("\r\n");
    }
    out
}

/// Colours and weights for a script's output, as SGR escapes the terminal reads. Each resets after itself.
pub mod ansi {
    fn sgr(code: &str, text: impl AsRef<str>) -> String {
        format!("\x1b[{code}m{}\x1b[0m", text.as_ref())
    }

    pub fn bold(text: impl AsRef<str>) -> String {
        sgr("1", text)
    }
    pub fn dim(text: impl AsRef<str>) -> String {
        sgr("2", text)
    }
    pub fn italic(text: impl AsRef<str>) -> String {
        sgr("3", text)
    }
    pub fn underline(text: impl AsRef<str>) -> String {
        sgr("4", text)
    }
    pub fn red(text: impl AsRef<str>) -> String {
        sgr("31", text)
    }
    pub fn green(text: impl AsRef<str>) -> String {
        sgr("32", text)
    }
    pub fn yellow(text: impl AsRef<str>) -> String {
        sgr("33", text)
    }
    pub fn blue(text: impl AsRef<str>) -> String {
        sgr("34", text)
    }
    pub fn magenta(text: impl AsRef<str>) -> String {
        sgr("35", text)
    }
    pub fn cyan(text: impl AsRef<str>) -> String {
        sgr("36", text)
    }
}

/// What a [`ScriptedTerminal`] says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptedEvent {
    /// The script reached its end. One that repeats says it each time round.
    Done,
}

/// A terminal playing a [`Script`], with Replay, Skip to the end, and Copy for its commands over its corner while
/// the pointer's on it. It plays from the start as soon as it's made.
pub struct ScriptedTerminal {
    script: Script,
    terminal: Entity<TerminalState>,
    peer: StreamPeer,
    done: bool,
    playing: Option<Task<()>>,
    _unread: Task<()>,
    _terminal: Subscription,
}

impl ScriptedTerminal {
    /// Plays `script` in Ghostty's colours, in the theme's code font.
    pub fn new(script: Script, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_config(script, TerminalConfig::default(), window, cx)
    }

    /// Plays `script` in the colours and font `config` gives.
    pub fn with_config(
        script: Script,
        config: TerminalConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (source, peer) = StreamSource::new();
        let terminal = cx.new(|cx| {
            TerminalState::new(
                Engine::new(source, EngineOptions::default()),
                config,
                window,
                cx,
            )
        });
        let redrawn = cx.observe(&terminal, |_, _, cx| cx.notify());
        // The keys typed into it go nowhere, but they're taken off the queue so it doesn't grow.
        let unread = {
            let peer = peer.clone();
            cx.background_spawn(async move {
                while let Ok(event) = peer.events().recv().await {
                    if event == StreamEvent::Closed {
                        break;
                    }
                }
            })
        };
        let mut this = Self {
            script,
            terminal,
            peer,
            done: false,
            playing: None,
            _unread: unread,
            _terminal: redrawn,
        };
        this.replay(cx);
        this
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// The terminal it plays into, for its colours, font size or selection.
    pub fn terminal(&self) -> &Entity<TerminalState> {
        &self.terminal
    }

    /// Whether the script has reached its end. One that repeats is done while it waits to start again.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Plays another script, from the start.
    pub fn set_script(&mut self, script: Script, cx: &mut Context<Self>) {
        self.script = script;
        self.replay(cx);
    }

    /// Clears the terminal and plays the script from the start, or with reduced motion on, shows its end.
    pub fn replay(&mut self, cx: &mut Context<Self>) {
        self.peer.output(CLEAR.as_bytes());
        self.done = false;
        if cx.reduce_motion() {
            self.skip(cx);
            return;
        }
        let beats = self.script.beats();
        let repeats = self.script.repeats;
        let peer = self.peer.clone();
        self.playing = Some(cx.spawn(async move |this, cx| {
            loop {
                for beat in &beats {
                    if !beat.after.is_zero() {
                        cx.background_executor().timer(beat.after).await;
                    }
                    peer.output(beat.bytes.as_bytes());
                }
                let said = this.update(cx, |this, cx| {
                    this.done = true;
                    cx.emit(ScriptedEvent::Done);
                    cx.notify();
                });
                if said.is_err() || !repeats {
                    return;
                }
                cx.background_executor().timer(BEFORE_REPEAT).await;
                if this.update(cx, |this, _| this.done = false).is_err() {
                    return;
                }
                peer.output(CLEAR.as_bytes());
            }
        }));
        cx.notify();
    }

    /// Stops playing and shows the script's end.
    pub fn skip(&mut self, cx: &mut Context<Self>) {
        self.playing = None;
        self.peer.output(CLEAR.as_bytes());
        self.peer.output(self.script.all_at_once().as_bytes());
        self.done = true;
        cx.emit(ScriptedEvent::Done);
        cx.notify();
    }
}

impl EventEmitter<ScriptedEvent> for ScriptedTerminal {}

impl Render for ScriptedTerminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let group = SharedString::from(format!("typecase-scripted-{id}"));
        let commands: SharedString = self.script.commands().collect::<Vec<_>>().join("\n").into();
        let controls = h_flex()
            .absolute()
            .top_1()
            .right_1()
            .gap_0p5()
            .opacity(0.)
            .group_hover(group.clone(), |controls| controls.opacity(1.))
            .when(!self.done, |controls| {
                controls.child(
                    Button::new("typecase-scripted-skip")
                        .ghost()
                        .xsmall()
                        .icon(IconName::ArrowRight)
                        .tooltip("Skip to the end")
                        .on_click(cx.listener(|this, _, _, cx| this.skip(cx))),
                )
            })
            .child(
                Button::new("typecase-scripted-replay")
                    .ghost()
                    .xsmall()
                    .icon(IconName::RotateCw)
                    .tooltip("Replay")
                    .on_click(cx.listener(|this, _, _, cx| this.replay(cx))),
            )
            .when(!commands.is_empty(), |controls| {
                controls.child(
                    Clipboard::new("typecase-scripted-copy")
                        .value(commands)
                        .tooltip("Copy the commands"),
                )
            });
        div()
            .id(("typecase-scripted", id))
            .group(group)
            .relative()
            .size_full()
            .child(Terminal::new(
                ("typecase-scripted-terminal", id),
                &self.terminal,
            ))
            .child(controls)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Context, Entity, TestAppContext, VisualTestContext, px, size};

    use super::{
        AT_PROMPT, BEFORE_OUTPUT, BEFORE_RETURN, Script, ScriptedEvent, ScriptedTerminal, ansi,
    };

    fn script() -> Script {
        Script::new()
            .prompt("$ ")
            .typing(Duration::from_millis(10))
            .run("ls")
            .output("a\nb")
            .run("pwd")
            .output("/home")
    }

    #[test]
    fn a_command_is_typed_a_key_at_a_time_after_the_prompt() {
        let beats = script().beats();
        let said: Vec<&str> = beats.iter().map(|beat| beat.bytes.as_str()).collect();
        assert_eq!(
            said,
            [
                "$ ",
                "l",
                "s",
                "\r\n",
                "a\r\nb\r\n",
                "$ ",
                "p",
                "w",
                "d",
                "\r\n",
                "/home\r\n",
                "$ "
            ]
        );
        let waits: Vec<Duration> = beats.iter().map(|beat| beat.after).collect();
        let key = Duration::from_millis(10);
        assert_eq!(waits[0], Duration::ZERO, "the prompt at once");
        assert_eq!(waits[1], AT_PROMPT, "a moment at the prompt");
        assert_eq!(waits[2], key);
        assert_eq!(waits[3], BEFORE_RETURN, "a moment before Return");
        assert_eq!(waits[4], BEFORE_OUTPUT);
        assert_eq!(
            waits[5],
            Duration::ZERO,
            "the next prompt as soon as it's printed"
        );
    }

    #[test]
    fn a_pause_waits_before_the_next_step() {
        let beats = Script::new()
            .prompt("$ ")
            .run("x")
            .pause(Duration::from_secs(2))
            .output("y")
            .beats();
        let output = beats.iter().find(|beat| beat.bytes == "y\r\n").unwrap();
        assert_eq!(output.after, BEFORE_OUTPUT + Duration::from_secs(2));
    }

    #[test]
    fn it_ends_at_a_prompt_and_a_comment_is_printed_dimmed() {
        let all = Script::new()
            .prompt("$ ")
            .comment("first")
            .run("x")
            .all_at_once();
        assert_eq!(all, format!("{}\r\n$ x\r\n$ ", ansi::dim("# first")));
        assert!(Script::new().prompt("> ").all_at_once().ends_with("> "));
    }

    #[test]
    fn output_lines_end_as_a_terminal_wants_them() {
        let all = Script::new().prompt("").output("a\r\nb\n").all_at_once();
        assert_eq!(all, "a\r\nb\r\n");
        let all = Script::new().prompt("").output("").all_at_once();
        assert_eq!(all, "\r\n", "an empty line");
    }

    #[test]
    fn the_commands_are_what_copy_copies() {
        let script = script();
        let commands: Vec<&str> = script.commands().collect();
        assert_eq!(commands, ["ls", "pwd"]);
    }

    fn scripted(
        script: Script,
        cx: &mut TestAppContext,
    ) -> (Entity<ScriptedTerminal>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        // The terminal's engine is a thread of its own, so its frames come in real time.
        cx.executor().allow_parking();
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let scripted = cx.new(|cx| ScriptedTerminal::new(script, window, cx));
            made = Some(scripted.clone());
            Root::new(scripted, window, cx)
        });
        cx.simulate_resize(size(px(640.), px(320.)));
        (made.unwrap(), cx)
    }

    /// Waits for the screen to say `text`, drawing as it goes so the grid's measured.
    fn shows(scripted: &Entity<ScriptedTerminal>, text: &str, cx: &mut VisualTestContext) {
        let terminal = cx.update(|_, cx| scripted.read(cx).terminal().clone());
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut screen = String::new();
        while Instant::now() < deadline {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            screen = cx.update(|_, cx| terminal.read(cx).frame().text());
            if screen.trim_end() == text {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the screen says\n{screen}\nnot\n{text}");
    }

    fn short() -> Script {
        Script::new()
            .prompt("$ ")
            .typing(Duration::from_millis(10))
            .run("ls")
            .output("a\nb")
    }

    #[gpui_kit::test]
    fn it_types_the_command_then_prints_and_says_when_its_done(cx: &mut TestAppContext) {
        let (scripted, cx) = scripted(short(), cx);
        let said = Rc::new(RefCell::new(Vec::new()));
        let heard = said.clone();
        cx.update(|_, cx| {
            cx.subscribe(&scripted, move |_, event: &ScriptedEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
        });
        shows(&scripted, "$", cx);
        cx.executor().advance_clock(AT_PROMPT);
        shows(&scripted, "$ l", cx);
        cx.executor().advance_clock(Duration::from_millis(10));
        shows(&scripted, "$ ls", cx);
        assert!(!scripted.read_with(cx, |scripted, _| scripted.is_done()));
        cx.executor().advance_clock(BEFORE_RETURN + BEFORE_OUTPUT);
        shows(&scripted, "$ ls\na\nb\n$", cx);
        assert!(scripted.read_with(cx, |scripted, _| scripted.is_done()));
        assert_eq!(*said.borrow(), [ScriptedEvent::Done]);
    }

    #[gpui_kit::test]
    fn skip_shows_the_end_and_replay_starts_again(cx: &mut TestAppContext) {
        let (scripted, cx) = scripted(short(), cx);
        cx.update(|_, cx| scripted.update(cx, |scripted, cx| scripted.skip(cx)));
        shows(&scripted, "$ ls\na\nb\n$", cx);
        assert!(scripted.read_with(cx, |scripted, _| scripted.is_done()));
        cx.update(|_, cx| scripted.update(cx, |scripted, cx| scripted.replay(cx)));
        shows(&scripted, "$", cx);
        assert!(!scripted.read_with(cx, |scripted, _| scripted.is_done()));
    }

    #[gpui_kit::test]
    fn with_reduced_motion_it_shows_the_end_at_once(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let (scripted, cx) = scripted(short(), cx);
        shows(&scripted, "$ ls\na\nb\n$", cx);
        assert!(scripted.read_with(cx, |scripted, _| scripted.is_done()));
    }
}
