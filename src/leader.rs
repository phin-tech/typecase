//! The leader menu's which-key panel. The menu's state lives in [`typecase_leader`], which has no UI, so an
//! editor can drive it headless; this draws what it says.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

pub use typecase_leader::{Binding, Entry, Item, Leader, Menu, Press};

/// How many columns the panel splits its keys into.
const COLUMNS: usize = 3;
const COLUMN_WIDTH: f32 = 20.;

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

/// The panel listing what each next key does. Top and Bottom are bars; Middle fills its parent and centres a
/// floating panel. [`which_key_layer`] puts any of them on a layer over the window, which is the way to show it
/// unless the app has laid out room for a bar of its own.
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
                .w(rems(COLUMN_WIDTH))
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

/// [`which_key_for`] on a layer over whatever it's put in, at `placement`: a bar along its top or bottom, or a panel in
/// its middle. Put it last in the window's root, which is `.relative()`, so it's drawn over everything else.
///
/// Over the content rather than in its layout, nothing in the window can push it out of sight, as a bar along the
/// bottom of a column is pushed when the content above it is taller than the window, and showing it moves nothing.
/// It's a `Div`, so the app can place it further: `.top(px(96.))` puts a bar along the top under a toolbar.
pub fn which_key_layer(leader: &str, menu: &Menu, placement: Placement, cx: &App) -> Div {
    let layer = div().absolute().left_0().right_0();
    let layer = match placement {
        Placement::Top => layer.top_0(),
        Placement::Bottom => layer.bottom_0(),
        Placement::Middle => layer.top_0().bottom_0(),
    };
    layer.child(which_key_for(leader, menu, placement, cx))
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
                .w(rems(16. / 13.))
                .text_color(cx.theme().muted_foreground)
                .child(item.key.to_string()),
        )
        .child(label)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, Window, div, px, size,
    };
    use typecase_leader::{Binding, Leader};

    use super::{Placement, which_key_layer};

    /// A window whose content is far taller than it is, with the leader open over it.
    struct Tall {
        leader: Leader,
        placement: Placement,
    }

    impl Render for Tall {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let menu = self.leader.menu().expect("open");
            div()
                .size_full()
                .relative()
                .flex()
                .flex_col()
                // It keeps its height, as a board of cards does, rather than giving way.
                .child(div().h(px(5000.)).w_full().flex_none())
                .child(
                    which_key_layer("SPC", &menu, self.placement, cx)
                        .debug_selector(|| "which-key-layer".into()),
                )
        }
    }

    #[gpui_kit::test]
    fn the_layer_stays_in_the_window_however_tall_the_content(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        for placement in [Placement::Top, Placement::Middle, Placement::Bottom] {
            let mut leader = Leader::new(Binding::group(
                "leader",
                vec![('q', Binding::action("quit", "app.quit"))],
            ));
            leader.open();
            let (_, cx) = cx.add_window_view(|_, _| Tall { leader, placement });
            cx.simulate_resize(size(px(800.), px(600.)));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let layer = cx
                .debug_bounds("which-key-layer")
                .expect("the layer is drawn");
            assert!(
                layer.origin.y >= px(0.) && layer.bottom() <= px(600.),
                "{placement:?}: {layer:?}"
            );
        }
    }
}
