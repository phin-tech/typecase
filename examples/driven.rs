//! A small hidden window that `typecase::driver` answers for, to try the driver and `typecase-drive` out:
//!
//! ```sh
//! cargo run --example driven --features driver &
//! cargo run -p typecase-drive -- --socket target/driven.sock --wait 30 elements
//! cargo run -p typecase-drive -- --socket target/driven.sock demo examples/driven.script target/driven.gif
//! cargo run -p typecase-drive -- --socket target/driven.sock quit
//! ```

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use typecase::theme;

struct Counter {
    count: usize,
    name: Entity<InputState>,
    /// The greeting follows the name as it's typed.
    _name_changed: Subscription,
}

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.name.read(cx).value();
        let greeting = if name.is_empty() {
            "Hello".to_string()
        } else {
            format!("Hello, {name}")
        };
        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(div().text_xl().child(greeting))
            .child(div().h(rems(2.5)).child(Input::new(&self.name)))
            .child(format!("Added {} times", self.count))
            .child(
                Button::new("add")
                    .primary()
                    .label("Add one")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.count += 1;
                        cx.notify();
                    })),
            )
    }
}

fn main() {
    let socket = std::env::var("TYPECASE_DRIVER_SOCKET")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/target/driven.sock").to_string());
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(420.), px(260.)),
                cx,
            ))),
            // Hidden and unfocused, so trying it leaves the screen alone.
            show: false,
            focus: false,
            ..WindowOptions::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            let name = cx.new(|cx| InputState::new(window, cx).placeholder("Your name"));
            name.update(cx, |name, cx| name.focus(window, cx));
            cx.new(|cx| {
                let name_changed = cx.observe(&name, |_, _, cx| cx.notify());
                Counter {
                    count: 0,
                    name,
                    _name_changed: name_changed,
                }
            })
        })
        .expect("the window opens");
        typecase::driver::serve(&socket, cx).expect("the driver listens");
    });
}
