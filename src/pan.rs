//! Moving around a scrolling part by holding it and dragging, as a map or a canvas is moved: [`Pan`] is what the
//! mouse held, made when it goes down on the part's background and followed as it moves, keeping the part within its
//! edges. Showing an open hand over the background (`cursor_grab`) and a closed one while it's held
//! (`cursor_grabbing`) is the app's, as is deciding what's background: a press a child takes isn't the part's.

use gpui_kit::*;

/// A part being dragged: where the mouse went down, and where the part was scrolled to then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pan {
    from_mouse: Point<Pixels>,
    from_offset: Point<Pixels>,
}

impl Pan {
    /// Starts dragging the part `scroll` scrolls, as the mouse goes down at `position`.
    pub fn start(position: Point<Pixels>, scroll: &ScrollHandle) -> Pan {
        Pan {
            from_mouse: position,
            from_offset: scroll.offset(),
        }
    }

    /// Scrolls the part with the mouse, now at `position`, so what was under it stays under it, within the part's
    /// edges.
    pub fn follow(&self, position: Point<Pixels>, scroll: &ScrollHandle) {
        let most = scroll.max_offset();
        let to = self.from_offset + (position - self.from_mouse);
        scroll.set_offset(point(
            to.x.clamp(-most.x, px(0.)),
            to.y.clamp(-most.y, px(0.)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::Pan;
    use gpui_kit::{
        Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
        StatefulInteractiveElement as _, Styled as _, TestAppContext, Window, div, point, px,
    };

    struct Map(ScrollHandle);

    impl Render for Map {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("map")
                .size(px(100.))
                .overflow_scroll()
                .track_scroll(&self.0)
                .child(div().size(px(300.)))
        }
    }

    #[gpui_kit::test]
    fn dragging_scrolls_with_the_mouse_and_stops_at_the_edges(cx: &mut TestAppContext) {
        let scroll = ScrollHandle::new();
        let handle = scroll.clone();
        let (_, cx) = cx.add_window_view(|_, _| Map(handle));
        cx.run_until_parked();
        let pan = Pan::start(point(px(50.), px(50.)), &scroll);
        pan.follow(point(px(20.), px(10.)), &scroll);
        assert_eq!(scroll.offset(), point(px(-30.), px(-40.)));
        pan.follow(point(px(-900.), px(900.)), &scroll);
        assert_eq!(
            scroll.offset(),
            point(px(-200.), px(0.)),
            "never past the edges"
        );
        let _ = cx;
    }
}
