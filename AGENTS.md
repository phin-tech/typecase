# Typecase

Typecase is the GPUI parts Phin Tech's apps share, on gpui-kit: Microfiche, Red Pen and Corkboard take it from a tag.
The crates under `crates/` hold what has no UI and is tested headless; `src/` holds the parts. `README.md` is what the
apps read, so a change to how a part is used changes it too.

## Done

The change is done when `just check` passes (formatting, clippy and every test, with the `serde`, `driver`,
`rich-answers` and `terminal` features; `terminal` needs Zig 0.17). Name in your report anything you did not run.

A change an app has to follow goes in `CHANGELOG.md` under the next version, saying what the app changes. Breaking
changes wait for a minor version, every crate in the workspace sharing it.

## Coding rules

Read [`.claude/skills/typecase/SKILL.md`](.claude/skills/typecase/SKILL.md) before writing or reviewing Rust here. It
holds the rules Typecase shares with its apps: render reads, sizes and colours, identity, subscriptions and async,
Rust, tests, comments and lints, with Typecase's code as the examples. It's also the `typecase` skill the apps use, so
a rule that changes there changes for them; link it into `~/.claude/skills` to use it outside this checkout. It builds
on the `gpui-kit` and `gpui-kit-design-guides` skills beside it, which it links to. What follows is Typecase's own.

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

## Gotchas

- `vendor/gpui-base` is patched; `vendor/README.md` says why, and `just check-vendor` tests the patch.
