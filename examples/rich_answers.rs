//! A hidden Agent panel showing a saved answer with math, a diagram and a task list, for the driver to take a frame of:
//! `cargo run --example rich_answers --features driver,rich-answers`.
use gpui_kit::*;
use typecase::agent::{AgentKind, AgentPanel, AgentSetup, Briefing, Server, Wording};
use typecase::theme;
use typecase_agent::transcript::{self, Entry};

fn main() {
    let folder = std::env::temp_dir().join(format!("typecase-rich-{}", std::process::id()));
    let answer = r"Energy is $E = mc^2$, and $z$ is a number. The series sums to

$$\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}$$

and on lines of its own:

$$
\int_0^1 x^2\,dx = \frac{1}{3}
$$

```mermaid
flowchart LR
  A[Ask] --> B{Clear?}
  B -->|yes| C[Answer]
  B -->|no| D[Ask back]
```

- [x] Read the diff
- [ ] Write the tests
- [ ] Ship";
    transcript::append(
        &transcript::file(&folder, Some("demo")),
        &[Entry::You("Show me".into()), Entry::Agent(answer.into())],
    )
    .unwrap();
    let socket = concat!(env!("CARGO_MANIFEST_DIR"), "/target/rich.sock");
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(440.), px(760.)),
                cx,
            ))),
            show: false,
            focus: false,
            ..WindowOptions::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let setup = AgentSetup::new(
                Briefing::new("", Server::new("app", "app")),
                folder.clone(),
                |_| AgentKind::Claude,
                Wording::english("Ask", "All", "Ask %{agent}.", "Ask %{agent}.", "Answering"),
            )
            .conversations(folder.clone());
            cx.new(|cx| {
                let mut panel = AgentPanel::new(setup, window, cx);
                panel.look_at(Some("demo".into()), cx);
                panel
            })
        })
        .expect("the window opens");
        typecase::driver::serve(socket, cx).expect("the driver listens");
    });
}
