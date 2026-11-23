# Adding a tour to an app

`typecase::tour` walks someone through a window a step at a time: each step dims the window but for what it points
at, marks it, and puts a card beside it saying what it's for. This is how to add one, from marking what the steps
point at to choosing how it looks. `cargo run --example tour` shows all of it in a pretend notes app.

## 1. Mark what the steps point at

Give each element a step can point at a name of the app's own with `.tour_target(name)`. It goes on anything that
takes children, so wrap one that doesn't, such as a gpui-kit `Button`, in a `div`:

```rust
use typecase::tour::TourTargetExt as _;

div().child(Button::new("new").label("New")).tour_target("new")
v_flex().w(rems(18.5)).tour_target("sidebar") // a whole panel
row.when(selected, |row| row.tour_target("selected")) // whichever row is selected now
```

A name is one element in a window. It needn't always be drawn: a step whose name isn't drawn shows its card in the
middle of the window. A target in a view drawn with `.cached()`, or in a popup drawn over the tour, isn't seen.

## 2. Write the steps

```rust
use gpui_kit::base::Placement;
use typecase::tour::Step;

let steps = vec![
    Step::new("Welcome", "A quick look around."),                       // in the middle
    Step::new("Your notes", "Everything you've written.")
        .on("sidebar")
        .placement(Placement::Right),                                   // the card's side, if there's room
    Step::new("Make one", "Click New.").on("new").advance_on_click(),   // goes on when New is clicked
    Step::new("Star it", "Click the star or press S.").on("star").until("starred"),
    Step::new("Read it", "Scroll while this shows.").on("editor").interactive(),
    Step::new("Status", "What's going on.").area(status_bounds),        // a part of the window, not a name
    Step::new("Again", "Take the tour from here.").on("tour").beacon(), // waits as a pulsing dot
];
```

How a step goes on:

| Step | Goes on with | Clicks on the target |
| --- | --- | --- |
| plain | Next, Return or → | blocked |
| `.interactive()` | Next, Return or → | reach it |
| `.advance_on_click()` | a click on the target | reach it, then the tour goes on |
| `.until("signal")` | the app calling `tour.signal("signal", window, cx)` | reach it |

← goes back and Escape or Skip ends the tour, at any step. A click on the dimmed part does nothing.

`.aside()` puts a step beside the window rather than over it, for something that takes a while: its card in the window's
bottom right corner, with nothing dimmed or pointed at, and the keyboard left where it was, so the whole window is the
person's. Give it `.until(..)` and signal when it's done, as signing in or filling in a form would; the card's Back and
Skip still work, and a card of the app's own sees `card.aside` to draw a smaller one. `TourStyle::aside_inset(right,
bottom)` moves it from the corner.

`.beacon()` shows a step first as a pulsing dot on its target's corner, with the window left as it is, until the dot's
clicked or Return pressed. `.padding(px)` is how far the dimming stays from the target, 6px unless it says otherwise.

## 3. Make the tour and draw it

The tour is a view. Draw it last among the window view's children, so it's over the rest:

```rust
use typecase::tour::{Tour, TourEvent};

let tour = cx.new(|cx| Tour::new(steps, cx));
cx.subscribe_in(&tour, window, |this, _, event, window, cx| match event {
    TourEvent::Shown(at) => {}                      // step `at`, from 0
    TourEvent::Done => this.remember_toured(cx),    // gone on from the last step
    TourEvent::Skipped(at) => this.remember_toured(cx),
})
.detach();

// In render:
v_flex().size_full().child(/* the app */).child(self.tour.clone())
```

The tour has the keyboard while it runs. Keys it doesn't use (anything but Return, the arrows and Escape) go on to
the app's view, so the app's own shortcuts still work during a step: give the focus back to the app on `Done` and
`Skipped`.

## 4. Start it, and say when a step's done

```rust
// At a first launch, once the window's drawn so its targets are there:
cx.defer_in(window, |this, window, cx| this.tour.update(cx, |tour, cx| tour.start(window, cx)));

// Wherever the person does what an `.until` step asks, however they did it:
self.tour.update(cx, |tour, cx| tour.signal("starred", window, cx));
```

`signal` does nothing unless the step shown waits for that signal, so call it every time. Whether to start the tour,
and remembering that it was seen, are the app's. `show(at)`, `next`, `back`, `stop` and `open` (a beacon's card) do
from code what the keys do, and `step()`, `is_running()` and `is_waiting()` say where it is.

## 5. Choose how it looks

Give a `TourStyle` with `Tour::with_style`, or `set_style` while it runs. A colour it doesn't set is the theme's, so
the tour follows light and dark.

```rust
use typecase::tour::TourStyle;

Tour::new(steps, cx).with_style(TourStyle::default())                // plain
Tour::new(steps, cx).with_style(TourStyle::hand_drawn())             // marker boxes, an arrow, Noteworthy
Tour::new(steps, cx).with_style(TourStyle::highlighter().highlight(pink)) // a highlighter swipe
```

- **Plain**: a ring round the target and a card like a popover's.
- **Hand-drawn**: a wobbly box round the target and the card, boxed buttons, an arrow from the card to the target,
  and Noteworthy, a handwriting face macOS has.
- **Highlighter**: a see-through swipe over the target (round a tall one, a thick line instead), with the hand-drawn
  card, its Next swiped too, and an arrow in ink. `.highlight(color)` chooses the pen; a solid colour is made
  see-through, one with its own alpha keeps it.

Each setting can be changed from any of them:

| Setting | What it is | Unless it says otherwise |
| --- | --- | --- |
| `.dim(color)` | what covers the rest of the window | black at 55% |
| `.ring(color)` | the ring, hand-drawn box and arrow, and the beacon | the theme's ring colour |
| `.ring_width(px)`, `.ring_radius(px)` | the ring's line and corners | 2px, 6px |
| `.highlight(color)` | the highlighter's pen | yellow |
| `.gap(px)` | between the card and the target | 10px, 44px drawn by hand |
| `.arrow(bool)` | an arrow from the card to the target | on when drawn by hand |
| `.card_width(px)`, `.card_radius(px)` | the card's size and corners | 320px, 8px |
| `.card_background`, `.card_foreground`, `.card_muted`, `.card_border` | the card's colours | the theme's popover colours |
| `.accent(color)` | the plain card's Next | the theme's primary colour |
| `.font(family)` | the card's type | the window's, Noteworthy drawn by hand |

## 6. Or draw the card yourself

`with_card` (or `set_card` while it runs, `clear_card` to go back) draws each card from a `Card`: the step's `title`
and `body`, `at` and `count`, and its `advance`, so the card offers Next only where the step goes on with it. The
tour still places the card and draws the dimming, the mark and the arrow.

```rust
use typecase::tour::{Advance, Card};

Tour::new(steps, cx).with_card(|card: &Card, _window, _cx| {
    let (next, skip) = (card.clone(), card.clone());
    h_flex()
        .child(card.title.clone())
        .when(card.advance == Advance::Next, |row| {
            row.child(div().id("next").child("→").on_click(move |_, window, cx| next.next(window, cx)))
        })
        .child(div().id("skip").child("×").on_click(move |_, _, cx| skip.skip(cx)))
})
```

## A dot on its own

`tour::beacon(id, color)` is the pulsing dot without a tour, for a hint on something new. Give it a click handler in a
`div` around it. With reduced motion on, it holds still.
