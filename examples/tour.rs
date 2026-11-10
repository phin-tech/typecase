//! A pretend notes app with a tour, for trying `typecase::tour` out: `cargo run --example tour`.
//!
//! The tour shows each way a step can go: a card in the middle, steps pointing at something by name with Next, one
//! that goes on when New is clicked, one that waits for the app to say a note was starred (click the star or press
//! S), one pointing at a fixed area of the window, the status bar as it is at the window's first size, and one
//! that waits as a pulsing dot until it's clicked. The Look button in the title bar goes through the ways it can
//! look: plain, drawn by hand, a highlighter, the app's own colours, and a card of the app's own. L does the same
//! while the tour runs, and with the highlighter, 1 to 5 or the swatches choose its colour.

use gpui_kit::base::Placement;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, TitleBar, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use typecase::theme;
use typecase::tour::{Card, Step, Tour, TourEvent, TourStyle, TourTargetExt as _};

const WIDTH: f32 = 900.;
const HEIGHT: f32 = 600.;
const STATUS: f32 = 28.;
const LOOKS: [&str; 5] = [
    "Plain",
    "Hand-drawn",
    "Highlighter",
    "Own colours",
    "Own card",
];
const HIGHLIGHTER: usize = 2;

/// The highlighter's colours to choose from, solid: the tour makes them see-through.
fn highlights() -> [(&'static str, Hsla); 5] {
    [
        ("yellow", hsla(54. / 360., 1., 0.55, 1.)),
        ("pink", hsla(330. / 360., 1., 0.65, 1.)),
        ("green", hsla(110. / 360., 0.8, 0.55, 1.)),
        ("blue", hsla(195. / 360., 1., 0.6, 1.)),
        ("orange", hsla(28. / 360., 1., 0.55, 1.)),
    ]
}

struct Note {
    title: SharedString,
    body: SharedString,
    starred: bool,
}

struct Notes {
    notes: Vec<Note>,
    selected: usize,
    status: SharedString,
    tour: Entity<Tour>,
    /// Which of `LOOKS` the tour has.
    look: usize,
    /// Which of `highlights()` the highlighter has.
    highlight: usize,
    focus: FocusHandle,
    _subscription: Subscription,
}

fn steps() -> Vec<Step> {
    vec![
        Step::new(
            "Welcome to Notes",
            "A quick look around. Use Next, or Return and the arrow keys; Escape ends it.",
        ),
        Step::new("Your notes", "Everything you've written, newest last.")
            .on("sidebar")
            .placement(Placement::Right),
        Step::new("Make one", "Click New to make a note. The tour goes on when you do.")
            .on("new")
            .advance_on_click(),
        Step::new("There it is", "The note you're on is highlighted in the list.")
            .on("selected")
            .placement(Placement::Right),
        Step::new(
            "Star it",
            "Click the star, or press S. Either way the app tells the tour, and it goes on.",
        )
        .on("star")
        .until("starred"),
        Step::new("Reading", "The note you're on, in full. You can scroll it while this shows.")
            .on("editor")
            .placement(Placement::Left)
            .interactive(),
        Step::new(
            "A fixed area",
            "This step points at part of the window rather than something named: the status bar, where it was at \
             the window's first size.",
        )
        .area(Bounds::new(
            point(px(0.), px(HEIGHT - STATUS)),
            size(px(WIDTH), px(STATUS)),
        ))
        .placement(Placement::Top)
        .padding(px(0.)),
        Step::new(
            "Again any time",
            "Take the tour again from here. This step waited as a pulsing dot until you clicked it, or pressed Return.",
        )
        .on("tour")
        .beacon(),
    ]
}

impl Notes {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tour = cx.new(|cx| Tour::new(steps(), cx));
        let subscription = cx.subscribe_in(&tour, window, |this, _, event, window, cx| {
            this.status = match event {
                TourEvent::Shown(at) => format!("Tour: step {}", at + 1).into(),
                TourEvent::Done => "Tour done".into(),
                TourEvent::Skipped(at) => format!("Tour skipped at step {}", at + 1).into(),
            };
            if !matches!(event, TourEvent::Shown(_)) {
                this.focus.focus(window, cx);
            }
            cx.notify();
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // At the first launch, as an app would, once it's drawn so its targets are there.
        cx.defer_in(window, |this, window, cx| this.start_tour(window, cx));
        Self {
            notes: vec![
                note("Groceries", "Eggs, oat milk, coffee, lemons."),
                note(
                    "Book ideas",
                    "A lighthouse keeper who answers letters meant for someone else.",
                ),
                note("Trip", "Train at 9:14. Pack the charger this time."),
            ],
            selected: 0,
            status: "Ready".into(),
            tour,
            look: 0,
            highlight: 0,
            focus,
            _subscription: subscription,
        }
    }

    fn start_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tour.update(cx, |tour, cx| tour.start(window, cx));
    }

    /// The tour's next look, in place, so a step can be seen in each.
    fn next_look(&mut self, cx: &mut Context<Self>) {
        self.look = (self.look + 1) % LOOKS.len();
        self.apply_look(cx);
    }

    fn choose_highlight(&mut self, highlight: usize, cx: &mut Context<Self>) {
        self.highlight = highlight;
        self.apply_look(cx);
    }

    fn apply_look(&mut self, cx: &mut Context<Self>) {
        let look = self.look;
        let highlight = highlights()[self.highlight].1;
        self.tour.update(cx, |tour, cx| {
            let style = match look {
                1 => TourStyle::hand_drawn(),
                HIGHLIGHTER => TourStyle::highlighter().highlight(highlight),
                3 => TourStyle::default()
                    .dim(hsla(222. / 360., 0.45, 0.1, 0.7))
                    .ring(hsla(150. / 360., 0.65, 0.5, 1.))
                    .ring_width(px(3.))
                    .ring_radius(px(14.))
                    .gap(px(16.))
                    .card_width(px(300.))
                    .card_background(hsla(222. / 360., 0.3, 0.15, 1.))
                    .card_foreground(hsla(0., 0., 0.95, 1.))
                    .card_muted(hsla(150. / 360., 0.4, 0.7, 1.))
                    .card_border(hsla(150. / 360., 0.65, 0.5, 1.))
                    .card_radius(px(16.))
                    .accent(hsla(150. / 360., 0.65, 0.5, 1.))
                    .font("Avenir Next"),
                4 => TourStyle::default().arrow(true).gap(px(36.)),
                _ => TourStyle::default(),
            };
            tour.set_style(style, cx);
            if look == 4 {
                tour.set_card(own_card, cx);
            } else {
                tour.clear_card(cx);
            }
        });
        cx.notify();
    }

    fn new_note(&mut self, cx: &mut Context<Self>) {
        let n = self.notes.len() + 1;
        self.notes
            .push(note(format!("Untitled {n}"), "Nothing here yet."));
        self.selected = self.notes.len() - 1;
        cx.notify();
    }

    fn toggle_star(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = &mut self.notes[self.selected];
        note.starred = !note.starred;
        if note.starred {
            self.tour
                .update(cx, |tour, cx| tour.signal("starred", window, cx));
        }
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        // The tour doesn't take these, so they reach here while it runs, and its look can change under it.
        match event.keystroke.key.as_str() {
            "s" => self.toggle_star(window, cx),
            "l" => self.next_look(cx),
            key @ ("1" | "2" | "3" | "4" | "5") if self.look == HIGHLIGHTER => {
                self.choose_highlight(key.parse::<usize>().unwrap_or(1) - 1, cx)
            }
            _ => {}
        }
    }
}

/// A card of the app's own: a dark strip with the step's words and round buttons.
fn own_card(card: &Card, _: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let ink = hsla(45. / 360., 0.95, 0.6, 1.);
    let round = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(ink)
            .text_color(ink)
            .cursor_pointer()
            .child(label)
    };
    let (back, next, skip) = (card.clone(), card.clone(), card.clone());
    h_flex()
        .w(px(420.))
        .gap_3()
        .p_3()
        .rounded_full()
        .bg(hsla(0., 0., 0.08, 1.))
        .text_color(hsla(0., 0., 0.92, 1.))
        .shadow_lg()
        .child(
            div()
                .size(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(ink)
                .text_color(hsla(0., 0., 0.08, 1.))
                .font_semibold()
                .child(format!("{}", card.at + 1)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().font_semibold().child(card.title.clone()))
                .child(div().text_xs().child(card.body.clone())),
        )
        .when(card.at > 0, |strip| {
            strip.child(round("own-back", "←").on_click(move |_, window, cx| back.back(window, cx)))
        })
        .when(card.advance == typecase::tour::Advance::Next, |strip| {
            strip.child(round("own-next", "→").on_click(move |_, window, cx| next.next(window, cx)))
        })
        .child(round("own-skip", "×").on_click(move |_, _, cx| skip.skip(cx)))
}

fn note(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Note {
    Note {
        title: title.into(),
        body: body.into(),
        starred: false,
    }
}

impl Render for Notes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, foreground, muted, border, sidebar, active) = (
            theme.background,
            theme.foreground,
            theme.muted_foreground,
            theme.border,
            theme.sidebar,
            theme.list_active,
        );
        let selected = &self.notes[self.selected];
        let star = if selected.starred {
            "★ Starred"
        } else {
            "☆ Star"
        };

        let rows = self.notes.iter().enumerate().map(|(at, each)| {
            div()
                .id(("note", at))
                .px_3()
                .py_2()
                .rounded_md()
                .when(at == self.selected, |row| {
                    row.bg(active).tour_target("selected")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = at;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().child(each.title.clone()))
                        .when(each.starred, |row| row.child("★")),
                )
        });

        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .bg(background)
            .text_color(foreground)
            .child(
                TitleBar::new().child(
                    h_flex()
                        .w_full()
                        .pr_2()
                        .justify_between()
                        .child("Notes")
                        .child(
                            h_flex()
                                .gap_1()
                                .when(self.look == HIGHLIGHTER, |bar| {
                                    bar.child(h_flex().gap_1p5().pr_2().children(
                                        highlights().into_iter().enumerate().map(
                                            |(at, (name, color))| {
                                                div()
                                                    .id(name)
                                                    .size(px(16.))
                                                    .rounded_full()
                                                    .bg(color)
                                                    .cursor_pointer()
                                                    .border_2()
                                                    .border_color(if at == self.highlight {
                                                        foreground
                                                    } else {
                                                        color
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.choose_highlight(at, cx)
                                                    }))
                                            },
                                        ),
                                    ))
                                })
                                .child(
                                    Button::new("look")
                                        .ghost()
                                        .small()
                                        .label(format!("Look: {}", LOOKS[self.look]))
                                        .on_click(cx.listener(|this, _, _, cx| this.next_look(cx))),
                                )
                                .child(
                                    div().tour_target("tour").child(
                                        Button::new("tour")
                                            .ghost()
                                            .small()
                                            .label("Take the Tour")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.start_tour(window, cx)
                                            })),
                                    ),
                                ),
                        ),
                ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .w(px(240.))
                            .h_full()
                            .p_2()
                            .gap_1()
                            .bg(sidebar)
                            .border_r_1()
                            .border_color(border)
                            .tour_target("sidebar")
                            .child(
                                h_flex()
                                    .pb_2()
                                    .gap_2()
                                    .child(div().tour_target("new").child(
                                        Button::new("new").primary().small().label("New").on_click(
                                            cx.listener(|this, _, _, cx| this.new_note(cx)),
                                        ),
                                    ))
                                    .child(div().tour_target("star").child(
                                        Button::new("star").outline().small().label(star).on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.toggle_star(window, cx)
                                            }),
                                        ),
                                    )),
                            )
                            .children(rows),
                    )
                    .child(
                        v_flex()
                            .id("editor")
                            .flex_1()
                            .h_full()
                            .p_6()
                            .gap_3()
                            .overflow_y_scroll()
                            .tour_target("editor")
                            .child(
                                div()
                                    .text_2xl()
                                    .font_semibold()
                                    .child(selected.title.clone()),
                            )
                            .child(selected.body.clone())
                            .children((1..=30).map(|line| {
                                div()
                                    .text_color(muted)
                                    .child(format!("Line {line} of the note, to scroll through."))
                            })),
                    ),
            )
            .child(
                h_flex()
                    .h(px(STATUS))
                    .flex_none()
                    .px_3()
                    .border_t_1()
                    .border_color(border)
                    .text_xs()
                    .text_color(muted)
                    .justify_between()
                    .child(self.status.clone())
                    .child(if self.look == HIGHLIGHTER {
                        "L: next look · 1–5: highlighter colour"
                    } else {
                        "L: next look"
                    }),
            )
            // Last, so it's over the rest.
            .child(self.tour.clone())
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(WIDTH), px(HEIGHT)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Notes".into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        // With the driver, a script runs the tour in a hidden window: see examples/tour.script.
        #[cfg(feature = "driver")]
        let driven = std::env::var("TYPECASE_DRIVER_SOCKET").ok();
        #[cfg(feature = "driver")]
        let options = WindowOptions {
            show: driven.is_none(),
            focus: driven.is_none(),
            ..options
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Notes::new(window, cx))
        })
        .expect("the window opens");
        #[cfg(feature = "driver")]
        if let Some(socket) = driven {
            typecase::driver::serve(socket, cx).expect("the driver listens");
            return;
        }
        cx.activate(true);
    });
}
