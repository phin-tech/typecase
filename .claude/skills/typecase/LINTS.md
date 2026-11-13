# The lint set

Typecase's and its apps'. It's Clippy's default set and a few from its stricter groups that find real waste or a quiet
mistake. The rest of `pedantic` is mostly taste (`must_use_candidate`, `use_self`, `missing_const_for_fn` make up most
of the thousand-odd warnings it gives Typecase), and isn't on.

```toml
[workspace.lints.rust]
redundant_imports = "warn"
unused_qualifications = "warn"

[workspace.lints.clippy]
dbg_macro = "warn"
todo = "warn"
# A lint is silenced only by `#[expect(lint, reason = "…")]`, which warns once it no longer fires.
allow_attributes = "warn"
allow_attributes_without_reason = "warn"
assigning_clones = "warn"
needless_collect = "warn"
needless_pass_by_value = "warn"
or_fun_call = "warn"
redundant_clone = "warn"
semicolon_if_nothing_returned = "warn"
```

Beside it, each project keeps its own unsafe policy: Typecase forbids `unsafe_code`; an app that calls the
Objective-C runtime denies it, and a module that needs it says why with `#![expect(unsafe_code, reason = "…")]`, with
`undocumented_unsafe_blocks` on.

Each member crate opts in with `[lints] workspace = true`, or none of it reaches that crate. `just check` runs Clippy
with `-D warnings`, so a warning fails it.

## Left out, and why

- `redundant_closure_for_method_calls`: in GPUI code it turns `|style| style.visible()` into
  `gpui_kit::Styled::visible`, which reads worse, and its fix can name a path gpui-kit doesn't export.
- `format_push_string`: its fix, `let _ = write!(s, …)`, needs `std::fmt::Write` beside the `std::io::Write` these
  files often import, and drops a result with `let _`.
- The `cast_*` lints: most casts in a GPUI app are pixel and colour arithmetic. Turning them on means an `#[expect]` at
  most sites; worth it in a crate doing arithmetic on money or sizes on disk, not in a UI.

## Adding one

Run Clippy with the lint on across the workspace and every feature, and count what it finds:

```sh
cargo clippy --workspace --all-targets --all-features --message-format=short -- -W clippy::<lint> 2>&1 \
  | grep -E '^(src|crates|examples|tests)/' | sort -u
```

Add it when most of what it finds is worth fixing, then fix every site in the same change (`cargo clippy --fix
--allow-dirty` does the machine-applicable ones). A lint whose findings are mostly `#[expect]`s isn't earning its place.

Adapted from [rust-best-practices](https://github.com/neoeinstein/claude-plugins/tree/main/plugins/rust-best-practices)'
lint setup and its advice on answering a lint.
