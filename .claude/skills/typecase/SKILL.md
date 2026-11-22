---
name: typecase
description: Rules for Rust in a GPUI app on gpui-kit and Typecase (Microfiche, Red Pen, Corkboard, Twisted Pair, an app from gpui-template, or Typecase itself). Use when writing, reviewing or refactoring its Rust, when using a Typecase part (palette, filter bar, Agent panel, settings window, themes, tour, shell), when laying out or styling a window, when looking up GPUI's real API, or when setting up or answering its lints.
---

# Typecase and GPUI apps

Phin Tech's Mac apps are Rust on GPUI, through gpui-kit, with the parts they share from Typecase. These are the rules
they're all written to. Typecase's own `AGENTS.md` adds what's only Typecase's (its public API, parts that hold the
keyboard, its release); a project's `AGENTS.md` wins where it says otherwise.

## Read first

These rules sit on gpui-kit's own guides, which cover what they leave out:

- [`gpui-kit`](../gpui-kit/SKILL.md): its [Coding Guides](../gpui-kit/references/coding-guides.md) are the rest of the
  rules for Rust and state, and its component catalog and GPUI references are where to look an API up.
- [`gpui-kit-design-guides`](../gpui-kit-design-guides/SKILL.md): read its
  [guide](../gpui-kit-design-guides/references/design-guides.md) before changing anything the person sees (layout,
  spacing, colour, states, overlays, copy).

Where they and a rule below differ, the rule below is how Typecase and the apps do it. In an app where they aren't
installed, fetch `https://gpui-kit.com/docs/coding-guides.md` and `https://gpui-kit.com/docs/design-guides.md`.

The apps' own look, Red Pen's rounded panels on the window's colour and the `typecase::shell` parts that keep it, is
[`DESIGN.md`](DESIGN.md), on top of gpui-kit's guide. Read it before laying out a window or styling anything the
person sees in an app.

## 1. Choose what to build with

Reach for the most finished piece that fits, in this order:

1. **A Typecase part**, when the app needs one of the things Typecase shares (palette, filter bar, settings window,
   themes, toasts, tour, Agent panel; its `README.md` lists them all).
2. **A gpui-kit component**, from the [component index](https://gpui-kit.com/component/): buttons, inputs, selects,
   menus, dialogs, popovers, lists, tables, trees, tabs, sidebars, and more. Look there before building any control
   by hand.
3. **GPUI elements** (`div()`, `h_flex()`, `v_flex()`), for layout and for what neither has.

## 2. Read how it's used

- **A gpui-kit component**: its page, `https://gpui-kit.com/component/<name>` (`button`, `color-picker`;
  `dropdown_button` is the one with an underscore), is the default reference: imports, usage, variants, sizes and
  states, with code. Read it before using the component, and follow its usage over guessing from the type.
- **A Typecase part**: its section of `README.md`, at the version the project pins.
- **GPUI itself, or anything a page or the README leaves open**: the source, at the versions the project pins.
  gpui-kit.com only sketches GPUI's own API, and the site follows gpui-kit's latest release, which can be ahead of
  the pin. In the project:

```sh
cargo metadata --format-version 1 \
  | jq -r '.packages[] | select(.name | test("^(typecase|gpui-pre|gpui-component)$")) | "\(.name) \(.version) \(.manifest_path)"'
```

- **gpui-pre** is GPUI itself: `Context`, `Window`, elements, `Styled`, actions, tests.
- **gpui-component** is gpui-kit's components and theme, which gpui-kit re-exports as `gpui_kit::component`.
- **typecase** is the parts, with the `README.md` beside its manifest. In Typecase itself, the parts are `src/`, and
  the UI-free crates are `crates/`.

When a component's page and the pinned source disagree, the source wins: the page is for a newer gpui-kit.

Done when you've read the page, README section or definition of every gpui-kit, Typecase or GPUI item your change
uses in a way the project hasn't used it before.

## 3. Write to the rules

These follow gpui-kit's [Coding Guide](https://gpui-kit.com/docs/coding-guides/), as Typecase does them. Read the guide
for anything they don't cover.

### Render reads

`render` reads state and builds elements, and nothing more. Starting work, making entities, subscribing and changing
fields happen in constructors, event handlers and named methods.

- State that follows other state is kept in step by observing the entity itself (`cx.observe_in(&cx.entity(),
  window, …)`) and reconciling there, as Typecase's `AgentPanel::sync` does.
- A part that reads the app's state through closures gets a method the app calls when that state changes, as
  `AgentPanel::agent_changed` is.
- `cx.notify()` follows a change that shows. A method called as the app draws notifies only when something changed,
  as `AgentPanel::look_at` does.
- A long `render` is a few named methods, one for each part of what's drawn (`header`, `conversation`, `composer`),
  each returning a concrete `Div`, `Stateful<Div>` or `AnyElement`. `impl IntoElement` from a `&self` method keeps
  `self` and `cx` borrowed under edition 2024. A method that only makes listeners takes `cx: &Context<Self>`, since
  `cx.listener` and `cx.theme()` both borrow it shared. Typecase's `src/agent/render.rs` is the example.

### Sizes and colours

- Sizes are in rems (`rems(43.)`, `p_2()`, `gap_3()`), so the app's text size scales them. A rem is 13px in every app
  and in Typecase's themes, not the kit's 16, so a size in points is divided by 13. `px` is for hairlines
  (`h(px(1.))`), geometry measured from layout, and tests. A width kept as a number is in rems too
  (`COLUMN_WIDTH: f32 = 20.`, `rems(COLUMN_WIDTH)`), and a size copied from points is written as the division
  (`rems(360. / 13.)`), so the source shows the points it came from. An API that takes `Pixels` gets
  `rems(..).to_pixels(window.rem_size())`; an offset the app gives takes `impl Into<DefiniteLength>`.
- Colours and radii come from `cx.theme()`. Default colours come from the theme too, and the app's own are an
  `Option` over them, as Typecase's `CursorColors::from_theme` does.

### Identity

An element ID comes from what the element shows: a key, a name, or an index into a list that is only ever added to,
said where it's relied on, as the Agent panel's `Said` says. A position in a list that filters or reorders names a
different item each time it changes.
Combine a fixed name with the key when the list is repeated: the filter bar's suggestions are
`(ElementId::from("filter-suggestion"), label)`, since typing re-filters them. A test selector (`debug_selector`) may
still use the index.

### Subscriptions and async

- Each `Subscription` is a field of its owner (`_name: Subscription`). `.detach()` is for tests, and for an app-wide
  observer guarded so it's installed once.
- Spawned work holds its entity weakly (`cx.spawn(async move |this, cx| …)`), stops when `this.update` fails, and
  keeps its `Task` in a field when it should end with the entity.

### Rust

- A closed set the code chooses from is an enum, matched exhaustively, each arm named: the `/` menu's
  `PanelCommand` and `SlashKey` in Typecase's `src/agent/slash.rs`. Strings are for what arrives from outside, such as
  a keystroke's key or what the person typed, turned into the enum where it arrives.
- A choice between two behaviours is an enum too, read at the call site, rather than a `bool` argument.
- Visibility is the least that works: private, then `pub(super)` between the files of one module, `pub(crate)`, and
  `pub` for what another crate uses.
- A file grown past one concern becomes a folder of files by concern, with `mod.rs` holding the public types, the
  imports the files share through `use super::*`, and the re-exports, as Typecase's `src/agent/` does.
- A function takes a reference to what it only reads. A public one taking an owned value keeps it, since changing it
  breaks callers, with `#[expect(clippy::needless_pass_by_value, reason = "…")]`.
- Errors shown to the person are sentences they can act on, in the app's wording. A library error type is `thiserror`
  and an app's top level is `anyhow`, where the project uses them.

### Tests

Test at the lowest layer that proves it: a pure function, then a GPUI context, then a `VisualTestContext` driving keys
and clicks. A bug that can be reproduced gets a failing test first. A test's name is a sentence saying what the code
does.

### Comments

Comments say why, in plain sentences. Doc comments say what a thing is or does, from the caller's side.

## 4. Lints

The workspace's `[workspace.lints]` in `Cargo.toml` is the lint set; every member crate has `[lints] workspace =
true`. When a lint fires, fix the code. When the code is right as it is, put `#[expect(lint, reason = "…")]` on the
narrowest item, never `#[allow]`; the `expect` warns once it stops firing, so it can't outlive its reason.

To set up a project's lint set, or to judge whether a lint belongs in it, read [`LINTS.md`](LINTS.md).

## Gotchas

- `use gpui_kit::*` in a test module shadows `#[test]`. Import names from `super`, or name them.
- GPUI is pinned through gpui-kit (`gpui-kit = "=0.9.x"`), and an app pins the same gpui-kit as the Typecase tag it
  uses, with Typecase's patched `gpui-base` from that tag; bump them together.
- `clippy --fix` can rewrite a closure to a path gpui-kit doesn't export (`gpui_kit::gpui_component::…`), and then
  rolls back every fix in the crate. Fix that site by hand and run it again.

## Done

The project's own check passes (`just check` in Typecase and in every app), and nothing you changed is silenced by an
`#[expect]` without a reason a reviewer would accept.
