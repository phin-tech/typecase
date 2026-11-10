//! Zooming a part of a window, as a canvas or a board is zoomed: [`Zoomed`] lays out and paints what it wraps with the
//! rem scaled, so text grows with the boxes sized in rems around it. The zoom itself is the app's, kept between
//! [`OUT_MOST`] and [`IN_MOST`]; [`step`] moves it as ⌘= and ⌘- do, and [`wheel`] and [`pinch`] as the scroll wheel
//! with ⌘ held, or a trackpad's pinch, do.
//!
//! What the app sizes in pixels from the rem itself, as Corkboard places its cards, uses the rem the zoom gives:
//! `window.rem_size() * zoom`, read outside the wrapped part.

use gpui_kit::*;

/// The farthest out and in a zoom goes, as a multiple of the size at the app's text size.
pub const OUT_MOST: f32 = 0.4;
pub const IN_MOST: f32 = 2.5;

/// The steps [`step`] goes through, from [`OUT_MOST`] to [`IN_MOST`].
const STEPS: [f32; 11] = [0.4, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0, 2.5];

/// The zoom `steps` along from `zoom`: in for more than none, out for less, and back to 1 for none. A zoom between
/// steps moves to the next one each way.
pub fn step(zoom: f32, steps: isize) -> f32 {
    match steps.signum() {
        0 => 1.,
        1 => STEPS
            .into_iter()
            .find(|step| *step > zoom + 0.001)
            .unwrap_or(IN_MOST),
        _ => STEPS
            .into_iter()
            .rev()
            .find(|step| *step < zoom - 0.001)
            .unwrap_or(OUT_MOST),
    }
}

/// The zoom a scroll makes of `zoom` while ⌘ or ⌃ is held, smoothly and within the ends: scrolling up zooms in. None
/// without either, when the scroll is the app's to scroll with.
pub fn wheel(zoom: f32, event: &ScrollEvent, line_height: Pixels) -> Option<f32> {
    if !(event.modifiers.platform || event.modifiers.control) {
        return None;
    }
    let by = f32::from(event.delta.pixel_delta(line_height).y);
    Some((zoom * (by * 0.005).exp()).clamp(OUT_MOST, IN_MOST))
}

/// The zoom a pinch makes of `zoom`, within the ends.
pub fn pinch(zoom: f32, event: &PinchEvent) -> f32 {
    (zoom * (1. + event.delta)).clamp(OUT_MOST, IN_MOST)
}

/// `child` laid out and painted with the rem `zoom` times the window's, so its text grows with it.
pub struct Zoomed {
    zoom: f32,
    child: AnyElement,
}

impl Zoomed {
    pub fn new(zoom: f32, child: impl IntoElement) -> Zoomed {
        Zoomed {
            zoom,
            child: child.into_any_element(),
        }
    }
}

impl IntoElement for Zoomed {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Zoomed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let rem = window.rem_size() * self.zoom;
        let child = &mut self.child;
        let layout = window.with_rem_size(Some(rem), |window| child.request_layout(window, cx));
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let rem = window.rem_size() * self.zoom;
        let child = &mut self.child;
        window.with_rem_size(Some(rem), |window| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let rem = window.rem_size() * self.zoom;
        let child = &mut self.child;
        window.with_rem_size(Some(rem), |window| child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{IN_MOST, OUT_MOST, Zoomed, pinch, step, wheel};
    use gpui_kit::{
        Context, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, PinchEvent,
        Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext, Window, div, point, px,
        rems,
    };

    #[test]
    fn a_zoom_steps_in_and_out_from_anywhere_and_stops_at_the_ends() {
        assert_eq!(step(1., 1), 1.1);
        assert_eq!(step(1., -1), 0.9);
        assert_eq!(step(1.17, 1), 1.25, "between steps, to the next one in");
        assert_eq!(step(1.17, -1), 1.1, "and the next one out");
        assert_eq!(step(IN_MOST, 1), IN_MOST);
        assert_eq!(step(OUT_MOST, -1), OUT_MOST);
        assert_eq!(step(1.8, 0), 1., "back to its size");
    }

    #[test]
    fn the_wheel_zooms_only_with_command_or_control_and_a_pinch_always() {
        let scroll = |modifiers| ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.), px(40.))),
            modifiers,
            ..Default::default()
        };
        assert_eq!(wheel(1., &scroll(Modifiers::none()), px(16.)), None);
        assert!(wheel(1., &scroll(Modifiers::command()), px(16.)).unwrap() > 1.);
        let out = PinchEvent {
            delta: -0.9,
            ..Default::default()
        };
        assert_eq!(pinch(1., &out), OUT_MOST, "never past the end");
    }

    struct Page(f32);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(Zoomed::new(
                self.0,
                div()
                    .w(rems(10.))
                    .h(rems(2.))
                    .debug_selector(|| "box".into()),
            ))
        }
    }

    #[gpui_kit::test]
    fn what_a_zoom_wraps_is_drawn_with_its_rem_scaled(cx: &mut TestAppContext) {
        let (page, cx) = cx.add_window_view(|_, _| Page(1.));
        cx.run_until_parked();
        let plain = cx.debug_bounds("box").expect("drawn").size;
        page.update(cx, |page, cx| {
            page.0 = 2.;
            cx.notify();
        });
        cx.run_until_parked();
        let zoomed = cx.debug_bounds("box").expect("drawn").size;
        assert_eq!(zoomed.width, plain.width * 2.);
        assert_eq!(zoomed.height, plain.height * 2.);
    }
}
