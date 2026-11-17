# Vendored crates

`gpui-cn-terminal` is gpui-cn 0.8.0's terminal on libghostty-vt, moved onto gpui-kit 0.9, for Typecase's `terminal`
feature. [Its README](gpui-cn-terminal/README.md) says what changed.

`gpui-base` is the crates.io 0.9.1 release with a patch for Phin Tech's apps. Every change is marked `TYPECASE:`,
so `grep -rn TYPECASE: vendor` lists the whole patch. When bumping gpui-kit, re-vendor the matching release, reapply
those changes, and tag Typecase.

`gpui-component` is the crates.io 0.9.1 release, patched the same way, for the menu of code actions an editor
opens: its chosen row's colours, and `CodeActionMenuStyle`, a global an app sets for the text's size and a fixed row
height. Unset, the menu is as released apart from the colours.

## Using it

An app takes the patch from the same tag as Typecase, so the kit, the patch and Typecase move together:

```toml
[patch.crates-io]
gpui-base = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.7.0" }
gpui-component = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.7.0" }
```

An app without that line gets the kit as released, and compiles as long as it doesn't call what the patch adds.

## What it changes

Nothing, for an input that doesn't ask. It adds:

- Folding by line from code (`toggle_fold_around`, `fold_line`, `is_line_hidden`, `fold_candidates`).
- Undo and redo while read-only (`replay_edit`), and a selection's direction (`set_selection_reversed`).
- Lines shown indented without the indent being in the text (`set_line_indents`), and a wrap column
  (`set_wrap_column`).
- Relative line numbers counted from a cursor the app keeps (`set_relative_line_numbers`, `set_cursor_head`).
- Other text shown in place of part of a line (`set_replacements`), keeping the line's highlighting: a Task's title
  over the id that names it. The cursor's line and selected ones show their own text, and positions still count in
  the text.
- The default text view style, public, so an app can refine it (`TextViewDefaults::style`).

And two behaviours, off unless asked for, which a modal editor wants:

- `set_caret_hidden_while_readonly`: no blinking caret while read-only, where the editor draws a block cursor.
- `set_selection_in_gutter`: selected lines' numbers sit on the selection colour.

`a_read_only_input_keeps_its_caret_unless_it_asks_to_hide_it` and `patched_options_start_off` check that; `just
check-vendor` runs them.
