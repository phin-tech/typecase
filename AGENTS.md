# Typecase

Typecase is the GPUI parts Phin Tech's apps share, on gpui-kit: Microfiche, Red Pen and Corkboard take it from a tag.
The crates under `crates/` hold what has no UI and is tested headless; `src/` holds the parts. `README.md` is what the
apps read, so a change to how a part is used changes it too.

## Done

The change is done when `just check` passes (formatting, clippy and every test, with the `serde`, `driver`,
`rich-answers` and `terminal` features; `terminal` needs Zig 0.17). Name in your report anything you did not run.

A change an app has to follow goes in `CHANGELOG.md` under the next version, saying what the app changes. Breaking
changes wait for a minor version, every crate in the workspace sharing it.

Write test names as sentences saying what the part does. Comments say why, in plain sentences.

## Coding rules

These follow gpui-kit's [Coding Guide](https://gpui-kit.com/docs/coding-guides/), as Typecase does them. Read the
guide for anything these don't cover.

### Render reads

`render` reads state and builds elements, and nothing more. Starting work, making entities, subscribing and changing
fields happen in constructors, event handlers and named methods.

- State that follows other state, as the Agent panel's model and effort pickers follow what its agent offers, is kept
  in step by observing the entity itself (`cx.observe_in(&cx.entity(), window, …)`) and reconciling there:
  `AgentPanel::sync`.
- A part that reads the app's state through closures gets a method the app calls when that state changes:
  `AgentPanel::agent_changed`.
- `cx.notify()` follows a change that shows. A method the app calls as it draws notifies only when something changed,
  as `AgentPanel::look_at` does.

### Sizes and colours

- Sizes are in rems (`rems(43.)`, `p_2()`, `gap_3()`), so the app's text size scales the part. A rem is 13px in every
  app and in Typecase's themes, not the kit's 16, so convert a size in points by dividing by 13. `px` is for hairlines
  (`h(px(1.))`), geometry measured from layout, and tests. An API that takes `Pixels` gets
  `rems(..).to_pixels(window.rem_size())`; an offset the app gives takes `impl Into<DefiniteLength>`.
- Colours and radii come from `cx.theme()`. A part's default colours come from the theme too, and the app's own are an
  `Option` over them: `CursorColors::from_theme`.

### Identity

An element ID comes from what the element shows: a key, a name, or an index into a list that is only ever added to,
said where it's relied on (the Agent panel's `Said`). A position in a list that filters or reorders names a different
item each time it changes.

### Subscriptions and async

- Each `Subscription` is a field of its owner (`_name: Subscription`). `.detach()` is for tests, and for an app-wide
  observer guarded so it's installed once.
- Spawned work holds its entity weakly (`cx.spawn(async move |this, cx| …)`), stops when `this.update` fails, and
  keeps its `Task` in a field when it should end with the entity.

### Parts that hold the keyboard

The palette, help sheet, date and repeat prompts and quick add take focus in `new` through `overlay::hold_focus`, and
keep its subscription. When the app drops the part, focus goes back to what had it, unless the app moved it. A new
part of this kind does the same, and the app shows it through `overlay()`, which keeps Tab inside it.

### Public API

- A public struct whose fields are all public is `#[non_exhaustive]`, with `new` taking what's required and builder
  methods taking and returning `Self` for the rest, named for what they set: `Kind::new(..).alias(..)`. A field added
  later then breaks no app. Two kinds stay plain: values defined by their fields, as `Moment` is, built with
  `Moment { day: 1, ..date }`; and tables of functions the host supplies in full, as `typecase_vim::Structure` is.
- Booleans read `is_` or `has_`, mutation through `&mut self` is `set_`, callbacks `on_`, indices `_ix`.

### Tests

Test at the lowest layer that proves it: a pure function, then a GPUI context, then a `VisualTestContext` driving
keys and clicks. A bug that can be reproduced gets a failing test first.

## Gotchas

- `use gpui_kit::*` in a test module shadows `#[test]`. Import names from `super`, or name them.
- The GPUI version is pinned with gpui-kit (`=0.9.1`), and its source is under `~/.cargo/registry/src/*/gpui-pre-*`;
  read it there, since gpui-kit.com only sketches the API.
- `vendor/gpui-base` is patched; `vendor/README.md` says why, and `just check-vendor` tests the patch.
