# Typecase

Parts for Phin Tech's Mac apps on [GPUI](https://gpui.rs) and [gpui-kit](https://gpui-kit.com), shared so each app
needn't grow its own. It's pinned to the same gpui-kit as the apps (`=0.9.1`); bump them together.

## Filter bar

A search box whose filters are pills, from Twisted Pair's Stream filter, made general:

- Type `key:value` (or an alias, or a sigil like `+bug`) and pick from the suggestions; Tab or Return makes a pill.
  A bare word that could only begin a key (`pr`, which `priority:` starts with) is searched for on Return, unless
  the arrows chose a suggestion for it; Tab still takes the first.
- `+ Filter` lists the kinds, and each one's choices, checked when chosen. It stays open while choices go on and
  off, so several are chosen at once, and closes at a click outside it or Escape. Clear empties it.
- Return reads whatever's left: `key:value` words become pills, the rest is text to search for. A value that isn't
  one of a kind's choices stays typed, with the reason under the box.
- `-key:value`, `!key:value` or `NOT key:value` makes a pill that leaves things out; `Filters::excluded` gives them.
- In the text, `-word`, `!word` and `NOT word` leave things out and `"a phrase"` stays together: `Filters::search()`
  reads it, and `Search::matches` tests a string against it.
- A value in quotes may have spaces: `label:"good first issue"`.
- `Filters::query()` writes the filters as that text, and `Filters::from_query(text, &kinds)` reads it back, for an
  app that saves searches. `FilterBar::set_filters` shows them.
- Click a pill to turn it back into words. Escape closes the suggestions, or with none open, says `Dismissed`.
- An `.ordered()` kind compares: `due:<fri` and `due:>today` are pills with `Op::Before` and `Op::After`. The value
  stays as written, so a saved `due:<fri` means whichever Friday is next when the app reads it.
- A kind can list `.words([...])` that stand alone: with `is` listing `open`, typing `open` is the pill `is:open`, and
  the words are suggested as they're typed.
- `Kind::any("Field")` takes every `key:value` whose key no other kind has, and keeps that key, for an app whose
  filters include names it can't list ahead of time. A `//` after the colon stays text, as a link's does.

```rust
use typecase::{Choice, FilterBar, FilterBarEvent, Kind};

let kinds = vec![
    Kind::new("repo", "Repository").alias("in"),
    Kind::new("author", "Author").open(), // any value, not only a choice
    Kind::new("label", "Label").sigil('+'),
];
let bar = cx.new(|cx| {
    FilterBar::new(kinds, |key, cx| choices_for(key, cx), "Filter", window, cx)
});
cx.subscribe(&bar, |this, _, event: &FilterBarEvent, cx| match event {
    FilterBarEvent::Changed(filters) => this.narrow(filters, cx), // filters.pills, filters.text
    FilterBarEvent::Dismissed => this.focus_list(cx),
})
.detach();
```

The reading, with none of the bar, is `typecase-query`, which has no UI dependency, so an app's own Query reader can
use it and read text the way its bar does: Microfiche's Queries are read this way.

What the filters mean is the app's: the bar only says which are set. `Filters::values("repo")` gives a kind's
values; within a kind they usually mean any of them, and across kinds, all.

For a menu on a value shown elsewhere, as a board's column or a group's heading: `Filters::only(filter)` keeps only
that value of its kind, `also` lets it through beside those named (or, with none of its kind named, only stops leaving
it out), and `hide` leaves it out. `Filters::keeps(&filter)` says whether the filters let a value through, for showing
only the groups they keep. Values match whatever their case. Put the result back with `FilterBar::set_filters`.

### Saved searches

`typecase::SavedSearches` is a sidebar list of named searches. Each is kept as the text `Filters::query()` writes
and read again when it's chosen, so a saved `due:<fri` means the next Friday, as a Query does in Microfiche.

- It follows the bar: pass on what the bar shows with `show_filters`, and the saved search that reads the same is
  marked, whatever order its pills are in.
- `+` saves what's shown, named after its text, and opens the name to change. Return keeps it, Escape doesn't.
- Click a search to choose it, double-click to rename it, drag it to move it. Its context menu has Rename, Move
  Up, Move Down and Remove. `add`, `rename`, `move_to`, `remove` and `choose` do the same from code.

Keeping them is the app's: it gives the list as plain `SavedSearch::new(name, query)`s and hears every change.

```rust
use typecase::{FilterBarEvent, SavedSearch, SavedSearches, SavedSearchesEvent};

let saved = cx.new(|_| SavedSearches::new(config.searches.clone(), kinds.clone()));
cx.subscribe_in(&saved, window, |this, _, event, window, cx| match event {
    SavedSearchesEvent::Chosen(filters) => {
        this.bar.update(cx, |bar, cx| bar.set_filters(filters.clone(), window, cx));
        this.narrow(filters, cx);
    }
    SavedSearchesEvent::Changed(searches) => this.save_searches(searches, cx),
})
.detach();
// And where the bar says it changed:
FilterBarEvent::Changed(filters) => this.saved.update(cx, |saved, cx| saved.show_filters(filters, cx)),
```

## Zoom and pan

For a part that's a canvas or a board, as Corkboard's cork board is:

- `typecase::zoom::Zoomed::new(zoom, child)` lays `child` out and paints it with the rem `zoom` times the window's, so
  its text grows with what's sized in rems around it. Sizes the app works out in pixels from the rem use
  `window.rem_size() * zoom`, read outside the part.
- `zoom::step(zoom, 1)` and `step(zoom, -1)` go through the steps ⌘= and ⌘- take, between `zoom::OUT_MOST` and
  `IN_MOST`, and `step(zoom, 0)` back to 1. `zoom::wheel(zoom, &event, line_height)` is the zoom a scroll with ⌘ or ⌃
  makes, or none without, when the scroll is the part's to scroll; `zoom::pinch(zoom, &event)` is a trackpad's.
- `typecase::pan::Pan::start(position, &scroll)`, as the mouse goes down on the part's background, and
  `pan.follow(position, &scroll)` as it moves, scroll the part with the mouse within its edges. The open hand
  (`cursor_grab`, then `cursor_grabbing` while held) and what counts as background are the app's.

```rust
div()
    .id("board")
    .overflow_scroll()
    .track_scroll(&self.scroll)
    .child(typecase::zoom::Zoomed::new(
        self.zoom,
        // On what's inside, which hears the wheel before the scrolling part does, so a zoom doesn't scroll too.
        self.cards(cx).on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
            if let Some(zoom) = typecase::zoom::wheel(this.zoom, event, window.line_height()) {
                cx.stop_propagation();
                this.zoom = zoom;
                cx.notify();
            }
        })),
    ))
```

## Leader menu

A Spacemacs-style leader: a tree of named actions behind one key, and the which-key panel showing what each next key
does. The state is in `typecase-leader`, which has no UI dependency, so a headless editor can drive it; the panel is
`typecase::leader::which_key`, which `which_key_layer` puts on a layer over the window.

```rust
use typecase::leader::{Binding, Leader, Placement, Press, which_key_layer};

let mut leader = Leader::new(Binding::group("leader", vec![
    ('f', Binding::group("file", vec![('s', Binding::action("save", "file.save"))])),
    ('q', Binding::action("quit", "app.quit")),
]));
leader.open(); // on SPC
match leader.press('f') {
    Press::Pending => {}                   // a group: the menu stays open
    Press::Run(name) => this.run(&name),   // an action, by the name the app gave it
    Press::Unbound => {}                   // nothing there: the menu has closed
}
// Backspace is `leader.back()`, Escape `leader.close()`.
// Last in the window's root, which is `.relative()`: over everything, so a tall list can't push it out of sight.
let panel = leader.menu().map(|menu| which_key_layer("SPC", &menu, Placement::Bottom, cx));
```

`Binding::action_names` lists every action, so an app can test that it handles each one. `Binding::entries` lists
them with the keys that reach each one and the groups it's in, which the palette and the help sheet use.

## Keyboard list

`typecase-list` keeps which rows of a list are chosen, with no UI dependency: the app keeps its rows and draws them,
and gives the `Selection` the rows' keys, in the order shown, whenever it asks. Keys are ids, never positions, so a
refresh that reorders the list leaves the cursor where it was, and `reconcile` drops what's gone.

- `step`, `top`, `bottom` and `go_to` move the cursor, stopping at the ends, and say where it landed for scrolling to.
- `toggle_range` (`V`) starts a range at the cursor, which grows as it moves; ending it keeps its rows chosen.
- `toggle` (`v`) picks or unpicks the cursor's row. Ranges and picked rows combine.
- `chosen` is what an action applies to, in the order shown: the cursor's row alone, with nothing chosen.
  `is_chosen` says which rows to draw as chosen, and `count` what a status bar says. `clear` is `esc`.

```rust
use typecase_list::Selection;

let keys: Vec<_> = self.rows.iter().map(|row| row.id.clone()).collect();
self.selection.reconcile(&keys); // after a refresh
if let Some(at) = self.selection.step(&keys, 1) {
    self.scroll.scroll_to_item(at);
}
for id in self.selection.chosen(&keys) { /* … */ }
```

## Keychain

`typecase-keychain` keeps an app's secrets in the macOS Keychain, as generic passwords under the app's service:
`Keychain::new("Red Pen")`, then `save(account, secret)`, `get(account)` and `remove(account)`. What's saved is
trimmed, since a pasted key often brings a newline. Nothing else of the app's need ever hold a token.

## Modal editor

`typecase-modal-editor` is a Vim-style editor for GPUI apps: gpui-kit's editor driven by `typecase-vim`, a headless
modal layer (keys, keymaps with Vim and Helix presets, motions, text objects, `:` commands and a leader) over any
buffer. Neither knows a file format: languages come through the kit's hooks, and a key or `:` command the layer
doesn't handle reaches the app by name. It uses what Typecase's patched gpui-base adds (folding by line, relative
line numbers, indents shown but not written), so an app takes the patch from the same tag. Moved from Microfiche,
whose editor it is.

`y`, `d`, `c`, `x` and `p` keep to the engine's own register, as Vim's do. `set_yanks_on_clipboard(true)` has them
share the system clipboard instead, as Vim's `clipboard=unnamed` does: whole lines go on it ending in a line break, and
`p` pastes whatever was copied last, here or in another app. `set_clipboard` changes how the clipboard is written and
read, by `copy` and `cut` as well as by `y` and `p`: an app that gives other apps Markdown, with its own text hidden
beside it, gives a `Clipboard` of its own, a `write` for what was taken and a `read` for what to paste.
`Clipboard::system()` is the plain one. In `typecase-vim`, the same is `Buffer::yanked` and `Buffer::to_paste`.

## Command palette

A ⌘K card of the app's commands, from Microfiche's pickers, made general. Type a few letters of a name, in order, and
the list keeps what has them, best first: letters in a run or at the start of a word count for more, and the letters
that matched are shown. A command's group and its keys are matched too, so `fs` finds `SPC f s`.

It's the card alone, so the app places it, and it holds the keyboard until it says a `PaletteEvent`.

```rust
use typecase::palette::{Command, CommandPalette, PaletteEvent};

let mut commands = Command::from_leader(&leader_tree); // each with its keys, `SPC f s`, and group, `file`
commands.retain(|command| command.action != "app.commands"); // the palette needn't list itself
commands.push(Command::new("about", "app.about").shortcut("cmd-i"));
let palette = cx.new(|cx| CommandPalette::new("run", commands, window, cx));
cx.subscribe_in(&palette, window, |this, _, event, window, cx| match event {
    PaletteEvent::Run(action) => this.run(action, window, cx),
    PaletteEvent::Dismissed => this.focus_editor(window, cx),
})
.detach();
```

Up and Down, or `ctrl-p` and `ctrl-n`, move; Return runs; Escape or `ctrl-g` dismisses; clicking a command runs it.
It shows 14 at a time and scrolls to keep the selected one in sight; `.with_rows(n)` changes that. `set_commands`
replaces the list showing and keeps what's typed.

### Sources

An app can give the palette more lists than its commands, each a `Source` shown once its prefix is typed first: `#`
for headings, `/` for notes. The prefix isn't searched for, so `#intro` finds `Introduction`, and deleting it brings
the commands back. Which lists there are and what they hold is the app's; the palette only matches, shows and says
what was chosen.

- What a command carries is the app's own type: `CommandPalette<Target>` says `PaletteEvent::Run(Target::Heading(4))`.
  It's an action's name, a `String`, unless the app says otherwise.
- `.key("ctrl-d", "done", "task.done")` makes a key say `PaletteEvent::Key { action, command }` with the selected
  command's target, while that list shows. The palette's own keys come first. `set_notice` shows why a key did
  nothing, until what's typed changes.
- `.narrow('@', "event")` keeps only the commands of that `.kind(..)` when `@` is typed after the prefix.
- A command's `.depth(n)` nests the deeper ones straight after it under it, as subheadings are. Tab goes into them,
  with the title showing where, and Shift-Tab, or Backspace with nothing typed, comes back out to what was typed.
- The line under the list says what the keys do there, and with nothing chosen, which prefixes there are.
- Moving the selection with a key says `PaletteEvent::Moved` with where it went, and `set_preview` shows lines
  under the list, such as the start of the selected Note.

```rust
use typecase::palette::{Command, CommandPalette, PaletteEvent, Source};

#[derive(Clone)]
enum Target { Action(String), Heading(usize), Task(usize) }

let palette = cx.new(|cx| {
    CommandPalette::new("run", commands, window, cx) // Vec<Command<Target>>
        .source(Source::new('#', "headings", headings).key("ctrl-l", "link here", "link"))
        .source(Source::new('!', "agenda", agenda).narrow('@', "event").key("ctrl-d", "done", "task.done"))
});
cx.subscribe_in(&palette, window, |this, palette, event, window, cx| match event {
    PaletteEvent::Run(target) => this.go(target, window, cx),
    PaletteEvent::Key { action, command } => this.act(action, command.as_ref(), palette, cx),
    PaletteEvent::Dismissed => this.focus_editor(window, cx),
})
.detach();
```

### A list the app searches

`.searched()` makes a source a query box: the app finds what's typed, and the palette only shows it. It says
`PaletteEvent::Query(text)`, with what's typed after the prefix, each time that changes and when the list is chosen,
and shows the commands the app gives `set_commands` in its order, without matching them again. `add_commands` adds
results that come in later; `palette.search()` says what's typed now, to drop ones for a query since changed.

- The finished words show as chips, and clicking one takes it out. `set_chips` names them, as `due before Friday`
  for `due:<fri`, until what's typed changes. Words are read as `typecase_query::typed_words` reads them, so
  `"good first"` is one.
- `set_suggestions` lists what the word being typed could become. Tab takes the chosen one, Left and Right choose,
  and a word ending in `:` waits for its value, as one ending in `/` waits for what's in that folder.
- Its keys work as any source's do, so `.key("ctrl-l", "insert live list", "query.insert")` and reading
  `palette.query()` puts the query in a Note.
- `CommandPalette::new("query", vec![], window, cx).searched()` is a palette that's only a query box, and
  `set_query` opens it on a saved query. Neither says `Query`, since the app knows; it finds the first results itself.

```rust
let palette = cx.new(|cx| {
    CommandPalette::new("run", commands, window, cx)
        .source(Source::new('?', "query", vec![]).searched().key("ctrl-a", "add tag", "tag.add"))
});
cx.subscribe_in(&palette, window, |this, palette, event, window, cx| match event {
    PaletteEvent::Query(text) => palette.update(cx, |palette, cx| {
        palette.set_commands(this.find(text), cx);
        palette.set_suggestions(this.suggest(typecase_query::typed_words(text).1), cx);
        palette.set_chips(this.describe(text), cx);
    }),
    PaletteEvent::Moved(target) => this.preview(palette, target.as_ref(), cx),
    // Run, Key and Dismissed as before
    _ => {}
})
.detach();
```

The matching has no UI dependency: `typecase_query::fuzzy_match(query, text)` gives a score and the chars that
matched, and `Fuzzy::ranges(text)` gives them as byte ranges to highlight.

## Overlay

The palette, the help sheet, the date and repeat prompts and the quick-add line are each the card alone. `overlay`
puts one over the window, near the top, on gpui-kit's `Dialog`: it sits above everything else, and a click outside the
card says `on_dismiss` and doesn't reach what's under it. The card keeps its own keys, so Return runs the palette's
command and Escape says the card's `Dismissed`, which should do what `on_dismiss` does.

```rust
use typecase::overlay;

.when_some(self.palette.clone(), |this, palette| {
    this.child(overlay(palette).on_dismiss(cx.listener(|this, _, window, cx| this.close_palette(window, cx))))
})
```

`.top(rems(9.))` moves it down, and `.center()` puts it in the middle of the window, as a dialog.

Tab and Shift-Tab stay in the card while it's open. Each card takes focus as it's made, and once the app drops it,
focus goes back to what had it before, unless the app has put it somewhere else by then. An app that wants focus back
where it was needn't do anything on `Dismissed`, `Run` or `Chosen`; one that wants it elsewhere moves it there.

## Keyboard help

A sheet of every shortcut, in sections, from Microfiche's help, made general. Typing keeps only the lines with every
word typed in their keys, their description or their section's title, so `file` keeps the whole `file` section.
Escape or `ctrl-g` says `HelpEvent::Dismissed`. Like the palette, it's the card alone, for the app to place.

```rust
use typecase::help::{HelpEvent, KeyHelp, Section};

let mut sections = vec![Section::new("Menus", [("cmd-k", "command palette"), ("?", "this help")])];
sections.extend(Section::from_leader(&leader_tree)); // a section for each group: `file`, `git › branch`
let help = cx.new(|cx| KeyHelp::new("Keys", sections, window, cx));
cx.subscribe_in(&help, window, |this, _, _: &HelpEvent, window, cx| this.close_help(window, cx))
    .detach();
```

The sections are laid out in three columns of about the same height, in order; `.with_columns(n)` changes how many.

## Dates

`typecase-dates` reads dates and times the way people type them into a box, and does the calendar arithmetic under
them. It has no dependencies, not even a time zone: a `Moment` is a day with an optional wall-clock time, written
`2026-11-14` or `2026-11-14T09:30`.

```rust
use typecase_dates::{Moment, resolve_date};

let now = Moment::parse("2026-10-31T14:05").unwrap();
resolve_date("fri 3pm", now, now);      // 2026-11-06T15:00
resolve_date("+2h", now, now);          // 2026-10-31T16:05
resolve_date("in two weeks", now, now); // 2026-11-14
now.after("1m");                        // a month on, keeping the time: 2026-11-30T14:05
```

It reads `today`, `tomorrow`, `now`, offsets (`+3`, `-2w`, `+1m`, `+1y`, `+2h`, `+30min`), weekdays (`fri`,
`next fri`, `last fri`), days (`14`, `11/15`, `nov 15`, `15 nov 2027`), phrases (`in two weeks`, `a week ago`,
`in 90 minutes`) and a time with any of them (`3pm`, `9:30`, `noon`, `at 10 pm`). `m` is a month, as in Org, so
minutes are `min`. A name or a bare day means the next one, so `fri` and `nov 15` never land in the past. Nothing, or
only a time, keeps the `base` passed in, so an app can change just the time of a date it already has.

`is_interval` and `Moment::after` are for Repeats: `1d`, `2w`, `1m`, `1y`. `read_interval` reads one as people
write it (`every 2 weeks`, `every other week`, `fortnightly`, `monthly`) and `interval_name` writes it back as
`Every 2 weeks`. `Moment::repeats(interval)` gives the days it lands on, each moved on from the last.

`Moment::relative_to(now)` says when a moment is from now: `just now`, `3 min ago`, `in 2 hours`, `yesterday`,
`in 2 days`, `last fri`, and past a week, `short()`. Minutes count only when both have a time, and hours only on
the same day; otherwise it's days by the calendar. `ago(seconds)` does the same for a time off a clock, such as a
commit's, up to `2 months ago` and `1 year ago`.

`leading_date(words, now)` finds a date at the start of some words and says how many it took, for dates inside other
text, as in `Pay rent fri 3pm +home`. `Moment::short()` writes one as `Fri Nov 6 15:00`, and `Moment::now()` reads
the local clock with the `clock` feature on.

### Date prompt

`typecase::DatePrompt` is a calendar with a line to type into, which reads what's typed with `typecase-dates`. It's the
card alone, so the app places it, and it holds the keyboard until it says a `DateEvent`.

```rust
use typecase::{DateEvent, DatePrompt};

let prompt = cx.new(|cx| DatePrompt::new("due date", Moment::now(), start, has_a_date, window, cx));
cx.subscribe_in(&prompt, window, |this, _, event, window, cx| match event {
    DateEvent::Chosen(date) => this.set_due(Some(*date), cx),
    DateEvent::Cleared => this.set_due(None, cx),     // ctrl-x, only offered when it was told there's a date
    DateEvent::Dismissed => this.focus_editor(window, cx),
})
.detach();
```

Arrows move a day or a week, Page Up and Page Down a month, Return chooses, Escape or `ctrl-g` dismisses.

### Repeat prompt

`typecase::RepeatPrompt` chooses how often something repeats: a list of the common intervals (`1d`, `1w`, `2w`,
`1m`, `3m`, `1y`) and a line to type another into, as `10d` or `every 3 months`. Under them are the next few dates
it would land on from `start`. Like the Date prompt, it's the card alone and holds the keyboard.

```rust
use typecase::{RepeatEvent, RepeatPrompt};

let prompt = cx.new(|cx| RepeatPrompt::new("repeat", due, task.every.as_deref(), window, cx));
cx.subscribe_in(&prompt, window, |this, _, event, window, cx| match event {
    RepeatEvent::Chosen(interval) => this.set_every(Some(interval.clone()), cx), // `2w`
    RepeatEvent::Cleared => this.set_every(None, cx), // ctrl-x, only offered when there was a Repeat
    RepeatEvent::Dismissed => this.focus_editor(window, cx),
})
.detach();
```

↑ and ↓ move through the list, Return chooses what's typed or else what's highlighted, Escape or `ctrl-g`
dismisses. The Repeat it was given is highlighted, or typed out if it isn't on the list.

### Relative time

`typecase::RelativeTime` shows a moment as `relative_to` says it, and says it again each minute, so `just now`
becomes `1 min ago` while it's on screen. It reads the time from the clock it's given.

```rust
let posted = cx.new(|cx| RelativeTime::new(comment.at, Moment::now, cx)); // `clock` feature on
```

## Quick add

`typecase::QuickAdd` is a line to add something by typing it all at once, from Microfiche's Capture, made general.
As it's typed, it shows under the line what it understood: the date, the dates under keys, and the tags.

- Words that name a kind are filters, as the filter bar reads them: `+home`, `area:ops`, `+"long tag"`. A kind's
  words alone, such as `open`, stay in the title.
- A kind whose key is a date key takes a date from its value and the words after it, up to the next filter:
  `due:+2w`, `due:fri 3pm`, `due:"in two weeks"`. A value that isn't a date stays a filter as typed.
- As many words at the start as read as a date, or else at the end, are the line's own date: `fri 3pm Pay rent`,
  `Pay rent tomorrow`. A number alone, such as `chapter 12`, isn't one, and words in quotes stay in the title.
- What's left is the title. Return adds it, with a title, and empties the line; Escape or `ctrl-g` dismisses.
- The line is gpui-kit's `Input`: a caret, selection, paste and undo, as in any text field. `text(cx)`,
  `set_text(text, window, cx)` and `reading(cx)` read and change it from the app.

```rust
use typecase::{Kind, QuickAdd, QuickAddEvent};

let kinds = vec![Kind::new("tag", "Tag").sigil('+').open(), Kind::new("due", "Due").open()];
let line = cx.new(|cx| QuickAdd::new(kinds, ["due"], Moment::now(), "Add a task", window, cx));
cx.subscribe_in(&line, window, |this, _, event, window, cx| match event {
    // `Pay rent fri 3pm +home due:+2w`: the title `Pay rent`, the date Friday at 15:00,
    // `due` two weeks on, and the filter `tag:home`.
    QuickAddEvent::Added(capture) => this.add(&capture.title, capture.date, capture.date_for("due"),
        capture.values("tag"), cx),
    QuickAddEvent::Dismissed => this.focus_list(window, cx),
})
.detach();
```

The reading, with none of the line, is `typecase_query::capture::Capture::read(text, &kinds, &["due"], now)`, so a
command line can read what's typed to it the same way.

## Agent panel

A panel to talk to your own coding agent in, from Red Pen: Claude Code, Pi, oh-my-pi, Pi in Go, or any agent that
speaks the [Agent Client Protocol](https://agentclientprotocol.com), the program the person already uses, run
headless and signed in as they are, so it's paid for as their own use of it is.

- **Kept to the app's tools.** Claude Code gets the app's MCP server and none of its own tools (`--tools ""`): allowing
  only the app's shell command isn't enough, since it runs commands it judges read-only, such as `ls`, without
  asking. oh-my-pi is run over ACP (`omp acp --tools=`) and gets the same. So do Pi and Pi in Go with MCP built in
  (Pi 1.x): the app's server is written into the folder they work in (`.pi/mcp.json`, `.pig/mcp.json`), which is
  trusted for the run (`--approve`), and only its tools are allowed (`--tools 'mcp__app__*'`). An older Pi has only
  its shell, in that folder with the app's command linked into it.
- **A folder to read**, such as the checkout of the pull request being reviewed, given by `AgentSetup::reads` for
  each conversation (`Briefing::reads` without the panel). The agent may search and read it with its own tools and
  change nothing: Claude Code gets `--add-dir` and only `Read`, `Grep` and `Glob`; Pi and Pi in Go only `read`,
  `grep`, `find` and `ls` beside the app's tools, and the folder's path in their prompt; oh-my-pi the same; an ACP
  agent works in the folder, and is allowed what it asks to read or search there and refused the rest. A conversation
  whose folder changes starts its agent again at its next message, going on with its session.
- **Any ACP agent**, as `AgentKind::Acp`: the app's settings name its command, as an `AcpAgent`, given by
  `AgentSetup::acp`. It gets the app's MCP server, its briefing as its system prompt if it takes one (or else before
  the first message), and is refused permission for anything but the app's own tools, though what it does without
  asking is its own. An agent that needs signing in says how.
- **From the ACP registry**, the list editors such as Zed show: `typecase_agent::registry::Registry::fetch(cache)`
  reads it (an hour old at most), and `registry::prepare(agent, folder, search)` makes one ready as an `AcpAgent`, off
  the main thread, when it's chosen. An npm agent (Codex, Claude) is installed once into a folder of its own at the
  registry's version and run with `node`, as Zed does; a binary one (OpenCode, Cursor) is the one on the `PATH`, or
  else downloaded, checked against its sha256 and unpacked; a Python one is run by `uvx`.
- **Model and effort**, chosen from menus under the header, as the agent offers them (an ACP agent says its own, as
  Codex's 8 models and reasoning efforts), or as Claude Code's and the Pi family's command lines take them
  (`--model`, `--effort`, `--thinking`). An ACP agent takes a choice as it runs; the others are started again with it,
  going on with their session. `AgentEvent::Chose` says what was chosen, for the app to keep and give again through
  `AgentSetup::chosen`. Each ACP agent is also put in its most careful mode (Codex's `read-only`, Cursor's `ask`,
  Claude's `default`, OpenCode's `plan`), so it asks before doing what the app's tools don't, and is refused.
- **A conversation for each thing the app names**, such as a pull request or a Note, and one for nothing in
  particular. Each has its own agent, so one answers while you read another; past three, the one used longest ago is
  ended, and resumed when it's next spoken to. A message sent while the agent answers waits its turn.
- **Kept between runs**, a JSONL file each, with the agent's session id, so it's shown again and the agent goes on
  where it left off: an ACP agent names its own session, which is kept when it does, and resumed (or loaded) next
  time. New Conversation puts the file aside rather than deleting it.
- **On either side, docked or floating**, as `AgentSetup::place` says and `set_place` changes: docked, it's a column
  of the window with a border on its inner edge; floating, a sidebar with rounded corners and a shadow, over the
  app's view, that `slide_in` brings in from its side and `slide_out` takes away, saying `AgentEvent::SlidOut` once
  it's gone (at once when docked, or with reduced motion on). The app positions it either way, and the edge to drag
  is the inner one. `Place::edge(false)` leaves the docked border off, for an app that frames the panel itself.
  Floating, it's dragged by its header out of the way, and a double click on the header puts it back.
  `AgentSetup::on_place` adds a button to the header to float or dock it, telling the app the new `Place` to keep
  (`toggle_floating` does the same for the app's key), and `pill(cx)` is a small "Ask …" button for the app to show,
  and place, where the hidden floating panel was, with a dot while the agent answers or has answered unread; the app
  adds the click that brings the panel back. `has_focus` says whether the keys are in its input.
- **A button to the general conversation** in the header, while the app shows something, and back again;
  `switch_general` does the same for the app's own key, and `on_general` says which is showing. The general one
  stays until switched back, whatever the app shows meanwhile. `set_general_switch` chooses what the header shows: `GeneralSwitch::Arrows`
  (the default, naming where it goes with an arrow), `Toggle` (one button named for the general conversation, pressed
  in while it's on), `Hidden` (the app's key alone), or `Custom`, which the app draws from a `Switching` (whether
  it's on, what the app shows, the general one's name) and the panel makes switch when clicked.
- **The agent chosen in the header**, with `offer_agents(true)`: the agent's name becomes a menu of them all, an
  ACP agent by the name the app's settings give it, and choosing one says `AgentEvent::ChoseAgent` for the app to
  keep, so `AgentSetup::agent` gives it from the next message on. The app then calls `agent_changed`, as it does whenever
  its settings change the agent, so the header asks the new one what it offers.
- **Model and effort before the first message**: the panel asks the agent what it offers as it's shown, off the
  main thread (`typecase_agent::offered`, which starts an ACP agent, begins a session, reads its options and ends it),
  so its menus are there to choose from at once. A choice made before the agent starts is sent as it does, even to a
  conversation it goes on with. The menus are `setting_picker::SettingPicker`s, searchable by name, value or
  provider, each choice with its provider beside it (`Choice::provider`); an app can show the same in its settings.

- **A `/` menu** in the input: the app's commands, given by `AgentSetup::commands` as `SlashCommand`s, then the
  panel's own (`/new` for a new conversation, `/stop`, `/all` for the general one and back), then what an ACP agent
  announces it takes (Codex's, OpenCode's). ↑ and ↓ move, Return or Tab choose, Escape closes it until what's typed
  changes. Choosing the app's says `AgentEvent::Slash(name)`, for the app to do; an agent's is written into the input,
  `/review `, for the rest of the message. The menu's keys are bound over the input's while it's open. An empty
  conversation offers the app's first four as cards, which do the same.
- **While it answers**, a line at the foot of the conversation says what it's doing, beside a spinner. What's sent
  meanwhile is queued under the conversation, to change (✎) or take back (×), and said in turn; the queue is kept
  beside the conversation's file, so it's still there after a quit, with Send it now for the first. The agent's
  thinking is a folded line, a tool call a line with its input as values (`typecase_agent::tool_label`; the JSON as it
  came in its tooltip), a run of tool calls one line with each call's progress, and the header shows how full
  its context is. Your messages and its answers have Copy, and yours Send again, on hover; ↑ in an empty box brings
  back what you last said; Latest goes back to the end. A conversation that finishes while another shows says
  `AgentEvent::Answered(topic)`, for the app to say so, and is counted in the header until it's looked at.
- **Answers' task lists can be ticked.** A tick is kept in the conversation's file, as a line of its own
  (`transcript::Entry::Ticked`), and the agent hears what was ticked and unticked with the next message. Every agent
  is told, after the app's briefing, that answers are Markdown in a narrow panel, and what it does with math and
  diagrams.
- **Math and diagrams**, with the `rich-answers` feature: `$…$` is typeset in a line, `$$…$$` as display math, and a
  code block in `mermaid` drawn as its diagram, in the theme's colours and made smaller to fit the panel (KaTeX and
  Mermaid in Rust, from `typecase-rich`; KaTeX's fonts add about 0.5 MB). One that can't be drawn shows as it was
  written. Without the feature they show as written, and the agent is asked to say them in words or plain text.
  `cargo run --example rich_answers --features driver,rich-answers` shows one, for the driver to take a frame of.

```rust
use typecase::agent::{AgentEvent, AgentPanel, AgentSetup, Briefing, Place, Server, Side, Wording};

let server = Server::new("app", binary.clone()).args(["mcp"]).agent_variable("APP_AGENT");
let setup = AgentSetup::new(
    Briefing::new(prompt, server),
    caches.join("agent"),
    |cx| settings(cx).agent,
    Wording::english("Ask about this Note…", "All Notes", "Ask %{agent} about %{topic}.",
        "Ask %{agent} about any Note.", "Answering… ⌘. stops"),
)
.command("app", binary)
.conversations(config.join("conversations"))
.acp(|cx| settings(cx).acp_agent.clone()) // for AgentKind::Acp
.chosen(|cx, agent| settings(cx).chosen(agent)) // as AgentEvent::Chose said
.reads(|cx, topic| checkout(cx, topic?)) // a folder the agent may read in each conversation, if any
.line_height(1.75)
.place(Place::new(Side::Right, true));
let panel = cx.new(|cx| AgentPanel::new(setup, window, cx));
panel.update(cx, |panel, cx| panel.look_at(Some("plan.md".into()), cx)); // as the app draws
// After keeping AgentEvent::ChoseAgent, or saving settings that change the agent or its ACP command:
panel.update(cx, |panel, cx| panel.agent_changed(cx));
```

`AgentEvent::Link` brings back links in an answer to the app's own things (links to the web open by themselves),
`AgentEvent::Resized` the width to keep, `AgentEvent::Chose` the model and effort, and `AgentEvent::Answered` a
conversation finished in the background. MCP servers of the person's own, another app's or a service's, go beside the app's
with `AgentSetup::servers`, which the Agent settings offer to paste in as JSON with `AgentSettingsSetup::servers`; call
`servers_changed` once the app has kept a change. The apps on this Mac find each other's servers with
`typecase_agent::discovery` (`announce` as the app starts, `found`, and `Decisions` kept in its settings), and ask with
`typecase::found::ask` at launch, `AgentSetup::found` in the panel and `typecase::apps_settings::AppsSettings` in Settings. `stop`, `clear`, `send_in` and
`draft` are the panel's Commands and what the app does with it; the keys and menus are the app's. Running an agent with
no UI is `typecase-agent`: `AgentKind`'s arguments, `Talk` to set up, say to and hear any of them (`typecase_agent::acp`
is the ACP client on its own), and `transcript` for the files.

### Apps settings

`typecase::apps_settings::AppsSettings` is a page's worth of the other apps installed on this Mac, for an Apps page of
the app's Settings of its own: `AppsSettings::new(found, decisions, on_chose).translated(..).group(cx)` gives a
`SettingGroup` with an item for each app found, saying what it offers (its tools, its command, its actions) beside a
switch for whether the agent may use it. Switching one off is Never, so it isn't asked about again. `on_chose` is given
the new `Decisions` for the app to keep; the Agent panel's `servers_changed` follows. It replaces
`AgentSettingsSetup::apps`, which still works but puts the list on the Agent page.

### Extensions settings

`typecase::extensions_settings::ExtensionsSettings` is a page's worth of a folder's Extensions, for an Extensions page
of the app's Settings: `ExtensionsSettings::new(extensions, on_change).title(..).empty(..).translated(..).group(cx)`
gives a `SettingGroup` with an item for each `Extension`, saying what it does and whether it's trusted, beside a
Details… button, Trust… when it asks for more than it's been allowed, and a switch to turn it on and off. Details opens
a dialog with what it can reach, its Commands and the keys bound to them, its Hooks and its README, and Trust or
Revoke. Each change is an `ExtensionChange` (`SetOn`, `Trust`, `Revoke`) given to `on_change`, with the window; the
Extensions and what's been allowed are the app's to keep. `extensions` is read as the group draws, so keep it cheap,
such as a list the app reads when Settings opens and again after each change. An `Extension` with a `problem` can't be
switched or trusted, and says why.
`Extension::switchable(false)` leaves the switch off one the app can't turn off, which keeps Trust… and Details…, and
`ExtensionsSettings::description(..)` replaces the group's line about switching Extensions off, which wouldn't be so
of those.

### Agent settings

`typecase::agent_settings::AgentSettings` is the Agent part of the app's Settings, for the same agents: which one the
panel talks to, an ACP agent from the registry or by a command line of the person's own, and its model and effort.

- **Items, not a page.** `AgentSettings::items(&entity, cx)` gives four `SettingItem`s, Agent, ACP agent, ACP
  command and Model and effort, to put in a `SettingGroup` of the app's, with anything of its own beside them.
- **What's kept is the app's.** It reads the agent, the `AcpChoice` and each agent's `Chosen` through closures, and
  says `AgentSettingsEvent::ChoseAgent`, `ChoseAcp` and `Chose` for the app to keep, as the panel's events do. After
  each, it asks the agent what it offers again. `agent_changed` does the same when the app's settings change the
  agent elsewhere, as from the panel's header.
- **Off the main thread.** The registry is read as it's made, kept an hour in `caches`, and an agent chosen from it
  is made ready there; the agent is asked what it offers as it's made and when it changes. None of it waits on a
  draw.
- **A command of your own** is read by `AcpChoice::command` (a path from `/` or `~`, or a name on the `PATH`, and
  quotes for a part with spaces) and kept with Return or as the box loses focus; one that can't run says why under
  the box.

```rust
use typecase::agent_settings::{AgentSettings, AgentSettingsEvent, AgentSettingsSetup};

let setup = AgentSettingsSetup::new(
    caches.join("agent"), // the panel's folder, whose `bin` leads the PATH
    caches.join("acp"),   // the registry, and the agents it installs
    |cx| settings(cx).agent,
    |cx| settings(cx).acp.clone(),
    |cx, agent| settings(cx).chosen(agent),
)
.translated(|english| t!(english).into_owned());
let agent = cx.new(|cx| AgentSettings::new(setup, window, cx));
cx.subscribe(&agent, |_, _, event: &AgentSettingsEvent, cx| match event {
    AgentSettingsEvent::ChoseAgent(kind) => keep(|settings| settings.agent = *kind, cx),
    AgentSettingsEvent::ChoseAcp(choice) => keep(|settings| settings.acp = Some(choice.clone()), cx),
    AgentSettingsEvent::Chose { agent, chosen } => keep(|settings| settings.set_chosen(*agent, chosen.clone()), cx),
});
let group = SettingGroup::new().items(AgentSettings::items(&agent, cx));
```

## Tour

`typecase::tour` walks someone through the window a step at a time, as driver.js and React Joyride do on the web:
each step dims the window but for what it points at, rings it, and puts a card beside it with a title, a few words,
`2 of 5`, and Skip, Back and Next. Return or → is Next, ← is Back, Escape skips.

- The app marks what a step can point at with `.tour_target("name")`, and a step points at it with `.on("name")`. A
  step can point at an area of the window instead, `.area(bounds)`, or at nothing, for a card in the middle. A name
  that isn't drawn when its step comes shows in the middle too, and a target that moves is followed.
- `.placement(Placement::Right)` says which side the card goes on if there's room, and `.padding(px)` how far the
  dimming stays from the target.
- A step goes on with Next unless it says otherwise: `.advance_on_click()` goes on when its target is clicked, and the
  click still reaches it; `.until("starred")` waits for the app to call `tour.signal("starred", window, cx)`, however
  the person did it. Both let clicks through to the target, and `.interactive()` does for a Next step. The dimmed part
  takes no clicks.
- It says `TourEvent::Shown(at)`, `Done` after the last step, and `Skipped(at)`. When to start it, and remembering it
  was seen, are the app's.

```rust
use gpui_kit::base::Placement;
use typecase::tour::{Step, Tour, TourEvent, TourTargetExt as _};

let tour = cx.new(|cx| Tour::new(vec![
    Step::new("Welcome", "A quick look around."),
    Step::new("Your notes", "Everything you've written.").on("sidebar").placement(Placement::Right),
    Step::new("Make one", "Click New.").on("new").advance_on_click(),
    Step::new("Star it", "Click the star or press S.").on("star").until("starred"),
], cx));
tour.update(cx, |tour, cx| tour.start(window, cx));
// Drawing: `div().child(new_button).tour_target("new")`, and last of the window's children, `self.tour.clone()`.
```

- `.aside()` makes a step wait beside the window rather than over it, for something that takes a while, such as
  signing in or filling in a form: its card in the window's bottom right corner, nothing dimmed or pointed at, and the
  keyboard left where it was. It goes on as the step says, usually `.until(..)`. `TourStyle::aside_inset(right, bottom)`
  moves the card from the corner, over a form's buttons say, and `tour.is_aside()` says whether the step shown is one.
- `.beacon()` makes a step wait as a pulsing dot on its target, with the window left as it is, until the dot's
  clicked or Return pressed, as Joyride's beacons do. `tour::beacon(id, color)` is the dot alone, for a hint. With
  reduced motion on, it holds still.

How it looks is a `TourStyle`, given with `Tour::with_style` or `set_style`. A colour it doesn't set is the theme's.

- `TourStyle::default()` is plain: `.dim(color)`, `.ring(color)`, `.ring_width`, `.ring_radius`, `.gap`, `.card_width`,
  `.card_background`, `.card_foreground`, `.card_muted`, `.card_border`, `.card_radius`, `.accent` (Next) and
  `.font(family)`.
- `TourStyle::hand_drawn()` is drawn with a marker: a wobbly box round the target and the card, hand-drawn buttons, an
  arrow from the card to the target, and Noteworthy, a handwriting face macOS has. `.arrow(true)` puts the arrow on a
  plain tour too. The wobble is the same each frame, so a step's drawing holds still.
- `TourStyle::highlighter()` swipes a highlighter over the target instead (round a tall one, a thick line), with the
  hand-drawn card, its Next swiped too, and an arrow in ink. `.highlight(color)` chooses the pen: a solid colour is
  made see-through, one with its own alpha keeps it.
- `Tour::with_card(|card, window, cx| …)` draws a card of the app's own from a `Card` (its title, body, `at`, `count`
  and how it goes on), with `card.next`, `card.back` and `card.skip` for its buttons. The tour still places it.

```rust
let tour = cx.new(|cx| Tour::new(steps, cx).with_style(TourStyle::hand_drawn()));
let tour = cx.new(|cx| Tour::new(steps, cx).with_style(TourStyle::default().ring(green).card_radius(px(16.))));
```

[docs/tour.md](docs/tour.md) goes through adding one to an app, step by step. `cargo run --example tour` is a pretend
notes app with a tour of each kind of step; its Look button (or L) goes through plain, hand-drawn, highlighter, its own
colours and a card of its own; with the highlighter, the swatches or 1 to 5 choose its colour.

## Toasts

`typecase::Toast` says what just happened in a corner of the window, with a button to take it back: `Archived 3 ·
Undo`. It's gpui-kit's notification, set up one way:

- Bottom-right, stacked with any others; `.corner(Anchor::…)` puts one elsewhere.
- Gone after five seconds (`toast::SHOWN_FOR`, gpui-kit's), but not while the pointer is over the stack.
- `.action(label, run)`, or `.undo(run)`, adds a button. Clicking it runs `run` and closes the toast. Unlike
  gpui-kit's own, a toast with a button still goes by itself; `.stays()` keeps one until it's closed.
- `Toast::error` is marked as an error and stays, as it needs reading.
- `.key("archive")` replaces an earlier toast with the same key, and `toast::dismiss("archive", …)` closes it.
- Each is an alert to accessibility clients, and its button is labelled with what it says.

Write it as Microfiche writes its notices: a few words, past tense, no full stop. `Archived 3`, `Moved to Done`,
`Couldn't archive: the file is read-only`.

```rust
use typecase::Toast;

let undo = self.archive(&chosen, cx);
Toast::new(format!("Archived {}", chosen.len()))
    .key("archive")
    .undo(move |_, cx| undo(cx))
    .show(window, cx);
```

The window must be a gpui-kit `Root`, as `gpui_kit::open_window` makes it.

## Settings window

`typecase::settings` is a settings window's frame: a sidebar of sections, with a search box, and the one chosen
beside it. It's gpui-kit's `Settings`, a page to a section.

- `Section::new(name, draw)` draws itself from the app's state, as a view does; `.icon`, `.description` and
  `.keywords` (for the search box) are optional.
- `Section::appearance()` is the theme picker.
- `Section::page(name, page)` takes a page of gpui-kit's own setting fields, grouped and resettable, as it is.
- `settings::open_window(title, sections, cx)` opens it as a window of its own, or brings forward the one that's
  open. `SettingsFrame::show(name)` goes to a section, and `SettingsFrame` alone fills any view.
- `settings::open(options, cx, build)` is `gpui_kit::open_window` for an app with a settings view of its own. Either
  way the window can be resized but can't go full screen, so a tiling window manager floats it.

```rust
use typecase::settings::{self, Section};

let sections = vec![
    Section::new("General", |_, cx| general_settings(cx)).icon(IconName::Settings),
    Section::new("Accounts", |window, cx| accounts(window, cx)).keywords(["sync", "sign in"]),
    Section::appearance(),
];
let frame = settings::open_window("Settings", sections, cx)?; // on cmd-,
frame.update(cx, |frame, cx| frame.show("Accounts", cx));
```

What a section changes, and saving it, are the app's. Microfiche's settings are a TOML file it reads at start
and opens to edit, with completion; nothing there was general enough to bring.

### Controls

So every app's settings look alike: a switch for something on or off, a `Choice` for one of several things, and a
`FontPicker` for a font. A setting's name goes on the left and its control on the right, as gpui-kit's
`SettingItem::new(name, field)` puts them.

- `settings::Choice::new(id, options, chosen).on_choose(|at, window, cx| …)` is a pop-up button: the option chosen
  on it, and a menu of them all with that one ticked.
- `font_picker::FontPicker::new(presets, chosen, window, cx)` is a pop-up of the families installed, each named in
  its own face, with a box to find one by name. `Preset`s come first, for choices that follow the theme rather than
  name a family, such as "The app's font". It says `FontPickerEvent::Chose(font)`; `show(font)` puts a choice made
  elsewhere, such as a reset, on the button.

```rust
use typecase::font_picker::{Font, FontPicker, FontPickerEvent, Preset};
use typecase::settings::Choice;

Choice::new("refresh", ["1 min", "3 min", "5 min"], Some(1))
    .on_choose(|at, window, cx| set_refresh(at, window, cx));

let presets = vec![Preset::new("app", "The app's font", theme.font_family.clone())];
let picker = cx.new(|cx| FontPicker::new(presets, Some(Font::Preset("app".into())), window, cx));
cx.subscribe_in(&picker, window, |_, _, FontPickerEvent::Chose(font), window, cx| keep(font, window, cx));
```

## Welcome

`typecase::welcome` is a few steps shown at a first launch, and again from the Help menu, from Red Pen's, made
general. The app gives each `Step` a title and what to draw; the window around them is gpui-kit's parts:

- A `Stepper` across the top shows where you are, and a click on a step goes to it.
- The steps are on a `Carousel`, which slides between them and takes ← and → and a trackpad's swipe.
- Back and Next under them, Next being Done at the last, which says `WelcomeEvent::Done` and closes the window.
  Return is Next too, unless a control in the step has the keyboard.
- `KeyList` lists the keys worth knowing first as gpui-kit's `Kbd`s. `KeyLine::action(a)` looks the key up in the
  keymap as it's drawn, so it says what the key is now; `KeyLine::keys("space f s")` takes keys as the keymap writes
  them, `secondary` meaning `cmd` on a Mac, for keys it doesn't hold, such as a vim mode's.

```rust
use typecase::welcome::{self, KeyLine, KeyList, Step};

let steps = vec![
    Step::new("Two Lists", |_, cx| lists(cx)), // drawn each frame, so it can follow the app's state
    Step::new("Keys", |_, _| {
        KeyList::new()
            .context("MainView")
            .line(KeyLine::new("Find any command by name").action(OpenPalette))
            .line(KeyLine::new("Every command, a key at a time").keys("space"))
    }),
];
welcome::open_window("Welcome to Red Pen", steps, cx)?; // or brings forward the one open
```

When to show it, and remembering that it was shown, are the app's. An app whose actions are handled by its views
puts a `WelcomeFrame` in a view of its own that handles them, in a window opened with `welcome::window_options`, as
Red Pen does so `cmd-q` works there too.

## Terminal

`typecase::terminal`, with the `terminal` feature, is a terminal on libghostty-vt, Ghostty's, and a scripted one that
shows how a command line is used: a tool's documentation, its Welcome, its settings for a CLI. The terminal is
gpui-cn's, vendored for gpui-kit 0.9 ([vendor/gpui-cn-terminal](vendor/gpui-cn-terminal/README.md)). Building it needs
Zig 0.17 on the `PATH`; the first build fetches Ghostty's source.

- A `Script` is commands and what they print, in order. `.run(command)` types one a key at a time after the prompt
  and presses Return; `.output(text)` is what it printed, a line to each `\n`; `.comment(text)` prints a dimmed
  `# …` line; `.pause(wait)` waits; `.clear()` clears the screen. `.prompt(…)` changes the green `$ `, `.typing(…)`
  the time between keys, and `.repeats()` starts again after the end.
- `ansi::green`, `red`, `bold`, `dim` and the rest colour the output, as a program's would. Any escape a terminal
  reads will do.
- `ScriptedTerminal::new(script, window, cx)` plays it as soon as it's made. Over its corner, while the pointer's
  on it, are Skip to the end, Replay, and Copy, which copies the commands. `skip`, `replay` and `set_script` do the
  same from code, and `ScriptedEvent::Done` says it reached the end. With reduced motion on, it shows the end at once.
- It's a whole terminal: `ScriptedTerminal::with_config` takes colours and a font, a `TerminalConfig`, and
  `.terminal()` is its `TerminalState`. Text in it can be selected and copied.
- The rest of gpui-cn's terminal is here too: `TerminalState::local` runs the person's login shell, `StreamSource`
  is one the app feeds, `default_key_bindings()` are Ghostty's keys for copy, paste, scrolling and zoom.

```rust
use typecase::terminal::{Script, ScriptedTerminal, ansi};

let script = Script::new()
    .comment("Add a note, due Friday")
    .run("notes add 'Pay rent' due:fri")
    .output(format!("{} Added #12 Pay rent, due Fri 14 Nov", ansi::green("✓")))
    .run("notes ls due:week")
    .output("#12  Pay rent        Fri 14 Nov\n#9   Renew passport  Sun 16 Nov");
let terminal = cx.new(|cx| ScriptedTerminal::new(script, window, cx));
// Drawn at the size of whatever it's put in: `div().h(px(240.)).child(terminal.clone())`.
```

`cargo run --example terminal --features terminal` plays a pretend notes app's commands, over and over; its Shell
button swaps in your own shell.

## Driver

`typecase::driver`, with the `driver` feature, lets a script drive the app while it runs: keys, typing, clicks,
shots, and recordings that become a GIF or an MP4. The windows can stay hidden. The driver draws them itself, so
nothing takes focus and no screen recording permission is needed. The feature turns on gpui-kit's `test-support`,
so keep it out of the build you release.

```rust
#[cfg(feature = "driver")]
if let Ok(socket) = std::env::var("MYAPP_DRIVER") {
    typecase::driver::serve(socket, cx)?; // after the first window opens
}
```

`typecase-drive`, which has no UI dependency, sends one command a line and prints the answer:

```sh
typecase-drive --socket app.sock --wait 30 elements   # waits for the app first
typecase-drive --socket app.sock cmd-k type:inbox enter wait
typecase-drive --socket app.sock click Save changes    # by accessible label; #save by id; 120,40 by point
typecase-drive --socket app.sock shot out.png
typecase-drive --socket app.sock demo demo.script demo.gif   # or .mp4
```

- A line is steps (`j`, `cmd-k`, `click:X,Y`, `click:#id`, `cmd-click:…`, `right-click:…`, `move:…`, `scroll:X,Y,DY`,
  `drag:X1,Y1,X2,Y2`, `type:word`, `wait`, `wait:250`), written as the apps' `*_KEYS` are, or a command: `click <target>`, `type <text>`,
  `shot <file>`, `record <folder> [fps] [--events]` and `stop`, `windows`, `window <n|newest>`, `elements`,
  `action <name> [json]`, `actions`, `reduce-motion on|off`, `transcript <file|stop>` and `quit`. `help` lists them.
- Commands act on the newest window, or the one `window` chose. Points are the window's, half a 2x frame's pixels.
- An id or label is what gpui-kit's test support observes: the kit's components already, an app's own elements
  with `.test_support()`, which does nothing in other builds. `elements` lists them, with roles, labels, values
  and bounds, and `actions` lists what the focused element can run, with its keys.
- A recording keeps the app's pace and draws a pointer where the last click or move left it. Clicks glide it there,
  and typing goes a character at a time, so a viewer can follow. The keys pressed show in a pill at the foot of
  the frame as macOS writes them (`⌘K  inbox  ↩`), in San Francisco from the system, and fade a moment after. `demo` records a script (one command a line, `#` for a
  comment) and makes the video with ffmpeg, or the GIF with gifski if it's installed, at half the window's scale.
- For a video editor that draws its own pointer, click rings and key caps (demoreel's clip scene), `record <folder>
  [fps] --events` leaves them out of the frames and writes `events.json` beside them at `stop`;
  `typecase-drive demo script.txt out-folder --events` does that for a script, with no video made. The frames count
  from `00000.png`, so a frame number in the list is the frame file's and the encoded video's own:
  `{"fps":30,"frames":N,"events":[{"frame":15,"kind":"key","key":"cmd-k"},{"frame":76,"kind":"click","x":552,
  "y":312,"held":""},{"frame":90,"kind":"hover","x":40,"y":40}]}`; a scroll is `{"kind":"scroll","x":…,"y":…,"dy":…}`
  and a drag `{"kind":"drag","x":…,"y":…,"x2":…,"y2":…}`. Typed text is a `key` a character (`space`,
  `enter` and `tab` named), a click's `held` is what was written before `click:` (`cmd-`, `right-`), and positions are
  the window's points from its top-left, where a click lands or the pointer arrives. Red Pen's recorder wrote the same
  file. `scroll:X,Y,DY` scrolls what's at the point (or `#id`) by DY points, down when positive, spread over ten frames in
  a recording; `drag:X1,Y1,X2,Y2` (or `drag:#from,#to`) presses, moves in eight steps and lets go.
- `transcript <file>` adds each command that does something to the app to the file, as it's done, so a session
  driven by hand becomes a script to `run` or `demo` again. What only looks (`elements`, `shot`) is left out, and
  so is a command that failed.
- A hidden window doesn't hear the system appearance change, so give the app light or dark when it starts.
- `cargo run --example driven --features driver` is a small window to try it on, with `examples/driven.script`.
  The tour example takes the driver too, with `TYPECASE_DRIVER_SOCKET` set: `examples/tour*.script` are its demos.

## Charts

`typecase::charts` draws a dashboard's charts in GPUI's own elements, as Boiler Room's Overview has them: a `Waffle`
of squares, one for each thing counted; `Bars`, stacked, one for each day; a `Strip` of one thing's last results, as a
CI page shows a job's runs; and a `Stat`, one count large. A `ChartCard` is the box they sit in, with a title and a
few words at its other end. The charts keep nothing between frames: build them from the app's state as it draws.

Each is given its `Series`, the kinds it counts in their colours, and what it counts as `Mark`s or `Bar`s naming a
series by index. A mark's id is the thing's own, such as a run's number; its tooltip and click are the app's.

```rust
let series = vec![
    Series::new("Succeeded", theme.success.opacity(0.45)),
    Series::new("Failed", theme.danger),
];
ChartCard::new().title("The last 100 runs").child(
    Waffle::new(series.clone()).marks(runs.iter().map(|run| {
        // Oldest first: the newest fill the grid, and fewer leave outlines.
        Mark::new(SharedString::from(format!("run-{}", run.id)), run.failed as usize)
            .tooltip(run.when.clone())
            .on_click(cx.listener(move |this, _, _, cx| this.open(run.id, cx)))
    })),
);
Bars::new(series).bars(days.iter().map(|day| {
    Bar::new(day.key, day.label).count(0, day.good).count(1, day.failed).is_current(day.is_today)
}));
```

A bar's tooltip is its label and each series' count unless it's given one. `Bars::most` is the scale, for a
`ChartCard::aside` such as `most 79`; `charts::percent` rounds a share the way the legend does.

`just demo` opens `demo/`, a made-up fleet's dashboard with every chart.

## Shell

The window Phin Tech's apps share, as Red Pen draws it: rounded panels standing on the window's own colour, with the
title bar, a sidebar, the gutters and the footer on that colour too. Each part is a styled element the app goes on
building, with its own children, ids, sizes and handlers; none keeps state or says anything of its own. When and why
to use each is the typecase skill's `DESIGN.md`.

```rust
use typecase::shell::{self, Footer, Lead};

shell::window(cx)
    .child(shell::title_bar(cx).child("Red Pen"))
    .child(
        shell::columns(Lead::Sidebar)
            .child(sidebar)
            .child(shell::panel(queue_has_keys, cx).w(rems(queue_width)).child(queue))
            .child(shell::panel(pull_has_keys, cx).flex_1().child(pull)),
    )
```

- `window`, `title_bar` and `columns(Lead)`: the window on its colour (`window_colour`, the theme's sidebar
  colour), its title bar with no line under it, and the row of panels with the `GUTTER` between and round them.
  `Lead::Panel` keeps the gutter on the left too, for a window without a sidebar.
- `panel(active, cx)`: rounded (`panel_radius`) with a soft shadow, outlined in `active_outline` while it has the
  keys. The app gives it its width or `flex_1`.
- `recessed(cx)`: a list set back in a panel (`recessed_colour`), with `hairline` for the one edge that meets the
  content: `shell::recessed(cx).border_r_1()`.
- `floating()` and `corner()`: places in a `relative` panel for what floats over it, `FLOAT_INSET` from its edges:
  down its right side, as a floating Agent panel, or in its bottom-right corner, as the panel's `pill`.
- `chip(showing, cx)`: a tab or choice, the one showing in `chip_fill` and the accent, the rest `raised` under the
  pointer. `count(n, cx)` is a small number beside a tab's name.
- `badge(Tag::danger())`: a gpui-kit `Tag` outlined and round, for a state that should stand out, with an icon and
  words. `label_chip(name, colour)` is a label someone else coloured, neutral with a dot of its colour, and
  `code_chip(text, cx)` a branch or path in running text.
- `sidebar_row(shown, cx)`: a row on the window's colour, the one shown in the list's selection colour.
- `Footer::new().busy(refreshing).line(…).error(…)`: what the app says about itself, a short line each, wrapping,
  with a spinner beside the first while it's a wait.

Every colour a part uses is a function of the theme, so an app drawing something of its own in the shell's terms uses
the same ones. Typecase's tests hold text to 4.5:1 on the window, recessed, chip, raised and card colours, muted text
on all but the chip, and the panel with the keys to a plainer edge than the rest, in every bundled theme.

## Using it

```toml
typecase = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" }
# With the terminal, which needs Zig 0.17 to build: features = ["terminal"]; with the driver: features = ["driver"]
typecase-leader = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
typecase-query = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
typecase-dates = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
typecase-agent = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
typecase-list = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
typecase-keychain = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # macOS
typecase-vim = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
typecase-modal-editor = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" }
typecase-drive = { git = "ssh://git@git.house.48farragut.com:2222/sam/typecase.git", tag = "v0.26.0" } # headless
```

Cargo needs `net.git-fetch-with-cli = true` (in `.cargo/config.toml`) to fetch it over SSH with your own key. Next to
a checkout of Typecase, `typecase = { path = "../typecase" }` works too, and is quicker to change both at once.

Typecase also carries a patched `gpui-base` that apps take from the same tag, with one `[patch.crates-io]` line.
It changes nothing an app doesn't ask for; [vendor/README.md](vendor/README.md) says what it adds and how to use it.

`just check` runs formatting, clippy and the tests. `just check-vendor` runs the patch's own tests.

## Theme

Call `typecase::theme::init(cx)` after `gpui_kit::init(cx)` and before opening windows. It installs the bundled
themes and shows Typecase's cream/charcoal pair in the current appearance. Views use `cx.theme()`; apps manage their
text scaling.

| Family         | Light               | Dark                                  |
| -------------- | ------------------- | ------------------------------------- |
| Typecase       | `Typecase Light`    | `Typecase Dark`                       |
| Gruvppuccin    | `Gruvppuccin Light` | `Gruvppuccin Dark`                    |
| Nightbrew Cove | (none)              | `Nightbrew Cove`                      |

What's shown is a `ThemeSettings`: an `Appearance` (`Light`, `Dark` or `System`) and a theme for each mode, so light
can be Gruvppuccin while dark is Nightbrew. Its fields are plain for saving; `Appearance::name`/`from_name` read and
write it as text. With the `serde` feature both are `Serialize` and `Deserialize`, as
`{"appearance": "system", "light": "Gruvppuccin Light", "dark": "Nightbrew Cove"}`; a part left out is the default.
A name that isn't installed, or is for the other mode, falls back to Typecase's.

```rust
use typecase::theme::{self, Appearance, ThemeSettings};

theme::init(cx);
theme::apply(ThemeSettings::new(Appearance::System, "Gruvppuccin Light", "Nightbrew Cove"), cx);
theme::on_change(cx, |settings, cx| save(settings, cx)); // after any change, from code or the picker

// In each window's root view, while it lives:
self._appearance = theme::follow_system(window, cx);
```

`set_appearance` and `set_theme(mode, name)` change one part. `themes(mode)` lists what's installed for a mode,
including any theme the app loads into gpui-kit's `ThemeRegistry` itself.

`families()` groups the installed themes by name: a theme's family is its name without a last `Light` or `Dark`, so
`Solarized Light` and `Solarized Dark` are a pair, and a name with neither is a family of its own.
`set_family("Gruvppuccin")` chooses a family for both modes in one change, or for its one mode if that's all it has.

`preview(Some(name))` shows a theme everywhere, in its own mode, without choosing it, and `preview(None)` puts the
chosen theme back. `on_change` doesn't hear previews. Swatches preview while hovered, so an app that hides the
picker while the pointer is on one calls `preview(None)`.

The controls keep no settings of their own; render them where they're wanted:

- `ThemePicker::new(id)`: a settings section with the appearance, a button for each family to use it for both modes,
  and a row of swatches for each mode. The arrow keys move between swatches, and Return or Space chooses one.
- `AppearanceSwitch::new(id)`: Light, Dark and System as one segmented control, each with a sun, moon or monitor;
  `.icons_only()` leaves the names to tooltips, for a toolbar. `Appearance::icon()` gives the icon alone. The icons
  are Lucide's (ISC, `assets/icons/LICENSE-LUCIDE`), carried in Typecase so apps needn't add them.
- `ThemeSwatch::new(name)`: a card in a theme's own colours. Clicking it, or Return or Space while it has the
  keyboard, chooses the theme for its mode; hovering it previews the theme. Tab reaches it, and a ring shows when it
  has the keyboard.

A card on a panel, such as a note's thread, a popover's body or an input's box, is drawn in the kit's `group_box`, a
step above `background` in every theme, so window (`sidebar`), panel (`background`) and card read as three levels.
The Agent panel's starter cards are.

`typecase::theme::init_with(cx, |theme| …)` lets an app add to every theme it shows, such as its fonts or its own
syntax colours; it sees each theme as it's switched to, and what it sets wins over the theme's. A colour key the kit
doesn't know is dropped silently (links are `link`, not `link.foreground`), so test that a new one arrives.

### Themes from a folder

`theme::load_folder(path, cx)` offers every gpui-kit theme file (`*.json`) in a folder alongside the bundled themes,
in the picker too, and reloads them when a file there is added, changed or removed. The app's refinements reach them
as they reach the bundled ones. gpui-kit watches one folder at a time, and its reload drops other themes the app
loaded into the registry itself; Typecase's stay.

### Code

Every bundled theme has syntax colours for gpui-kit's code views, in its `highlight` section, so code looks like the
rest of the theme. Typecase's are Microfiche's. Gruvppuccin Light darkens the palette's red, peach, yellow, green and
teal so they read on its cream. The kit spells the editor's own colours one way with its `tree-sitter` feature
(`editor.background`) and another without (`editor_background`), so the files give both.

### Checking a theme

`theme::contrast(a, b)` is the WCAG contrast ratio between two colours. `theme::check(name, cx)` lists what's hard to
read in an installed theme as the app refines it, as `Problem`s: text and muted text on pages, sidebars, selected
rows and popovers, links and the status colours, and a primary button's text, all at 4.5:1, and each syntax colour
on the code background at 4.5:1, or 3:1 for comments. An app can test its own themes with it:

```rust
for name in theme::themes(ThemeMode::Dark, cx) {
    assert!(theme::check(&name, cx).is_empty(), "{:?}", theme::check(&name, cx));
}
```

Every bundled theme is tested this way.

### Leader commands

`theme::leader_bindings()` is a `theme` group for an app's leader menu: `n` and `p` for the next and previous theme in
the mode shown, `t` to swap light and dark, and `l`, `d` and `s` for light, dark and the system's. `theme::run(name,
cx)` does one, saying whether it was one of these, so an app can try it before its own:

```rust
let leader = Leader::new(Binding::group("leader", vec![('t', theme::leader_bindings()), …]));
if let Press::Run(name) = leader.press(key) {
    if !theme::run(&name, cx) {
        this.run(&name, cx);
    }
}
```

The themes are compiled into the library from `assets/themes/`. Gruvppuccin and Nightbrew Cove are made from the
MIT-licensed palettes of [Gruvppuccin](https://github.com/sandboxws/gruvppuccin) and
[Nightbrew](https://github.com/urtaav/nightbrew-theme); their licences are in
[assets/themes/LICENSES.md](assets/themes/LICENSES.md).
