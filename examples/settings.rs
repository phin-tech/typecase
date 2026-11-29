//! The settings window, on its own: `cargo run --example settings`. A tiling window manager floats it.

use gpui_kit::component::IconName;
use gpui_kit::*;
use typecase::settings::{self, Section};

fn main() {
    application().run(|cx| {
        init(cx);
        typecase::theme::init(cx);
        let sections = vec![
            Section::new("General", |_, _| div().child("Open the inbox on launch"))
                .icon(IconName::Settings),
            Section::appearance(),
        ];
        settings::open_window("Typecase Settings", sections, cx).expect("the window opens");
    });
}
