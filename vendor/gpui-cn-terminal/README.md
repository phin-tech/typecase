# gpui-cn-terminal

The terminal from [gpui-cn](https://github.com/prabirshrestha/gpui-cn) 0.8.0 (`src/terminal` and `src/shell.rs`), on
libghostty-vt through the `ghostty-vt` crate, vendored because gpui-cn 0.8.0 is built on gpui-kit 0.8 and Typecase
on 0.9. Its tests are gpui-cn's own terminal tests (`terminal_pty_windows.rs` left out).

Apache-2.0, as gpui-cn is; gpui-cn says which parts come from Herdr (Apache-2.0) and Muxy (MIT, `LICENSE-MUXY`).

## What changed

Every change is marked `TYPECASE:`, or is one of the call sites the first item changes. `diff -r` against gpui-cn
0.8.0's `src/terminal` shows the whole patch.

- gpui-cn's theme tokens are read from gpui-kit's theme instead (`src/theme.rs`): the code font and its size, the
  popover colours for the status pill, and gpui-cn's defaults for the padding (2px), the cursor's thickness (2px) and
  its opacity (0.55). `cx.theme()` gives them by value, so its callers take `&cx.theme()`.
- `TerminalColors::theme_config` is left out: it made a gpui-cn theme.
- `shell::terminal_env` is always there, not behind gpui-cn's `ghostty` feature, which this crate always is.
- The docs and tests say `gpui_cn_terminal` for `gpui_cn`, and the tests use a scrolling `div` for gpui-cn's
  `ScrollArea`.

## Building it

`ghostty-vt-sys` builds libghostty-vt with Zig 0.17, which must be on the `PATH`. The first build downloads Ghostty's
pinned source; `GHOSTTY_SOURCE_DIR` points it at a checkout instead. `just check-terminal` runs its tests.

When gpui-cn moves to gpui-kit 0.9 or later, depending on it (`features = ["ghostty"]`) can replace this.
