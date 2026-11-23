//! A tour: a few steps that each point at a part of the window, dimming the rest, with a card beside it saying what
//! it's for. Ideas from driver.js and React Joyride, drawn with gpui-kit's parts.
//!
//! The app marks what a step can point at with [`TourTargetExt::tour_target`], by a name of its own, and gives each
//! [`Step`] the name it points at ([`Step::on`]), an area of the window ([`Step::area`]), or neither, for a card in the
//! middle of the window. A name that isn't drawn when its step comes is shown in the middle, too.
//!
//! A step goes on to the next in one of three ways:
//!
//! - **Next**, the card's button, or Return or →. The way unless the step says otherwise. ← goes back.
//! - **A click on what it points at** ([`Step::advance_on_click`]), which still reaches it.
//! - **A signal from the app** ([`Step::until`]): the app calls [`Tour::signal`] when the person has done what the
//!   step asks, such as typing a name or starring a note, however they did it.
//!
//! The last two let clicks through to what the step points at, and [`Step::interactive`] does for a Next step. The
//! rest of the window is the tour's while it runs: a click on the dimmed part does nothing. Escape or Skip ends it.
//!
//! The [`Tour`] is a view the app draws as a child of its window's view, last, so it's over the rest. Whether to start
//! it, and remembering that it was seen, are the app's.
//!
//! ```ignore
//! let tour = cx.new(|cx| Tour::new(vec![
//!     Step::new("Welcome", "A quick look around."),
//!     Step::new("Your notes", "Everything you've written.").on("sidebar").placement(Placement::Right),
//!     Step::new("Make one", "Click New.").on("new").advance_on_click(),
//!     Step::new("Star it", "Press S or click the star.").on("star").until("starred"),
//! ], cx));
//! tour.update(cx, |tour, cx| tour.start(window, cx));
//! // Drawing: `.child(div().child("New").tour_target("new"))`, and last, `.child(self.tour.clone())`.
//! // Where a note is starred: `self.tour.update(cx, |tour, cx| tour.signal("starred", window, cx));`
//! ```
//!
//! A step can wait as a pulsing dot on what it points at ([`Step::beacon`]), with the window left as it is, until
//! the dot's clicked or Return pressed, as Joyride's beacons do. [`beacon`] is the dot on its own, for a hint.
//!
//! How it looks is a [`TourStyle`]: the dimming, the ring, the card's colours, size and type, from the theme unless
//! it says otherwise, and a [`Look`], plain or drawn by hand with an arrow to what each step is about. For a card of
//! the app's own, [`Tour::with_card`] draws it from a [`Card`], and the tour still places it.
//!
//! Where a target is comes from its last frame, so a step follows it as it moves, a frame behind. A target in a cached
//! view, or in a popup drawn over the tour, isn't seen.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

mod beacon;
mod sketch;
mod style;

pub use beacon::{Beacon, beacon};
pub use style::{Look, TourStyle};

use gpui_kit::base::{ElementExt as _, Placement, Positioner, ResolvedPosition};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Above the app's dialogs (10 and up), below popups (100), so a menu opened during a step shows.
const PRIORITY: usize = 50;
/// How far the dimming stays from what a step points at, unless the step says otherwise.
const PADDING: Pixels = px(6.);

/// What a step points at.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    /// Nothing: the card's in the middle of the window.
    Center,
    /// What the app drew with [`TourTargetExt::tour_target`] by this name.
    Named(SharedString),
    /// This part of the window.
    Area(Bounds<Pixels>),
}

/// How a step goes on to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Advance {
    /// Next, Return or →.
    Next,
    /// A click on what the step points at.
    Click,
    /// [`Tour::signal`] with this name.
    Signal(SharedString),
}

/// One step of a [`Tour`].
#[derive(Clone, Debug)]
pub struct Step {
    title: SharedString,
    body: SharedString,
    target: Target,
    placement: Placement,
    padding: Pixels,
    advance: Advance,
    interactive: bool,
    beacon: bool,
    aside: bool,
}

impl Step {
    /// A step in the middle of the window, going on with Next.
    pub fn new(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            target: Target::Center,
            placement: Placement::Bottom,
            padding: PADDING,
            advance: Advance::Next,
            interactive: false,
            beacon: false,
            aside: false,
        }
    }

    /// Points at what the app drew with `.tour_target(name)`.
    pub fn on(mut self, name: impl Into<SharedString>) -> Self {
        self.target = Target::Named(name.into());
        self
    }

    /// Points at this part of the window, in window coordinates.
    pub fn area(mut self, bounds: Bounds<Pixels>) -> Self {
        self.target = Target::Area(bounds);
        self
    }

    /// Which side of what it points at the card goes on, if there's room: below unless this says otherwise.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// How far the dimming stays from what the step points at: 6px unless this says otherwise.
    pub fn padding(mut self, padding: Pixels) -> Self {
        self.padding = padding;
        self
    }

    /// Waits as a pulsing dot on what the step points at, leaving the window as it is, until the dot's clicked or
    /// Return pressed; then it's shown as any step is. A step pointing at nothing, or at a name not drawn, opens
    /// straight away.
    pub fn beacon(mut self) -> Self {
        self.beacon = true;
        self
    }

    /// Waits beside the window rather than over it: its card in a corner of the window, nothing dimmed and nothing
    /// pointed at, and the keyboard left where it was, so the whole window is the person's to use. For a step that
    /// asks for something that takes a while, such as signing in or filling in a form. It goes on as the step says,
    /// usually [`Step::until`]; the card's Back and Skip still work, and [`TourStyle::aside_inset`] says which corner.
    pub fn aside(mut self) -> Self {
        self.aside = true;
        self
    }

    /// Lets clicks through to what the step points at, while it still goes on with Next.
    pub fn interactive(mut self) -> Self {
        self.interactive = true;
        self
    }

    /// Goes on when what the step points at is clicked. The click still reaches it.
    pub fn advance_on_click(mut self) -> Self {
        self.advance = Advance::Click;
        self.interactive = true;
        self
    }

    /// Goes on when the app calls [`Tour::signal`] with `signal`. Clicks reach what the step points at.
    pub fn until(mut self, signal: impl Into<SharedString>) -> Self {
        self.advance = Advance::Signal(signal.into());
        self.interactive = true;
        self
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    pub fn advance(&self) -> &Advance {
        &self.advance
    }
}

/// What a [`Tour`] says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TourEvent {
    /// Step `at`, from 0, is shown.
    Shown(usize),
    /// Gone on from the last step.
    Done,
    /// Ended at step `at` by Escape or Skip, or by [`Tour::stop`].
    Skipped(usize),
}

/// Where each window's targets were drawn this frame, by name.
#[derive(Default)]
struct Targets(HashMap<WindowId, HashMap<SharedString, Bounds<Pixels>>>);

impl Global for Targets {}

/// Marks an element as something a [`Step`] can point at by name.
pub trait TourTargetExt: ParentElement + Sized {
    /// Something a step can point at with `.on(name)`. Names are the app's, one element each in a window.
    fn tour_target(self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        self.on_prepaint(move |bounds, window, cx| {
            let window = window.window_handle().window_id();
            cx.default_global::<Targets>()
                .0
                .entry(window)
                .or_default()
                .insert(name, bounds);
        })
    }
}

impl<T: ParentElement> TourTargetExt for T {}

/// Where the shown step's target was last drawn, or that it wasn't.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    at: usize,
    bounds: Option<Bounds<Pixels>>,
}

/// What a card of the app's own draws, from [`Tour::with_card`]: the step, where the tour is, and its buttons'
/// doings. It's cheap to clone, for a button's click to keep.
#[derive(Clone)]
pub struct Card {
    pub title: SharedString,
    pub body: SharedString,
    /// The step shown, from 0.
    pub at: usize,
    /// How many steps there are.
    pub count: usize,
    /// How the step goes on: a card offers Next only for [`Advance::Next`].
    pub advance: Advance,
    /// Whether the step waits beside the window, its card in a corner ([`Step::aside`]).
    pub aside: bool,
    tour: WeakEntity<Tour>,
}

impl Card {
    pub fn is_last(&self) -> bool {
        self.at + 1 == self.count
    }

    /// What Next does.
    pub fn next(&self, window: &mut Window, cx: &mut App) {
        self.tour.update(cx, |tour, cx| tour.next(window, cx)).ok();
    }

    /// What Back does.
    pub fn back(&self, window: &mut Window, cx: &mut App) {
        self.tour.update(cx, |tour, cx| tour.back(window, cx)).ok();
    }

    /// What Skip does.
    pub fn skip(&self, cx: &mut App) {
        self.tour.update(cx, |tour, cx| tour.stop(cx)).ok();
    }
}

type DrawCard = Rc<dyn Fn(&Card, &mut Window, &mut App) -> AnyElement>;

/// The tour: its steps, and which is shown, if it's running. See the [module](self).
pub struct Tour {
    steps: Vec<Step>,
    at: Option<usize>,
    focus: FocusHandle,
    seen: Rc<Cell<Option<Seen>>>,
    style: TourStyle,
    draw_card: Option<DrawCard>,
    /// Whether the step's card is shown, or only its beacon.
    opened: bool,
}

impl EventEmitter<TourEvent> for Tour {}

impl Tour {
    /// A tour of `steps`, not yet running.
    pub fn new(steps: Vec<Step>, cx: &mut Context<Self>) -> Self {
        Self {
            steps,
            at: None,
            focus: cx.focus_handle(),
            seen: Rc::new(Cell::new(None)),
            style: TourStyle::default(),
            draw_card: None,
            opened: false,
        }
    }

    /// Looks as `style` says.
    pub fn with_style(mut self, style: TourStyle) -> Self {
        self.style = style;
        self
    }

    /// Draws each step's card with `draw`, in place of the tour's own. The tour still places it beside what the
    /// step points at, and the hand-drawn look's arrow still points from it; the buttons are the card's, through
    /// [`Card::next`], [`Card::back`] and [`Card::skip`]. Return, the arrows and Escape still work.
    pub fn with_card<E: IntoElement>(
        mut self,
        draw: impl Fn(&Card, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.draw_card = Some(Rc::new(move |card, window, cx| {
            draw(card, window, cx).into_any_element()
        }));
        self
    }

    /// Looks as `style` says from now on.
    pub fn set_style(&mut self, style: TourStyle, cx: &mut Context<Self>) {
        self.style = style;
        cx.notify();
    }

    /// Draws cards with `draw` from now on, as [`Tour::with_card`] does.
    pub fn set_card<E: IntoElement>(
        &mut self,
        draw: impl Fn(&Card, &mut Window, &mut App) -> E + 'static,
        cx: &mut Context<Self>,
    ) {
        self.draw_card = Some(Rc::new(move |card, window, cx| {
            draw(card, window, cx).into_any_element()
        }));
        cx.notify();
    }

    /// Draws the tour's own cards again.
    pub fn clear_card(&mut self, cx: &mut Context<Self>) {
        self.draw_card = None;
        cx.notify();
    }

    pub fn style(&self) -> &TourStyle {
        &self.style
    }

    /// Starts at the first step, or again from it.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What was drawn while the tour wasn't running may not be drawn now.
        let id = window.window_handle().window_id();
        cx.default_global::<Targets>().0.remove(&id);
        self.show(0, window, cx);
    }

    /// Shows step `at`, from 0, returning whether there is one.
    pub fn show(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if at >= self.steps.len() {
            return false;
        }
        self.at = Some(at);
        self.opened = !self.steps[at].beacon;
        // A step aside leaves the keyboard where it is, which the step usually put somewhere, such as a form's field.
        if !self.steps[at].aside {
            self.focus.focus(window, cx);
        }
        cx.emit(TourEvent::Shown(at));
        cx.notify();
        true
    }

    /// The next step, or after the last, [`TourEvent::Done`].
    pub fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.at else { return };
        if !self.show(at + 1, window, cx) {
            self.at = None;
            cx.emit(TourEvent::Done);
            cx.notify();
        }
    }

    /// The step before, if there is one.
    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.at.filter(|at| *at > 0) {
            self.show(at - 1, window, cx);
        }
    }

    /// Ends the tour where it is, saying [`TourEvent::Skipped`].
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.at.take() {
            cx.emit(TourEvent::Skipped(at));
            cx.notify();
        }
    }

    /// The person did `signal`: if the step shown waits for it, the tour goes on. Says whether it did.
    pub fn signal(&mut self, signal: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let waiting = self
            .shown()
            .is_some_and(|step| matches!(&step.advance, Advance::Signal(name) if name == signal));
        if waiting {
            self.next(window, cx);
        }
        waiting
    }

    /// Shows the card of a step waiting as a beacon.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.at.is_some() && !self.opened {
            self.opened = true;
            cx.notify();
        }
    }

    /// Whether the step shown waits beside the window ([`Step::aside`]), leaving the keyboard to the app.
    pub fn is_aside(&self) -> bool {
        self.shown().is_some_and(|step| step.aside)
    }

    /// Whether the step shown waits as a beacon, not yet opened.
    pub fn is_waiting(&self) -> bool {
        self.at.is_some() && !self.opened
    }

    /// Which step is shown, from 0, while the tour runs.
    pub fn step(&self) -> Option<usize> {
        self.at
    }

    pub fn is_running(&self) -> bool {
        self.at.is_some()
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    fn shown(&self) -> Option<&Step> {
        self.at.and_then(|at| self.steps.get(at))
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.shown() else { return };
        let modified = event.keystroke.modifiers.modified();
        if !self.opened {
            match event.keystroke.key.as_str() {
                "escape" if !modified => self.stop(cx),
                "enter" if !modified => self.open(cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if !modified => self.stop(cx),
            "enter" | "right" if !modified && step.advance == Advance::Next => {
                self.next(window, cx);
            }
            "left" if !modified => self.back(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The card: the step's title and what it says, how far along the tour is, and its buttons. Or the app's own.
    fn card(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let step = &self.steps[at];
        let count = self.steps.len();
        let frame = div()
            .id("typecase-tour-card")
            .debug_selector(|| "typecase-tour-card".into());
        if let Some(draw) = &self.draw_card {
            let card = Card {
                title: step.title.clone(),
                body: step.body.clone(),
                at,
                count,
                advance: step.advance.clone(),
                aside: step.aside,
                tour: cx.entity().downgrade(),
            };
            return frame.child(draw(&card, window, cx));
        }

        let style = &self.style;
        let theme = cx.theme();
        let background = style.card_background.unwrap_or(theme.popover);
        let foreground = style.card_foreground.unwrap_or(theme.popover_foreground);
        let muted = style.card_muted.unwrap_or(theme.muted_foreground);
        let border = style.card_border.unwrap_or(theme.border);
        let ink = style.ring.unwrap_or(theme.ring);
        let drawn = style.look != Look::Plain;
        let seed = seed(at);
        let last = at + 1 == count;

        let skip = if last { "Close" } else { "Skip" };
        let next = if last { "Done" } else { "Next" };
        let (skip, back, next) = if drawn {
            (
                sketched("typecase-tour-skip", skip, Mark::None, seed + 1).text_color(muted),
                sketched(
                    "typecase-tour-back",
                    "Back",
                    Mark::Box(foreground),
                    seed + 2,
                ),
                if style.look == Look::Highlighter {
                    sketched(
                        "typecase-tour-next",
                        next,
                        Mark::Swipe(style.highlight_ink()),
                        seed + 3,
                    )
                } else {
                    sketched("typecase-tour-next", next, Mark::Box(ink), seed + 3).text_color(ink)
                },
            )
        } else {
            // The tour's own, in gpui-kit's shapes, so they take the card's colours.
            let (accent, on_accent) = match style.accent {
                Some(accent) => (accent, background),
                None => (theme.primary, theme.primary_foreground),
            };
            (
                plain("typecase-tour-skip", skip).text_color(muted),
                plain("typecase-tour-back", "Back")
                    .border_1()
                    .border_color(border),
                plain("typecase-tour-next", next)
                    .bg(accent)
                    .text_color(on_accent),
            )
        };

        frame
            .w(style.card_width)
            .p_4()
            .gap_2()
            .flex()
            .flex_col()
            .rounded(style.card_radius)
            .bg(background)
            .text_color(foreground)
            .when_some(style.font.clone(), |card, font| card.font_family(font))
            .map(|card| {
                if drawn {
                    // The edge drawn over the card, as a pen would after.
                    card.shadow_md().child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                sketch::paint_box(
                                    bounds.dilate(px(-2.)),
                                    foreground,
                                    px(1.6),
                                    seed,
                                    window,
                                );
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                } else {
                    card.border_1().border_color(border).shadow_lg()
                }
            })
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        div()
                            .font_semibold()
                            .when(drawn, |title| title.text_lg())
                            .child(step.title.clone()),
                    )
                    .when(count > 1, |header| {
                        header.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("{} of {count}", at + 1)),
                        )
                    }),
            )
            .child(
                div()
                    .map(|body| {
                        if drawn {
                            body.text_base()
                        } else {
                            body.text_sm()
                        }
                    })
                    .child(step.body.clone()),
            )
            .child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .child(skip.on_click(cx.listener(|this, _, _, cx| this.stop(cx))))
                    .child(div().flex_1())
                    .when(at > 0, |footer| {
                        footer.child(
                            back.on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                        )
                    })
                    .when(step.advance == Advance::Next, |footer| {
                        footer.child(
                            next.on_click(cx.listener(|this, _, window, cx| this.next(window, cx))),
                        )
                    }),
            )
    }
}

/// How a step's lines wobble: the same each frame, different from step to step.
fn seed(at: usize) -> u64 {
    at as u64 * 31 + 7
}

/// A plain button: its label, small, in a rounded box for the caller to colour.
fn plain(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .px_2p5()
        .py_1()
        .rounded_md()
        .text_sm()
        .cursor_pointer()
        .hover(|button| button.opacity(0.85))
        .child(label)
}

/// What a hand-drawn button's label is marked with.
enum Mark {
    None,
    /// Boxed by hand in this colour.
    Box(Hsla),
    /// Swiped with a highlighter in this colour.
    Swipe(Hsla),
}

/// A hand-drawn button: its label, marked as `mark` says. Skip has no mark.
fn sketched(id: &'static str, label: &'static str, mark: Mark, seed: u64) -> Stateful<Div> {
    let paint = move |bounds: Bounds<Pixels>, window: &mut Window| match mark {
        Mark::None => {}
        Mark::Box(ink) => sketch::paint_box(bounds, ink, px(1.4), seed, window),
        Mark::Swipe(ink) => sketch::paint_highlight(bounds.dilate(px(-4.)), ink, seed, window),
    };
    div()
        .id(id)
        .debug_selector(move || id.into())
        .relative()
        .px_3()
        .py_1()
        .cursor_pointer()
        // Under the label, as a highlighter's swipe is under what it marks.
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| paint(bounds, window),
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .child(div().relative().child(label))
}

/// Where an arrow from a card placed at `card` to `hole` starts and ends: from the middle of the card's side facing
/// the hole, as near the hole as it can, to just short of the hole's edge.
fn arrow_ends(card: ResolvedPosition, hole: Bounds<Pixels>) -> (Point<Pixels>, Point<Pixels>) {
    let card_bounds = card.bounds;
    let clamp = |value: Pixels, low: Pixels, high: Pixels| value.max(low).min(high.max(low));
    let inset = px(24.);
    let gap = px(6.);
    let across = clamp(
        hole.center().x,
        card_bounds.left() + inset,
        card_bounds.right() - inset,
    );
    let down = clamp(
        hole.center().y,
        card_bounds.top() + inset,
        card_bounds.bottom() - inset,
    );
    let to_x = clamp(across, hole.left() + px(8.), hole.right() - px(8.));
    let to_y = clamp(down, hole.top() + px(8.), hole.bottom() - px(8.));
    match card.placement.unwrap_or(Placement::Bottom) {
        Placement::Bottom => (
            point(across, card_bounds.top() - gap),
            point(to_x, hole.bottom() + gap),
        ),
        Placement::Top => (
            point(across, card_bounds.bottom() + gap),
            point(to_x, hole.top() - gap),
        ),
        Placement::Right => (
            point(card_bounds.left() - gap, down),
            point(hole.right() + gap, to_y),
        ),
        Placement::Left => (
            point(card_bounds.right() + gap, down),
            point(hole.left() - gap, to_y),
        ),
    }
}

/// An absolutely placed box over `bounds`, in the host's coordinates, which are the window's.
fn over(bounds: Bounds<Pixels>) -> Div {
    div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
}

impl Render for Tour {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(at) = self.at else {
            return div().into_any_element();
        };
        let step = self.steps[at].clone();
        let viewport = window.viewport_size();
        let screen = Bounds::new(point(px(0.), px(0.)), viewport);

        // Aside: only the card, in its corner, over a window left as it is.
        if step.aside {
            let inset = self.style.aside_inset;
            let card = self.card(at, window, cx).occlude();
            return deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .id("typecase-tour")
                        .debug_selector(|| "typecase-tour".into())
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(viewport.width)
                        .h(viewport.height)
                        .child(div().absolute().right(inset.x).bottom(inset.y).child(card)),
                ),
            )
            .with_priority(PRIORITY)
            .into_any_element();
        }

        // Where the step points, if it does: `None` with a name not yet looked for this step, so nothing's drawn
        // for a frame rather than the card in the wrong place.
        let seen = self.seen.get().filter(|seen| seen.at == at);
        let located = match &step.target {
            Target::Center => Some(None),
            Target::Area(bounds) => Some(Some(*bounds)),
            Target::Named(_) => seen.map(|seen| seen.bounds),
        };
        let hole = located
            .flatten()
            .map(|bounds| bounds.dilate(step.padding).intersect(&screen));

        // After the targets are drawn, and before the tour is, note where this step's target is, and draw again if
        // it has moved, appeared or gone.
        let watch = {
            let name = match &step.target {
                Target::Named(name) => Some(name.clone()),
                _ => None,
            };
            let seen = self.seen.clone();
            let tour = cx.entity().downgrade();
            canvas(
                move |_, window, cx| {
                    let id = window.window_handle().window_id();
                    let drawn = cx
                        .default_global::<Targets>()
                        .0
                        .remove(&id)
                        .unwrap_or_default();
                    let Some(name) = name else { return };
                    let now = Seen {
                        at,
                        bounds: drawn.get(&name).copied(),
                    };
                    if seen.get() != Some(now) {
                        seen.set(Some(now));
                        cx.defer(move |cx| {
                            tour.update(cx, |_, cx| cx.notify()).ok();
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        };

        let style = self.style.clone();
        let dim = style.dim;
        let ring = style.ring.unwrap_or(cx.theme().ring);
        let look = style.look;
        let seed = seed(at);
        // The arrow's in the ring's colour, or for a highlighter, in ink.
        let arrow_ink = match look {
            Look::Highlighter => style.card_foreground.unwrap_or(cx.theme().foreground),
            _ => ring,
        };
        let highlight = style.highlight_ink();
        let host = div()
            .id("typecase-tour")
            .debug_selector(|| "typecase-tour".into())
            .absolute()
            .top_0()
            .left_0()
            .w(viewport.width)
            .h(viewport.height)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(watch);

        // A step waiting as a beacon, on what it points at: the dot alone, at its top right corner.
        let waiting = !self.opened && step.beacon;
        if waiting && located.is_some() && hole.is_none() {
            // Nothing to point at: open straight away.
            self.opened = true;
        }
        let host = match (located, hole) {
            // Not yet looked for: a beacon's not shown, and anything else blocks the window, drawing nothing.
            (None, _) if waiting => host,
            (None, _) => host.child(over(screen).occlude()),
            (Some(_), Some(hole)) if waiting => {
                let half = beacon::SIZE / 2.;
                // Kept in the window, for a target at its edge.
                let corner = point(
                    (hole.right() - half)
                        .max(px(0.))
                        .min(viewport.width - beacon::SIZE),
                    (hole.top() - half)
                        .max(px(0.))
                        .min(viewport.height - beacon::SIZE),
                );
                host.child(
                    over(Bounds::new(corner, size(beacon::SIZE, beacon::SIZE)))
                        .id("typecase-tour-beacon")
                        .debug_selector(|| "typecase-tour-beacon".into())
                        .occlude()
                        .on_click(cx.listener(|this, _, _, cx| this.open(cx)))
                        .child(beacon(
                            ("typecase-tour-beacon-dot", at),
                            match look {
                                Look::Highlighter => style.highlight,
                                _ => ring,
                            },
                        )),
                )
            }
            // In the middle: the whole window dimmed, the card over it.
            (Some(_), None) => host.child(over(screen).occlude().bg(dim)).child(
                over(screen)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.card(at, window, cx).occlude()),
            ),
            // Pointing at something: dimmed around it, a ring on it, the card beside it.
            (Some(_), Some(hole)) => {
                let (left, top) = (hole.left(), hole.top());
                let (right, bottom) = (hole.right(), hole.bottom());
                let around = [
                    Bounds::from_corners(point(px(0.), px(0.)), point(viewport.width, top)),
                    Bounds::from_corners(
                        point(px(0.), bottom),
                        point(viewport.width, viewport.height),
                    ),
                    Bounds::from_corners(point(px(0.), top), point(left, bottom)),
                    Bounds::from_corners(point(right, top), point(viewport.width, bottom)),
                ];
                let opening = over(hole).id("typecase-tour-hole");
                let opening = match step.advance {
                    Advance::Click => {
                        opening.on_click(cx.listener(|this, _, window, cx| this.next(window, cx)))
                    }
                    _ if step.interactive => opening,
                    // Not the step's to click: nothing under the hole is, either.
                    _ => opening.occlude(),
                };
                // Where the card went, for the arrow from it.
                let placed: Rc<Cell<Option<ResolvedPosition>>> = Rc::new(Cell::new(None));
                let ring_part = match look {
                    Look::Plain => over(hole)
                        .rounded(style.ring_radius)
                        .border(style.ring_width)
                        .border_color(ring),
                    Look::HandDrawn => {
                        let width = style.ring_width;
                        over(hole).child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, _| {
                                    sketch::paint_box(
                                        bounds.dilate(px(2.)),
                                        ring,
                                        width,
                                        seed,
                                        window,
                                    );
                                },
                            )
                            .size_full(),
                        )
                    }
                    // Over the target itself, not the room round it, as a pen's swipe is.
                    Look::Highlighter => {
                        let padding = step.padding;
                        over(hole).child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, _| {
                                    sketch::paint_highlight(
                                        bounds.dilate(-padding),
                                        highlight,
                                        seed,
                                        window,
                                    );
                                },
                            )
                            .size_full(),
                        )
                    }
                };
                let arrow = style.arrow.then(|| {
                    let placed = placed.clone();
                    let width = style.ring_width;
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, _| {
                            if let Some(placed) = placed.get() {
                                let (from, to) = arrow_ends(placed, hole);
                                sketch::paint_arrow(from, to, arrow_ink, width, seed, window);
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                });
                host.children(around.into_iter().map(|part| over(part).occlude().bg(dim)))
                    .child(opening)
                    .child(ring_part)
                    .child(
                        Positioner::side(hole)
                            .placement(step.placement)
                            .offset(style.gap)
                            .margin(px(8.))
                            .occlude()
                            .on_position(move |position| placed.set(Some(position)))
                            .child(self.card(at, window, cx)),
                    )
                    .children(arrow)
            }
        };

        deferred(anchored().position(point(px(0.), px(0.))).child(host))
            .with_priority(PRIORITY)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui_kit::{
        AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers,
        ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, TestAppContext,
        VisualTestContext, Window, div, point, px,
    };

    use super::{Card, Step, Tour, TourEvent, TourStyle, TourTargetExt as _};

    /// An app with a button the tour can point at, counting its clicks.
    struct Host {
        tour: Entity<Tour>,
        clicks: Rc<Cell<usize>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            div()
                .size_full()
                .child(
                    div()
                        .id("button")
                        .debug_selector(|| "button".into())
                        .absolute()
                        .left(px(100.))
                        .top(px(100.))
                        .w(px(80.))
                        .h(px(30.))
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                        .tour_target("button"),
                )
                .child(self.tour.clone())
        }
    }

    type Said = Rc<RefCell<Vec<TourEvent>>>;

    /// A window running a tour of `steps`: what it says, the button's clicks, and the tour.
    fn run(
        steps: Vec<Step>,
        cx: &mut TestAppContext,
    ) -> (Said, Rc<Cell<usize>>, Entity<Tour>, &mut VisualTestContext) {
        run_with(steps, |tour| tour, cx)
    }

    /// As [`run`], with the tour made as `make` says.
    fn run_with(
        steps: Vec<Step>,
        make: impl FnOnce(Tour) -> Tour + 'static,
        cx: &mut TestAppContext,
    ) -> (Said, Rc<Cell<usize>>, Entity<Tour>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let said: Said = Rc::new(RefCell::new(vec![]));
        let heard = said.clone();
        let clicks = Rc::new(Cell::new(0));
        let counted = clicks.clone();
        let tour = Rc::new(RefCell::new(None));
        let kept = tour.clone();
        let (_, cx) = cx.add_window_view(move |window, cx: &mut Context<gpui_kit::base::Root>| {
            let tour = cx.new(|cx| make(Tour::new(steps, cx)));
            cx.subscribe(&tour, move |_, _, event: &TourEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach();
            *kept.borrow_mut() = Some(tour.clone());
            let host = cx.new(|_| Host {
                tour,
                clicks: counted,
            });
            gpui_kit::base::Root::new(host, window, cx)
        });
        let tour = tour.borrow_mut().take().expect("built");
        cx.run_until_parked();
        tour.update_in(cx, |tour, window, cx| tour.start(window, cx));
        cx.run_until_parked();
        (said, clicks, tour, cx)
    }

    fn step(tour: &Entity<Tour>, cx: &mut VisualTestContext) -> Option<usize> {
        tour.read_with(cx, |tour, _| tour.step())
    }

    #[gpui_kit::test]
    fn return_goes_on_and_escape_skips(cx: &mut TestAppContext) {
        let (said, _, tour, cx) = run(
            vec![
                Step::new("One", "first"),
                Step::new("Two", "second"),
                Step::new("Three", "third"),
            ],
            cx,
        );
        cx.simulate_keystrokes("enter right left");
        assert_eq!(step(&tour, cx), Some(1));
        cx.simulate_keystrokes("escape");
        assert_eq!(step(&tour, cx), None);
        assert_eq!(
            *said.borrow(),
            [
                TourEvent::Shown(0),
                TourEvent::Shown(1),
                TourEvent::Shown(2),
                TourEvent::Shown(1),
                TourEvent::Skipped(1)
            ]
        );
    }

    #[gpui_kit::test]
    fn after_the_last_its_done(cx: &mut TestAppContext) {
        let (said, _, tour, cx) = run(vec![Step::new("Only", "one")], cx);
        cx.simulate_keystrokes("enter");
        assert_eq!(step(&tour, cx), None);
        assert_eq!(*said.borrow(), [TourEvent::Shown(0), TourEvent::Done]);
    }

    #[gpui_kit::test]
    fn the_card_is_beside_its_target_and_the_target_isnt_clickable(cx: &mut TestAppContext) {
        let (_, clicks, tour, cx) = run(vec![Step::new("Button", "it").on("button")], cx);
        let card = cx
            .debug_bounds("typecase-tour-card")
            .expect("the card is shown");
        assert!(card.top() >= px(130.), "below the button: {card:?}");
        cx.simulate_click(point(px(140.), px(115.)), Modifiers::none());
        assert_eq!(clicks.get(), 0);
        assert_eq!(step(&tour, cx), Some(0));
    }

    #[gpui_kit::test]
    fn a_target_not_drawn_puts_the_card_in_the_middle(cx: &mut TestAppContext) {
        let (_, _, _, cx) = run(vec![Step::new("Gone", "nowhere").on("missing")], cx);
        let card = cx
            .debug_bounds("typecase-tour-card")
            .expect("the card is shown");
        let window = cx.update(|window, _| window.viewport_size());
        assert!(
            (card.center().x - window.width / 2.).abs() < px(1.),
            "centred: {card:?}"
        );
    }

    #[gpui_kit::test]
    fn a_click_on_the_target_goes_on_and_reaches_it(cx: &mut TestAppContext) {
        let (_, clicks, tour, cx) = run(
            vec![
                Step::new("Click", "it").on("button").advance_on_click(),
                Step::new("After", ""),
            ],
            cx,
        );
        assert!(
            cx.debug_bounds("typecase-tour-next").is_none(),
            "no Next to press"
        );
        cx.simulate_click(point(px(140.), px(115.)), Modifiers::none());
        assert_eq!(clicks.get(), 1);
        assert_eq!(step(&tour, cx), Some(1));
    }

    #[gpui_kit::test]
    fn a_click_on_the_dimmed_part_does_nothing(cx: &mut TestAppContext) {
        let (_, clicks, tour, cx) = run(
            vec![Step::new("Click", "it").on("button").advance_on_click()],
            cx,
        );
        cx.simulate_click(point(px(5.), px(5.)), Modifiers::none());
        assert_eq!(clicks.get(), 0);
        assert_eq!(step(&tour, cx), Some(0));
    }

    #[gpui_kit::test]
    fn a_step_aside_leaves_the_window_to_use_with_its_card_in_the_corner(cx: &mut TestAppContext) {
        let (said, clicks, tour, cx) = run(
            vec![
                Step::new("Sign in", "in the browser")
                    .until("signed-in")
                    .aside(),
                Step::new("After", ""),
            ],
            cx,
        );
        assert!(tour.read_with(cx, |tour, _| tour.is_aside()));
        let card = cx
            .debug_bounds("typecase-tour-card")
            .expect("the card is shown");
        let window = cx.update(|window, _| window.viewport_size());
        assert!(
            (window.width - card.right() - px(24.)).abs() < px(1.)
                && (window.height - card.bottom() - px(24.)).abs() < px(1.),
            "in the bottom right corner: {card:?} of {window:?}"
        );
        cx.simulate_click(point(px(140.), px(115.)), Modifiers::none());
        assert_eq!(clicks.get(), 1, "the window takes clicks");
        cx.simulate_keystrokes("enter");
        assert_eq!(step(&tour, cx), Some(0), "the keyboard isn't the tour's");
        tour.update_in(cx, |tour, window, cx| tour.signal("signed-in", window, cx));
        assert_eq!(step(&tour, cx), Some(1));
        assert!(!tour.read_with(cx, |tour, _| tour.is_aside()));
        assert_eq!(*said.borrow(), [TourEvent::Shown(0), TourEvent::Shown(1)]);
    }

    #[gpui_kit::test]
    fn a_step_asides_card_is_as_far_from_the_corner_as_the_style_says(cx: &mut TestAppContext) {
        let (_, _, _, cx) = run_with(
            vec![Step::new("Wait", "here").until("done").aside()],
            |tour| tour.with_style(TourStyle::default().aside_inset(px(10.), px(60.))),
            cx,
        );
        let card = cx
            .debug_bounds("typecase-tour-card")
            .expect("the card is shown");
        let window = cx.update(|window, _| window.viewport_size());
        assert!(
            (window.height - card.bottom() - px(60.)).abs() < px(1.),
            "raised: {card:?}"
        );
    }

    #[gpui_kit::test]
    fn a_step_waits_for_its_signal(cx: &mut TestAppContext) {
        let (said, clicks, tour, cx) = run(
            vec![
                Step::new("Star", "it").on("button").until("starred"),
                Step::new("After", ""),
            ],
            cx,
        );
        cx.simulate_keystrokes("enter");
        cx.simulate_click(point(px(140.), px(115.)), Modifiers::none());
        assert_eq!(clicks.get(), 1, "clicks reach the target");
        assert_eq!(
            step(&tour, cx),
            Some(0),
            "neither Return nor a click goes on"
        );
        let other = tour.update_in(cx, |tour, window, cx| tour.signal("other", window, cx));
        let starred = tour.update_in(cx, |tour, window, cx| tour.signal("starred", window, cx));
        assert!(!other && starred);
        assert_eq!(*said.borrow(), [TourEvent::Shown(0), TourEvent::Shown(1)]);
    }

    #[gpui_kit::test]
    fn a_beacon_waits_without_dimming_until_its_clicked(cx: &mut TestAppContext) {
        let (_, clicks, tour, cx) = run(vec![Step::new("Hint", "here").on("button").beacon()], cx);
        assert!(
            cx.debug_bounds("typecase-tour-card").is_none(),
            "only the dot"
        );
        let dot = cx
            .debug_bounds("typecase-tour-beacon")
            .expect("the dot is shown");
        assert!(
            dot.center().x > px(170.) && dot.center().y < px(110.),
            "at the top right: {dot:?}"
        );
        cx.simulate_click(point(px(5.), px(5.)), Modifiers::none());
        cx.simulate_click(point(px(130.), px(120.)), Modifiers::none());
        assert_eq!(clicks.get(), 1, "the window is the app's while it waits");
        cx.simulate_click(dot.center(), Modifiers::none());
        assert!(cx.debug_bounds("typecase-tour-card").is_some(), "opened");
        assert!(!tour.read_with(cx, |tour, _| tour.is_waiting()));
    }

    #[gpui_kit::test]
    fn return_opens_a_beacon_and_escape_skips_it(cx: &mut TestAppContext) {
        let (said, _, tour, cx) = run(
            vec![
                Step::new("Hint", "here").on("button").beacon(),
                Step::new("After", ""),
            ],
            cx,
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(step(&tour, cx), Some(0), "Return opens, it doesn't go on");
        assert!(cx.debug_bounds("typecase-tour-card").is_some());
        cx.simulate_keystrokes("enter");
        assert_eq!(step(&tour, cx), Some(1));
        tour.update_in(cx, |tour, window, cx| tour.show(0, window, cx));
        cx.simulate_keystrokes("escape");
        assert_eq!(said.borrow().last(), Some(&TourEvent::Skipped(0)));
    }

    #[gpui_kit::test]
    fn a_beacon_with_nothing_to_point_at_opens(cx: &mut TestAppContext) {
        let (_, _, _, cx) = run(vec![Step::new("Hint", "here").on("missing").beacon()], cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("typecase-tour-card").is_some());
    }

    #[gpui_kit::test]
    fn the_hand_drawn_buttons_work(cx: &mut TestAppContext) {
        let (_, _, tour, cx) = run_with(
            vec![Step::new("One", "").on("button"), Step::new("Two", "")],
            |tour| tour.with_style(TourStyle::hand_drawn()),
            cx,
        );
        let card = cx
            .debug_bounds("typecase-tour-card")
            .expect("the card is shown");
        assert!(
            card.top() >= px(130.) + px(40.),
            "room for the arrow: {card:?}"
        );
        let next = cx
            .debug_bounds("typecase-tour-next")
            .expect("Next is shown");
        cx.simulate_click(next.center(), Modifiers::none());
        assert_eq!(step(&tour, cx), Some(1));
        let skip = cx
            .debug_bounds("typecase-tour-skip")
            .expect("Close is shown");
        cx.simulate_click(skip.center(), Modifiers::none());
        assert_eq!(step(&tour, cx), None);
    }

    #[gpui_kit::test]
    fn an_apps_own_card_is_placed_and_drives_the_tour(cx: &mut TestAppContext) {
        let (_, _, tour, cx) = run_with(
            vec![Step::new("One", "").on("button"), Step::new("Two", "")],
            |tour| {
                tour.with_card(|card: &Card, _, _| {
                    let card = card.clone();
                    div()
                        .id("own-next")
                        .debug_selector(|| "own-next".into())
                        .w(px(100.))
                        .h(px(20.))
                        .child(card.title.clone())
                        .on_click(move |_, window, cx| card.next(window, cx))
                })
            },
            cx,
        );
        let own = cx
            .debug_bounds("own-next")
            .expect("the app's card is shown");
        assert!(own.top() >= px(130.), "below the button: {own:?}");
        cx.simulate_click(own.center(), Modifiers::none());
        assert_eq!(step(&tour, cx), Some(1));
    }
}
