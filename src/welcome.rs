//! Welcome: a few steps shown at a first launch, and again from the Help menu. From Red Pen's, made general.
//!
//! The app gives each [`Step`] a title and what to draw. Typecase draws the window around them from gpui-kit's
//! parts: a [`Stepper`] across the top that shows where you are and goes to any step clicked, the steps on a
//! [`Carousel`], which slides between them and takes ← and → (and a trackpad's swipe), and Back and Next (Done, at
//! the last) under them. Return is Next, unless a control in the step has the keyboard.
//!
//! [`KeyList`] is a step's list of the keys worth knowing first, drawn as gpui-kit's [`Kbd`]s: from the keymap,
//! given the action, so it says whatever the key is now, or as written, for keys the keymap doesn't hold.
//!
//! When to show it, and remembering it was shown, are the app's.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::carousel::{Carousel, CarouselContent, CarouselItem, CarouselState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::stepper::{Stepper, StepperItem};
use gpui_kit::component::{
    ActiveTheme as _, FocusableExt as _, StyledExt as _, TitleBar, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;

type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One step: a title, in the stepper and over the step, and what's under it.
#[derive(Clone)]
pub struct Step {
    title: SharedString,
    draw: Draw,
}

impl Step {
    /// A step that draws itself with `draw`, as a view would, each frame: what it shows can follow the app's
    /// state, as an account signing in.
    pub fn new<E: IntoElement>(
        title: impl Into<SharedString>,
        draw: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            draw: Rc::new(move |window, cx| draw(window, cx).into_any_element()),
        }
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }
}

/// What [`WelcomeFrame`] says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WelcomeEvent {
    /// Done was pressed at the last step. The window closes after.
    Done,
}

/// The stepper, the steps and the buttons, filling whatever it's put in. [`open_window`] gives it a window of its
/// own; an app that handles its own actions in the window puts it in a view of its own instead.
pub struct WelcomeFrame {
    title: SharedString,
    steps: Vec<Step>,
    carousel: Entity<CarouselState>,
    _subscriptions: Vec<Subscription>,
}

impl WelcomeFrame {
    /// Starts at the first step, with the keyboard, and follows the system's appearance while it lives. `title` is
    /// in the title bar: `Welcome to Red Pen`.
    pub fn new(
        title: impl Into<SharedString>,
        steps: Vec<Step>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let carousel = cx.new(|_| CarouselState::new(steps.len()));
        carousel.read(cx).focus_handle(cx).focus(window, cx);
        Self {
            _subscriptions: vec![
                // Swiping or ← → move the carousel by itself; the stepper and the buttons follow it.
                cx.observe(&carousel, |_, _, cx| cx.notify()),
                theme::follow_system(window, cx),
            ],
            title: title.into(),
            steps,
            carousel,
        }
    }

    /// Which step is shown, from 0.
    pub fn step(&self, cx: &App) -> usize {
        self.carousel.read(cx).selected_index().unwrap_or(0)
    }

    /// The steps' titles, in order.
    pub fn titles(&self) -> impl Iterator<Item = &SharedString> {
        self.steps.iter().map(Step::title)
    }

    /// Shows step `at`, from 0, returning whether there is one.
    pub fn show(&mut self, at: usize, cx: &mut Context<Self>) -> bool {
        at < self.steps.len() && {
            self.carousel
                .update(cx, |carousel, cx| carousel.select_index(at, cx));
            true
        }
    }

    /// The next step, or at the last, Done: [`WelcomeEvent::Done`], and the window closes.
    pub fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.step(cx) + 1 >= self.steps.len() {
            cx.emit(WelcomeEvent::Done);
            window.remove_window();
            return;
        }
        self.carousel
            .update(cx, |carousel, cx| carousel.select_next(cx));
    }

    pub fn back(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.carousel
            .update(cx, |carousel, cx| carousel.select_previous(cx));
    }

    /// Gives the keyboard back to the carousel, so ← → and Return keep working after a button's clicked.
    fn refocus(&self, window: &mut Window, cx: &mut App) {
        self.carousel.read(cx).focus_handle(cx).focus(window, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let carousel_has_it = self.carousel.read(cx).focus_handle(cx).is_focused(window);
        if carousel_has_it
            && event.keystroke.key == "enter"
            && event.keystroke.modifiers.number_of_modifiers() == 0
        {
            self.next(window, cx);
            cx.stop_propagation();
        }
    }
}

impl EventEmitter<WelcomeEvent> for WelcomeFrame {}

impl Render for WelcomeFrame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.step(cx);
        let last = step + 1 >= self.steps.len();
        let theme = cx.theme();
        let (background, foreground, border) = (theme.background, theme.foreground, theme.border);
        let stepper = {
            let frame = cx.entity().downgrade();
            Stepper::new("typecase-welcome-stepper")
                .text_center(true)
                .selected_index(step)
                .items(
                    self.steps
                        .iter()
                        .map(|each| StepperItem::new().child(each.title.clone())),
                )
                .on_click(move |at, window, cx| {
                    if let Some(frame) = frame.upgrade() {
                        frame.update(cx, |frame, cx| {
                            frame.show(*at, cx);
                            frame.refocus(window, cx);
                        });
                    }
                })
        };
        let slides = self.steps.iter().enumerate().map(|(at, each)| {
            CarouselItem::new(("typecase-welcome-step", at), at, &self.carousel)
                .accessibility_label(each.title.clone())
                .h_full()
                .child(
                    v_flex()
                        .id(("typecase-welcome-body", at))
                        .debug_selector(move || format!("typecase-welcome-step-{at}"))
                        .size_full()
                        .overflow_y_scroll()
                        .gap_4()
                        .child(div().text_xl().font_semibold().child(each.title.clone()))
                        .child((each.draw)(window, cx)),
                )
        });
        let slides: Vec<_> = slides.collect();
        v_flex()
            .size_full()
            .on_key_down(cx.listener(Self::on_key_down))
            .bg(background)
            .text_color(foreground)
            .child(TitleBar::new().child(self.title.clone()))
            .child(div().px_8().pt_4().pb_2().child(stepper))
            .child(
                Carousel::new("typecase-welcome", &self.carousel)
                    // The ring is drawn at the content's corner, not its padding's, and a window has the one view.
                    .focus_ring(false)
                    .flex_1()
                    .min_h_0()
                    .px_8()
                    .py_4()
                    .child(
                        CarouselContent::new(&self.carousel)
                            .size_full()
                            .children(slides),
                    ),
            )
            .child(
                h_flex()
                    .px_8()
                    .py_4()
                    .gap_2()
                    .border_t_1()
                    .border_color(border)
                    .child(div().flex_1())
                    .when(step > 0, |footer| {
                        footer.child(
                            Button::new("typecase-welcome-back")
                                .outline()
                                .label("Back")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.back(window, cx);
                                    this.refocus(window, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("typecase-welcome-next")
                            .primary()
                            .label(if last { "Done" } else { "Next" })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.next(window, cx);
                                this.refocus(window, cx);
                            })),
                    ),
            )
    }
}

/// The Welcome window that's open, so asking again brings it forward.
struct Open(AnyWindowHandle, WeakEntity<WelcomeFrame>);

impl Global for Open {}

/// Opens Welcome in a window of its own, titled `title`, or brings forward the one that's open.
pub fn open_window(
    title: impl Into<SharedString>,
    steps: Vec<Step>,
    cx: &mut App,
) -> Result<Entity<WelcomeFrame>> {
    if let Some(Open(handle, frame)) = cx.try_global::<Open>()
        && let Some(frame) = frame.upgrade()
    {
        let handle = *handle;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return Ok(frame);
        }
    }
    let title = title.into();
    let options = window_options(title.clone(), cx);
    let (handle, frame) = gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| WelcomeFrame::new(title, steps, window, cx))
    })?;
    cx.set_global(Open(handle, frame.downgrade()));
    Ok(frame)
}

/// A Welcome window's: 600 by 560, centred, not minimizable, with gpui-kit's title bar. For an app that opens its
/// own around a [`WelcomeFrame`].
pub fn window_options(title: impl Into<SharedString>, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(600.), px(560.)),
            cx,
        ))),
        window_min_size: Some(size(px(480.), px(440.))),
        is_minimizable: false,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// The keys worth knowing first, a line each: what they do, and their keys as gpui-kit's [`Kbd`]s.
#[derive(IntoElement, Default)]
pub struct KeyList {
    context: Option<SharedString>,
    lines: Vec<KeyLine>,
}

/// A line of a [`KeyList`].
pub struct KeyLine {
    said: SharedString,
    keys: Vec<Key>,
}

enum Key {
    /// Looked up in the keymap as it's drawn.
    Action(Box<dyn Action>),
    /// As written for the keymap: `cmd-k`, or `space f s` for keys pressed one after another.
    Written(SharedString),
}

impl KeyList {
    pub fn new() -> Self {
        Self::default()
    }

    /// The key context the actions' keys are looked up in, as `MainView` for keys bound only in the main view.
    /// Without one, a key bound in any context will do.
    pub fn context(mut self, context: impl Into<SharedString>) -> Self {
        self.context = Some(context.into());
        self
    }

    pub fn line(mut self, line: KeyLine) -> Self {
        self.lines.push(line);
        self
    }

    pub fn lines(mut self, lines: impl IntoIterator<Item = KeyLine>) -> Self {
        self.lines.extend(lines);
        self
    }
}

impl KeyLine {
    /// What the keys do: `Find any command by name`.
    pub fn new(said: impl Into<SharedString>) -> Self {
        Self {
            said: said.into(),
            keys: Vec::new(),
        }
    }

    /// The key bound to `action`, as the keymap has it when it's drawn. A line can have several.
    pub fn action(mut self, action: impl Action) -> Self {
        self.keys.push(Key::Action(Box::new(action)));
        self
    }

    /// Keys as the keymap writes them, `cmd-k` or `space f s`, for keys it doesn't hold, as a vim mode's.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys.push(Key::Written(keys.into()));
        self
    }
}

impl RenderOnce for KeyList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let os = cx.platform_info().os;
        let context = self.context;
        v_flex()
            .gap_1p5()
            .text_sm()
            .children(self.lines.into_iter().map(|line| {
                let keys = line.keys.into_iter().map(|key| match key {
                    Key::Action(action) => {
                        Kbd::binding_for_action(&*action, context.as_deref(), window)
                            .map(IntoElement::into_any_element)
                            .unwrap_or_else(|| div().into_any_element())
                    }
                    Key::Written(written) => h_flex()
                        .gap_0p5()
                        .children(written.split_whitespace().map(|stroke| {
                            match Keystroke::parse_with_os(stroke, os) {
                                Ok(stroke) => Kbd::new(stroke).into_any_element(),
                                Err(_) => div().child(stroke.to_string()).into_any_element(),
                            }
                        }))
                        .into_any_element(),
                });
                h_flex().gap_4().justify_between().child(line.said).child(
                    h_flex()
                        .flex_none()
                        // Wider than between the keys of one sequence, so `s l` doesn't run into the next.
                        .gap_3()
                        .text_color(muted)
                        .children(keys),
                )
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, KeyBinding, Modifiers, ParentElement as _,
        TestAppContext, VisualTestContext, actions, div, px, size,
    };

    use super::{KeyLine, KeyList, Step, WelcomeEvent, WelcomeFrame};
    use crate::theme;

    actions!(welcome_test, [Search]);

    fn steps() -> Vec<Step> {
        vec![
            Step::new("Two Lists", |_, _| div().child("What's waiting on you")),
            Step::new("Keys", |_, _| {
                KeyList::new()
                    .context("Main")
                    .line(KeyLine::new("Find any command").action(Search))
                    .line(KeyLine::new("Every command, a key at a time").keys("space f s"))
            }),
            Step::new("Always at Hand", |_, _| div().child("In the menu bar")),
        ]
    }

    fn frame(cx: &mut TestAppContext) -> (Entity<WelcomeFrame>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
            cx.bind_keys([KeyBinding::new("cmd-k", Search, Some("Main"))]);
        });
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let frame = cx.new(|cx| WelcomeFrame::new("Welcome", steps(), window, cx));
            made = Some(frame.clone());
            Root::new(frame, window, cx)
        });
        cx.simulate_resize(size(px(600.), px(560.)));
        draw(cx);
        (made.unwrap(), cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn step(frame: &Entity<WelcomeFrame>, cx: &mut VisualTestContext) -> usize {
        cx.update(|_, cx| frame.read(cx).step(cx))
    }

    fn click(selector: &'static str, cx: &mut VisualTestContext) {
        let at = cx.update(|window, _| window.find(selector).bounds());
        cx.simulate_click(at.center(), Modifiers::none());
        draw(cx);
    }

    #[gpui_kit::test]
    fn it_starts_at_the_first_step(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        assert_eq!(step(&frame, cx), 0);
        let titles: Vec<String> = frame.read_with(cx, |frame, _| {
            frame.titles().map(|t| t.to_string()).collect()
        });
        assert_eq!(titles, ["Two Lists", "Keys", "Always at Hand"]);
    }

    #[gpui_kit::test]
    fn next_and_back_move_between_steps(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        click("typecase-welcome-next", cx);
        assert_eq!(step(&frame, cx), 1);
        click("typecase-welcome-back", cx);
        assert_eq!(step(&frame, cx), 0);
    }

    #[gpui_kit::test]
    fn the_arrows_and_return_move_too(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        cx.simulate_keystrokes("right");
        draw(cx);
        assert_eq!(step(&frame, cx), 1, "→, the carousel's");
        cx.simulate_keystrokes("left");
        draw(cx);
        assert_eq!(step(&frame, cx), 0, "←");
        cx.simulate_keystrokes("enter");
        draw(cx);
        assert_eq!(step(&frame, cx), 1, "Return, after a click as before one");
        click("typecase-welcome-back", cx);
        cx.simulate_keystrokes("enter");
        draw(cx);
        assert_eq!(step(&frame, cx), 1);
    }

    #[gpui_kit::test]
    fn a_step_can_be_shown_from_code(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        assert!(cx.update(|_, cx| frame.update(cx, |frame, cx| frame.show(2, cx))));
        assert!(!cx.update(|_, cx| frame.update(cx, |frame, cx| frame.show(3, cx))));
        draw(cx);
        assert_eq!(step(&frame, cx), 2);
    }

    #[gpui_kit::test]
    fn done_at_the_last_step_says_so_and_closes_the_window(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        let done = Rc::new(Cell::new(false));
        let heard = done.clone();
        cx.update(|_, cx| {
            cx.subscribe(&frame, move |_, event: &WelcomeEvent, _| {
                heard.set(*event == WelcomeEvent::Done);
            })
            .detach();
        });
        cx.update(|_, cx| frame.update(cx, |frame, cx| frame.show(2, cx)));
        draw(cx);
        let next = cx.update(|window, _| window.find("typecase-welcome-next").bounds());
        cx.simulate_click(next.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(done.get());
        assert!(cx.windows().is_empty(), "the window closed");
    }

    #[gpui_kit::test]
    fn the_key_list_shows_the_keymaps_keys_and_written_ones(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        cx.update(|_, cx| frame.update(cx, |frame, cx| frame.show(1, cx)));
        draw(cx);
        for key in ["kbd:cmd-k", "kbd:space", "kbd:f", "kbd:s"] {
            assert!(cx.debug_bounds(key).is_some(), "{key}");
        }
    }

    #[gpui_kit::test]
    fn asking_for_the_window_again_brings_back_the_one_open(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
        });
        let first = cx.update(|cx| super::open_window("Welcome", steps(), cx).unwrap());
        let again = cx.update(|cx| super::open_window("Welcome", steps(), cx).unwrap());
        assert_eq!(first.entity_id(), again.entity_id());
        assert_eq!(cx.windows().len(), 1);
    }
}
