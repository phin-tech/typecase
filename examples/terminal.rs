//! A pretend notes app's command line, shown in a scripted terminal, for trying `typecase::terminal` out:
//! `cargo run --example terminal --features terminal`.
//!
//! The script types each command and prints what it would print, over and over. Hover it for Skip, Replay and Copy.
//! Shell, in the title bar, swaps it for your own login shell in the same terminal, to show it's a whole one.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::*;
use typecase::terminal::{
    LocalTerminalOptions, Script, ScriptedTerminal, Terminal, TerminalConfig, TerminalState, ansi,
};
use typecase::theme;

fn script() -> Script {
    Script::new()
        .prompt(format!("{} ", ansi::blue("~/notes ❯")))
        .comment("Add a note, due Friday, tagged home")
        .run("notes add 'Pay rent' due:fri +home")
        .output(format!(
            "{} Added {} Pay rent, due Fri 14 Nov",
            ansi::green("✓"),
            ansi::bold("#12")
        ))
        .comment("What's due this week")
        .run("notes ls due:week")
        .output(format!(
            "{}\n#12  Pay rent        Fri 14 Nov  {}\n#9   Renew passport  Sun 16 Nov  {}",
            ansi::dim("ID   TITLE           DUE"),
            ansi::cyan("+home"),
            ansi::cyan("+admin"),
        ))
        .comment("Mark one done")
        .run("notes done 12")
        .output(format!("{} Done: Pay rent", ansi::green("✓")))
        .comment("A mistake says what's wrong")
        .run("notes done 99")
        .output(format!(
            "{} no note #99 {}",
            ansi::red("error:"),
            ansi::dim("(try `notes ls`)")
        ))
        .repeats()
}

struct Example {
    scripted: Entity<ScriptedTerminal>,
    shell: Option<Entity<TerminalState>>,
}

impl Example {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            scripted: cx.new(|cx| ScriptedTerminal::new(script(), window, cx)),
            shell: None,
        }
    }

    fn toggle_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell = match self.shell.take() {
            Some(_) => None,
            None => {
                let shell = cx.new(|cx| {
                    TerminalState::local(
                        LocalTerminalOptions::default(),
                        TerminalConfig::default(),
                        window,
                        cx,
                    )
                });
                cx.observe(&shell, |_, _, cx| cx.notify()).detach();
                let focus = shell.read(cx).focus_handle().clone();
                focus.focus(window, cx);
                Some(shell)
            }
        };
        cx.notify();
    }
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let shown = match &self.shell {
            Some(shell) => Terminal::new("shell", shell).into_any_element(),
            None => self.scripted.clone().into_any_element(),
        };
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                TitleBar::new().child(
                    h_flex()
                        .w_full()
                        .pr_2()
                        .justify_between()
                        .child("notes, on the command line")
                        .child(
                            Button::new("shell")
                                .ghost()
                                .small()
                                .label(if self.shell.is_some() {
                                    "Script"
                                } else {
                                    "Shell"
                                })
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.toggle_shell(window, cx)
                                    }),
                                ),
                        ),
                ),
            )
            .child(
                div().flex_1().min_h_0().p_4().child(
                    div()
                        .size_full()
                        .rounded_md()
                        .overflow_hidden()
                        .child(shown),
                ),
            )
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        cx.bind_keys(typecase::terminal::default_key_bindings());
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(760.), px(460.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Terminal".into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Example::new(window, cx))
        })
        .expect("the window opens");
        cx.activate(true);
    });
}
