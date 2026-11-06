//! The leader menu's which-key panel. The menu's state lives in [`typecase_leader`], which has no UI, so an
//! editor can drive it headless; this draws what it says.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

pub use typecase_leader::{Binding, Entry, Item, Leader, Menu, Press};

/// How many columns the panel splits its keys into.
const COLUMNS: usize = 3;
const COLUMN_WIDTH: f32 = 260.;

/// Where the panel sits in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// Across the top, above the content.
    Top,
    /// Floating over the middle of the content.
    Middle,
    /// Across the bottom, as Spacemacs has it.
    #[default]
    Bottom,
}

/// The panel listing what each next key does. Top and Bottom are bars for the app to put in its layout;
/// Middle fills its parent and centres a floating panel, so it belongs in an absolutely placed overlay.
pub fn which_key(menu: &Menu, placement: Placement, cx: &App) -> AnyElement {
    which_key_for("SPC", menu, placement, cx)
}

/// [`which_key`] for a leader other than Space, named as the panel's title starts: `,`.
pub fn which_key_for(leader: &str, menu: &Menu, placement: Placement, cx: &App) -> AnyElement {
    let title = std::iter::once(leader.to_string())
        .chain(menu.path.chars().map(String::from))
        .collect::<Vec<_>>()
        .join(" ");
    let rows = menu.items.len().div_ceil(COLUMNS).max(1);
    let columns: Vec<_> = menu
        .items
        .chunks(rows)
        .map(|column| {
            div()
                .flex()
                .flex_col()
                .w(px(COLUMN_WIDTH))
                .children(column.iter().map(|item| line(item, cx)))
        })
        .collect();
    let panel = div()
        .flex()
        .flex_col()
        .gap_1()
        .px_3()
        .py_2()
        .bg(cx.theme().background)
        .border_color(cx.theme().border)
        .child(div().text_color(cx.theme().muted_foreground).child(title))
        .child(div().flex().children(columns));
    match placement {
        Placement::Top => panel.border_b_1().into_any_element(),
        Placement::Bottom => panel.border_t_1().into_any_element(),
        Placement::Middle => div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .child(panel.border_1().rounded_md().shadow_lg())
            .into_any_element(),
    }
}

/// A key and what it does. A group's label starts with `+`, as which-key marks one.
fn line(item: &Item, cx: &App) -> Div {
    let label = if item.is_group {
        format!("+{}", item.label)
    } else {
        item.label.clone()
    };
    div()
        .flex()
        .gap_3()
        .child(
            div()
                .w(px(16.))
                .text_color(cx.theme().muted_foreground)
                .child(item.key.to_string()),
        )
        .child(label)
}
