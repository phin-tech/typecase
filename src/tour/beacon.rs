//! A pulsing dot: a step's waiting to be opened, as Joyride's beacon is, or a hint on its own, as driver.js's
//! are. With reduced motion on it holds still.

use std::time::Duration;

use gpui_kit::*;

/// How wide the beacon is, its pulse at the widest.
pub const SIZE: Pixels = px(30.);
const DOT: f32 = 10.;

/// A pulsing dot in `color`, [`SIZE`] across. Give it an `on_click` to open what it's for.
pub fn beacon(id: impl Into<ElementId>, color: Hsla) -> Beacon {
    Beacon {
        id: id.into(),
        color,
    }
}

/// A pulsing dot, made by [`beacon`].
#[derive(IntoElement)]
pub struct Beacon {
    id: ElementId,
    color: Hsla,
}

impl RenderOnce for Beacon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color;
        let full = f32::from(SIZE);
        let centred = |size: f32| {
            div()
                .absolute()
                .left(px((full - size) / 2.))
                .top(px((full - size) / 2.))
                .size(px(size))
                .rounded_full()
        };
        let pulse = centred(DOT).border_2().border_color(color);
        let pulse = if cx.reduce_motion() {
            pulse.opacity(0.).into_any_element()
        } else {
            pulse
                .with_animation(
                    (self.id.clone(), "pulse"),
                    Animation::new(Duration::from_millis(1600))
                        .repeat()
                        .with_easing(ease_out_quint()),
                    move |ring, delta| {
                        let size = DOT + (full - DOT) * delta;
                        ring.left(px((full - size) / 2.))
                            .top(px((full - size) / 2.))
                            .size(px(size))
                            .opacity(1. - delta)
                    },
                )
                .into_any_element()
        };
        div()
            .id(self.id)
            .relative()
            .size(SIZE)
            .flex_none()
            .cursor_pointer()
            .child(pulse)
            .child(centred(DOT).bg(color).shadow_sm())
    }
}
