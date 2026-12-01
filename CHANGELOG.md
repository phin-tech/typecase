# Changelog

What changed in each Typecase release, newest first. Every crate in the workspace shares the version, and apps take
them from the tag of the same name, `v0.14.0`.

## 0.30.5 — 2026-12-01

### Added

- `settings::open`, which opens a window as `gpui_kit::open_window` does but keeps it out of full screen, so a tiling
  window manager floats it. An app that opens its settings window itself calls it in place of
  `gpui_kit::open_window`. `cargo run --example settings` shows it.

### Fixed

- `settings::open_window`'s window can't go full screen, as a settings window shouldn't. It can still be resized.
  Nothing for an app to change.

## 0.30.4 — 2026-11-30

### Fixed

- The palette, key help, quick add, and the date and repeat prompts are never wider than the window. A palette row's
  label or shortcut that doesn't fit loses its middle, where a long one widened the palette past both sides of the
  window, and key help's columns go beneath each other in a window too narrow for them. The repeat prompt's width is in
  rems. They keep a margin of 0.75rem on each side, so an app that gives one a window exactly its width makes the
  window that much wider.

## 0.30.3 — 2026-11-27

### Added

- The Agent panel's header and its part of Settings offer an ACP agent's mode beside its model and effort, kept for
  the agent with them (`Chosen::mode`, `Chosen::mode()`, and `SettingKind::is_kept` for the kinds that are). A
  session begun or gone on with is put in the mode chosen if the agent offers it, or else the most careful, as before.
  An app that keeps `Chosen` with serde keeps the mode too: nothing for it to change.

### Changed

- `plan` is no longer one of the careful modes (`settings::CAREFUL`): Cursor's and Claude's plan modes only write a
  plan, and never call the app's tools, so an agent offering no other careful mode is left in its own.

## 0.30.2 — 2026-11-27

### Fixed

- The filter bar's picked suggestion, the one Return takes, is filled with the theme's primary colour and its words in
  the primary's foreground, as a menu's chosen item is. The accent it had was too near the popover in some themes
  (1.25:1 in Typecase Light) to tell which row was picked. Nothing for an app to change.

## 0.30.1 — 2026-11-23

### Added

- `typecase::tour`: `Step::aside()`, a step that waits beside the window rather than over it, for something that takes
  a while such as signing in: its card in the window's bottom right corner, nothing dimmed, and the keyboard left to
  the app. `TourStyle::aside_inset` moves the card, `Tour::is_aside` says whether the step shown is one, and `Card` has
  an `aside` field for a card of the app's own. Nothing for an app to change.

## 0.30.0 — 2026-11-22

### Added

- The driver can record clean: `record <folder> [fps] --events`, and `typecase-drive demo <script> <folder> --events`,
  leave the pointer and the keys' pill out of the frames and write an `events.json` beside them (`fps`, `frames` and
  an `events` list of `key`, `click` and `hover` on the frame they happened), for a video editor such as demoreel to
  draw its own. Frames of a clean recording count from `00000.png`. A recording without `--events` is as it was.
  `typecase_drive::Command::Record` has a new `events` field, which only the driver reads: nothing for an app to change.
- The driver has `scroll:X,Y,DY` (or `scroll:#id,DY`) and `drag:X1,Y1,X2,Y2` (or `drag:#from,#to`) steps, with
  `scroll` and `drag` events in a clean recording's `events.json`, so an app that scrolls or drags in its demos can
  use the driver. `typecase_drive::Step` has two new variants, `Scroll` and `Drag`: a `match` on it in an app needs
  arms for them. The driver is the only thing that matches on it.

## 0.29.0 — 2026-11-17

### Added

- `typecase::shell`, the window Phin Tech's apps share, as Red Pen draws it: `window`, `title_bar`, `columns`,
  `panel`, `recessed`, `floating`, `corner`, `chip`, `count`, `badge`, `label_chip`, `code_chip`, `sidebar_row` and
  `Footer`, with the colours they derive from the theme as functions. Nothing for an app to change; an app adopting
  the look replaces its own versions with these.
- The typecase skill's `DESIGN.md`, the design language those parts keep, which the skill points to before laying
  out or styling a window.

### Changed

- `theme::check` wants text and muted text to read on sidebars too, the window's colour in an app drawn as panels on
  it. Typecase Light's muted ink is a hair darker (`#655E5A`, was `#6B6460`) to pass: it was 4.3:1 on the sidebar.
  An app whose tests pin the shared palette changes `0x6b6460` to `0x655e5a` there; one with its own themes may find
  new problems in its theme test.

## 0.28.7 — 2026-11-17

### Added

- `Place::edge(false)` (`Place::has_edge`) draws a docked Agent panel without the border on its inner edge, for an app
  that frames the panel itself, such as in a rounded panel of its own. `Place::new` and `Place::default` keep the
  edge, so nothing changes for an app that doesn't ask.
- `AgentPanel::has_focus(window, cx)` says whether the keys are in the panel's input, for an app that marks the part of
  its window that has them.
- `AgentSetup::on_place` puts a button in the panel's header to float it or dock it, and is told the new `Place` to
  keep; `AgentPanel::toggle_floating` does the same for the app's own key. Without `on_place` there's no button.
- A floating panel is dragged by its header out of the way of what's under it, and a double click on the header puts
  it back where the app placed it. Nothing for an app to change.
- `AgentPanel::pill(cx)`, a small "Ask Claude Code" button for the app to show where the hidden floating panel was,
  with a dot while the agent answers or has answered unread. The app places it and adds the click that brings the
  panel back.
- An empty conversation offers the app's first four commands (`AgentSetup::commands`) as cards, each doing what
  choosing it from the `/` menu does. Nothing for an app to change.
- `typecase_agent::tool_label`, a tool call's input as a person reads it, which the panel now shows: a flat object's
  values joined with " · " (`{"pull":"acme/api#2"}` is `acme/api#2`), and anything else as it came. The input as it came
  is in the line's tooltip, and kept unchanged in the conversation.

### Changed

- The Agent panel's input draws its own frame, whose edge tints toward the theme's `ring` while it has the keys,
  rather than the kit's full-strength ring, which the app's primary buttons share. Nothing for an app to change.

## 0.28.6 — 2026-11-17

### Fixed

- An editor's menu of fixes is as wide as its longest row. It was measured by its first, which says what is wrong and
  is often the shortest, so longer fixes were cut off. Nothing for an app to change.

## 0.28.5 — 2026-11-17

### Added

- An editor's menu of fixes, the one `cmd-.` opens, takes `tab` and `shift-tab` to move down and up it and round the ends,
  and `enter` and `escape` in any mode, with `down`, `up`, `j`, `k`, `ctrl-n` and `ctrl-p` too where keys are commands.
  Normal mode used to take every one of them for itself. Nothing for an app to change.
- `gpui_kit::component::input::CodeActionMenuStyle`, a global an app sets for the size of that menu's text and a fixed
  height for its rows, so they can sit on the grid of the editor's own lines. Unset, the menu is as it was.

### Changed

- The menu's chosen row is drawn in the theme's primary colour and its text, and the row under the pointer in the
  same colour lightened, where the accent was often too close to the menu's own colour to see. `gpui-component` is
  vendored for this, as `gpui-base` is: apps add it to their `[patch.crates-io]` from the same tag.

## 0.28.4 — 2026-11-15

### Added

- `Extension::switchable(false)` leaves the switch off an `Extension` the app can't turn off, which keeps Trust… and
  Details…, and `ExtensionsSettings::description` says something of the group in place of its line about switching
  Extensions off. Both are for an app whose Extensions are always on and only have to be allowed, as widgets are.
  Nothing for an app to change.

## 0.28.3 — 2026-11-15

### Added

- `typecase::extensions_settings`: a folder's Extensions for an app's Settings, each with a switch, Trust… and a
  Details… dialog of what it can reach, its Commands and keys, its Hooks and its README, where it can be trusted or
  revoked. The app supplies the `Extension`s and makes each `ExtensionChange`. Nothing for an app to change.

### Fixed

- oh-my-pi, given a folder to read, is asked for `read`, `grep` and `find`, not `ls` too: it has no `ls` and refused to
  start (`Unknown tool in --tools: ls`), so an app that reviewed a pull request through it, as `redpen review` does,
  failed at once. Nothing for an app to change.

## 0.28.2 — 2026-11-14

### Changed

- The filter bar's suggestions are keyed by their label, not their place in the list, so one that re-filters under the
  pointer keeps its hover and click state. Nothing for an app to change.
- The `typecase` skill links to the `gpui-kit` and `gpui-kit-design-guides` skills, and says how to size in rems from
  points. An app that links the skill links those two beside it.

## 0.28.1 — 2026-11-13

### Added

- `typecase::charts`: `Waffle`, `Bars`, `Strip`, `Stat` and `ChartCard`, a dashboard's charts in GPUI's own
  elements, given `Series` and `Mark`s or `Bar`s, with tooltips and clicks. The README's Charts section has them.
- `demo/`, the charts with made-up data: `just demo`.

### Changed

- The palette, help sheet, date and repeat prompts and quick add stand off the window in the theme's
  `popover.background`, where they were its `background`. Typecase's themes lift it further: Nightbrew Cove, Typecase
  Dark and both light themes, whose popovers matched the page. gpui-kit's menus and popovers take the new colour too.
  An app's own theme sets `popover.background` for the same lift.

## 0.28.0 — 2026-11-13

### Added

- `ModalEditor::set_yanks_on_clipboard(true)` has `y`, `d`, `c`, `x` and `p` share the system clipboard, as Vim's
  `clipboard=unnamed`, and `ModalEditor::set_clipboard` changes how it's written and read, by `copy` and `cut` too: a
  `Clipboard` of the app's own `write` and `read`, or `Clipboard::system()`, the plain one. Without either, nothing
  changes.
- `typecase_vim::Buffer::yanked` hears what an operator took, and `Buffer::to_paste` gives what `p` pastes in place of
  the register. Both default to doing nothing.

### Changed

- `QuickAdd`'s line is gpui-kit's `Input`, so it has a caret, selection, paste, undo and composed characters, where it
  could only be typed onto the end and erased from it. Return, Escape and `ctrl-g` do as they did.
- **Breaking:** `QuickAdd::text` and `QuickAdd::reading` take `cx` (`&App`), and `text` gives a `SharedString`;
  `QuickAdd::set_text` takes `window` before `cx`. An app that calls them passes them on.

## 0.27.1 — 2026-11-13

### Changed

- A suggestion ending in `/` that Tab takes in a searched list waits for more, as one ending in `:` does, so a folder
  goes on to what's in it: `essays/` rather than `essays/ `. An app that took the space back out itself can stop.

## 0.27.0 — 2026-11-13

### Added

- Task lists in the agent's answers can be ticked. A tick is kept in the conversation's file
  (`transcript::Entry::Ticked`, read back by `transcript::answers`), and the agent hears what was ticked and unticked
  with the next message.
- Every agent is told, after the app's briefing, what the panel shows of an answer: Markdown in a narrow panel, tables
  and code kept narrow, task lists that can be ticked, and what it does with math and diagrams. An app's briefing
  needn't say so itself.
- The `rich-answers` feature typesets math in answers (`$…$` in a line, `$$…$$` as display math) and draws a code block
  in `mermaid` as its diagram, in the theme's colours, made smaller to fit the panel. It's KaTeX and Mermaid in Rust,
  from the new `typecase-rich` crate, and adds KaTeX's fonts, about 0.5 MB. An app turns it on with
  `features = ["rich-answers"]`; without it, math and diagrams show as written.

### Changed

- **Breaking:** `transcript::Entry` is `#[non_exhaustive]` and has `Ticked`, so an app that matches it adds a `_` arm,
  and one added later breaks nothing. A version of Typecase without `Ticked` skips those lines.
- Typecase is on gpui-kit 0.9.1 (gpui-pre 0.3.12), a patch release with nothing to change for it. An app pins
  `gpui-kit = "=0.9.1"` and takes the patched `gpui-base` from this tag; the patch is the same, reapplied to 0.9.1.

## 0.26.2 — 2026-11-12

### Added

- `Briefing::reads(folder)` lets the agent read a folder with its own tools, beside the app's, such as the checkout of
  the pull request being reviewed. Claude Code gets `--add-dir <folder>` and `--tools Read,Grep,Glob` (not added to
  `--allowedTools`, so a read outside the folders it works in is still refused); Pi and Pi in Go add `read`, `grep`,
  `find` and `ls` to their `--tools` and are told the folder's path, still working in the app's folder, where their
  project file is; oh-my-pi gets `--tools=read,grep,find,ls`; an ACP agent's session works in the folder, and it's
  allowed what it asks to read or search there (a `read` or `search` tool whose locations are all in the folder), and
  still refused any edit, delete, move or command. Nothing is written into the folder.
- `AgentSetup::reads(|cx, topic| …)` gives each conversation its folder, by its topic. It's asked as each message is
  sent, so a conversation whose folder has changed, as when a pull request has a new head and so a new checkout,
  starts its agent again, going on with its session. An app that gives none changes nothing.

## 0.26.1 — 2026-11-12

### Added

- `typecase::apps_settings::AppsSettings` lists the other apps installed on this Mac as a `SettingGroup` for an Apps
  page of the app's own Settings: each app found, what it offers, and a switch for whether the agent may use its tools.
  Apps move to it from `AgentSettingsSetup::apps`, by not calling that any more, and give the group a page.

## 0.26.0 — 2026-11-12

### Added

- The apps on this Mac find each other (`typecase_agent::discovery`). Each announces its MCP server, command line and
  the actions it offers others as it starts, with `discovery::announce`, in a folder they share
  (`~/Library/Application Support/tech.phin/mcp`), and reads the others' with `discovery::found`, leaving out itself
  and any deleted. What the person says about each is the app's to keep as `discovery::Decisions` in its settings
  (`[apps]`): `Decisions::servers` are the allowed apps' servers, read from their announcements each time, so an app
  that's moved or updated is still reached, and `Decisions::undecided` the ones not yet answered about.
- `typecase::found::ask` asks about the apps found in a dialog, as an app starts: Allow or Never for each, and Not Now
  for the rest, which are asked about again.
- `AgentSetup::found` has the Agent panel ask about the first app not yet answered about, at its top: Allow, Not now
  (not asked again while the app runs) or Never, said as `AgentEvent::Found`.
- `AgentSettingsSetup::apps` adds Your other apps to the Agent settings, a switch for each app found, said as
  `AgentSettingsEvent::ChoseApps`.
- `Server::cli` names a server's program as a command line too: the Agent panel puts it on the agent's `PATH`, and
  tells a Pi without MCP it's there. `discovery::Action` is something an app offers the others to do, run as its
  command line with `{url}` and `{text}` put in its arguments.

### Changed

- **Breaking:** `AgentEvent` has `Found` and `AgentSettingsEvent` has `ChoseApps`, so an app that matches either whole
  adds the case.

## 0.25.0 — 2026-11-12

### Added

- The person's own MCP servers, beside the app's: another app's, such as Corkboard's, or a service's. Their tools are
  the agent's too. `Briefing::with_servers` gives them to an agent: Claude Code has them in its `--mcp-config` and
  `--allowedTools`, Pi and Pi in Go in the project file and `--tools`, an ACP agent in its session, and is allowed
  their tools when it asks. `Server` takes an environment (`Server::env`), as for an API key.
- `AgentSetup::servers` reads them as the app keeps them, as each agent starts, and `AgentPanel::servers_changed`
  starts the agents running again at their next message, going on with their sessions, so they're given the new ones.
- `AgentSettingsSetup::servers` adds an MCP servers item to the Agent settings: each kept, with a button to take it
  away, and Paste from Clipboard, which takes their JSON as it's written for Claude Desktop or Cursor
  (`{"mcpServers": {…}}`), the servers without it around them, and adds them in place of any of the same names. It
  says `AgentSettingsEvent::ChoseServers` for the app to keep. `typecase_agent::servers_from_json` and
  `servers_to_json` read and write that JSON.

### Changed

- **Breaking:** `AgentSettingsEvent` has `ChoseServers`, so an app that matches it whole adds the case.

## 0.24.0 — 2026-11-12

### Added

- The Agent panel queues what's sent while its agent answers: Return no longer waits for the answer to end. Each
  queued message shows under the conversation, marked Waiting to send, to change (back into the box) or take back,
  and is said in turn once the agent is done. Stop, or the agent ending, puts what was still waiting in the
  conversation, unanswered. The queue is kept beside the conversation's file (`transcript::queue_file`,
  `read_queue`, `write_queue`), so it's there after a quit, with Send it now for the first.
- While the agent answers, a line at the foot of the conversation says what it's doing (Thinking…, Using a tool…,
  Writing…) beside a spinner, where the answer comes in.
- The agent's thinking is heard (`Heard::Thought`) and shown as a folded line, Thinking… then Thought, that a click
  opens. It isn't kept in the conversation's file.
- Each tool call shows where it's got to: a spinner while it runs, a tick once done, a cross if it failed
  (`Heard::ToolEnded`). Two or more in a row are one line, `4 tool calls · the last`, saying how many failed, that a
  click opens and closes.
- The header shows how full the agent's context is (`Heard::Usage`): a share and a bar where the agent says how much
  it holds (Claude Code at the end of each answer, ACP agents as they go), red past four fifths, or the tokens alone.
- Copy on your messages and the agent's answers, and Send again on yours, show on hover. ↑ in an empty box brings back
  what you last said. A Latest button goes back to the end of a conversation scrolled up from it.
- A conversation that finishes answering while another shows is counted in the header, "answered elsewhere", until
  it's looked at, and says `AgentEvent::Answered(topic)` for the app to say so.

### Changed

- **Breaking:** `Heard::Tool` has the call's `id`, and `Heard` has `Thought`, `ToolEnded` and `Usage`; `AgentEvent` has
  `Answered`. An app that matches either whole adds the cases.
- A selection shows plainly in every theme. gpui-kit draws one at 30% opacity at most, so each theme's
  `selection.background` is now the colour that shows about twice as light as the background at that, in a dark
  theme, where they showed at 1.2 to 1.3 and could hardly be seen. Nightbrew Cove's is `#A0C4FF`.
- The docked Agent panel has a background of its own and keeps to its bounds, as the floating one did, so in a
  narrow window the app's view running on under it no longer shows through.
- Everything in the conversation can be selected: what you said, the tool calls and the agent's failures, as its
  answers could be. What you said is shown as written, not read as Markdown.
- New words for apps that translate the panel: Waiting to send, Change it, Don't send it, Send it now, Thinking…,
  Thought, Using %{tool}…, Writing…, ⌘. stops, %{count} tool calls, %{count} failed, Copy, Send again, Latest,
  %{tokens} tokens, %{tokens} of %{window} tokens of context used, %{count} answered elsewhere.

## 0.23.0 — 2026-11-11

### Added

- `typecase::zoom`: `Zoomed` draws what it wraps with the rem scaled, so a canvas or a board zooms with its text,
  and `step`, `wheel` and `pinch` give the zoom ⌘= and ⌘-, ⌘ with the wheel, and a pinch make, between `OUT_MOST`
  and `IN_MOST`. From Corkboard's board.
- `typecase::pan::Pan` moves around a scrolling part held and dragged, within its edges. From Corkboard's board.
- `Filters::only`, `also` and `hide`, for a menu on a value shown elsewhere, as a board's column, and `Filters::keeps`,
  whether the filters let a value through. From Corkboard's column filters.
- `typecase::agent_settings::AgentSettings`, the Agent part of an app's Settings that Microfiche and Red Pen each had
  their own of: the agent, an ACP agent from the ACP registry (installed into the app's caches as it's chosen) or by
  a command line of the person's own, and the agent's model and effort as it offers them. It gives the app
  `SettingItem`s and says what was chosen as `AgentSettingsEvent`s, for the app to keep. An app can drop its own.
- `typecase_agent::AcpChoice`, an ACP agent from the registry or by a command line, as both apps kept it, with
  `AcpChoice::command` reading the line and `own_command` writing it back.

- The Agent panel's `/` menu: typing `/` at the start of a message offers the app's commands
  (`AgentSetup::commands`, each a `SlashCommand`), the panel's own (`/new`, `/stop`, `/all`), and the commands an ACP
  agent announces (`Heard::Commands`, each an `AgentCommand`). ↑ and ↓ move, Return or Tab choose, Escape closes it.
  The app's say `AgentEvent::Slash(name)`; an agent's is written into the input for the rest of the message.

### Changed

- **Breaking:** `AgentEvent` has `Slash`, and `typecase_agent::Heard` has `Commands`, so an app that matches either
  whole adds a case.
- `+ Filter` is a list that stays open while a kind's choices go on and off, so several are chosen at once, rather
  than a menu that closed at each one. It closes at a click outside it or Escape. Apps change nothing.

## 0.22.1 — 2026-11-10

### Added

- `leader::which_key_layer` puts the which-key panel on a layer over the window, at the top, in the middle or
  along the bottom. A bar along the bottom put in the app's layout, as the README showed it, is pushed out of sight
  when the content above it is taller than the window, as a cork board of many Issues is in Corkboard; over the
  content, it can't be. Apps put it last in the window's root, which is `.relative()`, and the README does now.

## 0.22.0 — 2026-11-10

### Added

- `typecase::driver`, with the `driver` feature: the app answers commands on a Unix socket while it runs, hidden,
  for shots, demos and agents. It does keys, typing, clicks on a point, an element's id or its accessible label,
  shots of a window, recordings with a pointer drawn in, actions run by name, and lists of the windows, the
  elements observed and the actions available.
- `typecase-drive`, with no UI dependency: the commands, and a binary that sends them, runs scripts of them, and
  records a script as a GIF or an MP4 (`demo`).
- A recording shows the keys pressed, as macOS writes them, in a pill at the foot of each frame.
- `transcript <file>` writes each command that does something to the app to a script that `run` and `demo` replay.

### Fixed

- `theme::follow_system` does nothing in an app with themes of its own, which hasn't called `theme::init`, so
  `SettingsFrame` and `WelcomeFrame` can be used there. It reloaded Typecase's themes when the system's appearance
  changed, and the app panicked on not finding them.

## 0.21.0 — 2026-11-10

Typecase now follows gpui-kit's Coding Guide, which `AGENTS.md` sets out as Typecase does it. Most of this is
breaking, for the apps to follow once.

### Changed

- Every public struct whose fields are all public is `#[non_exhaustive]`, so a field added later breaks no app. Build
  them with their constructors and builder methods, which each now has: `AgentSetup::new(briefing, folder, agent,
  wording)` with `.command(..)`, `.conversations(..)`, `.acp(..)`, `.chosen(..)`, `.line_height(..)`, `.width(..)` and
  `.place(..)`; `Briefing::new`, `Server::new(..).args(..).agent_variable(..)`, `AcpAgent::new(..).args(..).env(..)`,
  `Place::new`, `Session::begun`, `Setting::new(..).current(..)`, `Choice::new(..).description(..).provider(..)`,
  `Chosen::new`, `Wording::english(..).translated(..)`, `Preset::new`, `Shortcut::new`, `Beat::new`,
  `ThemeSettings::new`, `Filters::new`, `Filter::new(..).negated(..).op(..)`, `LineEdit::new(..).moves(..)`,
  `TextObject::new`, `OverlayRow::new(..).bold(..).background(..)` and `Overlay::new`. Reading their fields is as it
  was. `Moment` and `typecase_vim::Structure` stay plain structs.
- The Agent panel no longer polls the app's agent as it draws: call `AgentPanel::agent_changed(cx)` after keeping
  `AgentEvent::ChoseAgent`, or saving settings that change the agent or its ACP command, so the header asks the new
  one what it offers. `look_at` takes `cx`, and asks to be drawn again only when the conversation showing changes.
- The palette, help sheet, date and repeat prompts and quick add give focus back to what had it when the app drops
  them, unless the app has moved it since. Refocusing on `Dismissed`, `Run` and `Chosen` is no longer needed.
- Sizes are in rems, so the palette, help sheet, date prompt, filter bar's suggestions, theme picker and Settings
  sidebar grow with the app's text size. They're as they were at 13px, the text size the apps and Typecase's themes use.
  `Overlay::top` takes any length: give it rems, as `.top(rems(9.))`.
- The modal editor's Normal mode block is the theme's caret colour, with the character on it in the theme's
  background, unless the app gives its own: `set_cursor_colors(Some(CursorColors::new(block, character)))`.
  `CursorColors::default` is gone; `CursorColors::from_theme` gives the theme's.
- `SavedSearches::can_save` is `has_unsaved_search`.

## 0.20.1 — 2026-11-09

### Fixed

- Return in the filter bar searches for a bare word that could begin a kind's key, such as `pr` or `printer` with a
  `priority` kind, rather than taking the first suggestion and leaving the box waiting for a value. It takes a
  suggestion the arrows chose, and Tab still takes the first; a value typed after a key's colon is still finished from
  the suggestions on Return.

## 0.20.0 — 2026-11-09

### Added

- `typecase-vim` and `typecase-modal-editor`, moved from Microfiche (`microfiche-vim`, `microfiche-modal-editor`) so
  Corkboard can write descriptions and comments in the same editor. The headless modal layer, and the kit's editor
  driven by it; neither knows anything of a file format or of the app around it. An app moving over renames
  `microfiche_vim` and `microfiche_modal_editor` to these, and nothing else changes.
- `typecase-keychain`: an app's secrets in the macOS Keychain by service and account, trimmed as they're saved, for
  the tokens and API keys pasted into Settings. From Red Pen's tokens and Corkboard's API keys.
- `typecase-list`: a keyboard list's selection, with no UI dependency. The cursor stays on the same item as the list
  is refreshed, a range (`V`) grows with it, and rows picked one at a time (`v`) stay picked; the two combine, and an
  action with nothing chosen applies to the cursor's row. From Red Pen's list and Corkboard's.

## 0.19.1 — 2026-11-09

### Fixed

- An ACP agent's tool call is said by its name and input. One that comes with no input yet is held until an update
  gives it some, or it ends: Cursor says an MCP call as "MCP: tool" until its arguments are in, so every call to the
  app's tools read that way.

## 0.19.0 — 2026-11-09

### Added

- `typecase_agent::offered` asks an agent what it lets be chosen without a conversation: an ACP agent (and oh-my-pi)
  is started, given a session with no servers, read and ended, closing the session where it can. Pi's models are
  listed, and Claude Code's are known. `acp::offered` is the ACP part on its own.
- `setting_picker::SettingPicker`: a pop-up for one of an agent's settings, with a search box that matches a
  choice's name, value or provider, and the provider beside each choice. The Agent panel's header uses it.
- The Agent panel asks its agent what it offers as it's shown, so the model and effort can be chosen before the
  first message. A choice made before the agent starts is sent once it says what it offers, even to a conversation
  it goes on with.
- `examples/offered.rs` prints what an installed agent offers.

### Changed

- `Choice` has a `provider`, from a `provider/model` value or the group the agent put it in.

## 0.18.3 — 2026-11-09

### Added

- `AgentPanel::offer_agents` makes the agent's name in the header a menu of the agents, and choosing one says
  `AgentEvent::ChoseAgent` for the app to keep. It's off unless asked for.

### Changed

- `AgentEvent` has `ChoseAgent`, so an app matching on it gives it a case.

## 0.18.2 — 2026-11-09

### Added

- `AgentPanel::set_general_switch` chooses what the header shows to switch to the general conversation and back:
  `GeneralSwitch::Arrows` (the default, as 0.18.1 had it), `Toggle`, a button pressed in while it's on, `Hidden`,
  leaving the app's key, or `Custom`, drawn by the app from a `Switching` and made clickable by the panel.

## 0.18.1 — 2026-11-09

### Added

- A button in the Agent panel's header switches to the conversation about nothing in particular while the app
  shows something, and back; `AgentPanel::switch_general` does the same for an app's key, and `on_general` says
  which is showing. The general one stays until switched back, whatever the app shows meanwhile.

## 0.18.0 — 2026-11-08

### Added

- The Agent panel goes on either side, docked or floating, as `AgentSetup::place` (a `Place` of a `Side` and
  `floating`) says and `AgentPanel::set_place` changes. Floating, it's a sidebar with rounded corners and a shadow
  over the app's view; `slide_in` and `slide_out` move it in from its side and back, and `AgentEvent::SlidOut` says
  when it's gone, for the app to stop drawing it. Docked on the left, its border and the edge to drag are on its
  right.

### Changed

- `AgentSetup` has a `place`, so an app setting one up gives it; `Place::default()` is where it was, docked on the
  right.

## 0.17.5 — 2026-11-08

### Added

- `terminal`, behind the `terminal` feature: a terminal on libghostty-vt, gpui-cn's (vendored in
  `vendor/gpui-cn-terminal`) moved onto gpui-kit 0.9, taking gpui-kit's theme for its font and status pill. Building
  it needs Zig 0.17; the first build fetches Ghostty's source.
- `terminal::ScriptedTerminal` plays a `Script` into one, to show a command line: commands typed a key at a time after
  the prompt, what they print (coloured with `ansi::`), dimmed comments, pauses, clearing and repeating. Over its
  corner are Skip to the end, Replay and Copy the commands. It says `ScriptedEvent::Done` at the end, and with reduced
  motion on shows the end at once. `cargo run --example terminal --features terminal` shows one.

## 0.17.4 — 2026-11-08

### Added

- `settings::Choice`, a pop-up button for a setting that's one of several things: the option chosen on it, and a
  menu of them all with that one ticked.
- `font_picker::FontPicker`, a pop-up of the font families installed, each named in its own face, with a box to
  find one by name, and the app's own choices (such as "The app's font") first.

### Fixed

- A settings section made with `Section::page` keeps the icon and description given to it. They were dropped, so
  its line in the sidebar had no icon.

## 0.17.3 — 2026-11-08

### Fixed

- The Agent panel follows the agent's output down only when the conversation was at the bottom. Someone who has
  scrolled up to read is left there while the agent goes on; sending a message or changing conversation still
  scrolls down.

## 0.17.2 — 2026-11-07

### Added

- The Agent panel's header has an info icon beside the agent's name. Hovering it shows a small panel saying how the
  agent reaches the app's tools: through the app's MCP server, by running the app's command (a Pi or Pi in Go without
  MCP built in), or over ACP, which hands it the server. A Pi or Pi in Go says either until it has started.

## 0.17.1 — 2026-11-07

### Fixed

- An `AcpAgent` with nothing in its `env` leaves it out when it's written, so an app that keeps one in its settings,
  as Red Pen does, doesn't get an empty table for it.

## 0.17.0 — 2026-11-07

### Added

- **ACP in the Agent panel.** oh-my-pi is run over the Agent Client Protocol (`omp acp --tools=`), so it gets the
  app's MCP server and none of its own tools, as Claude Code does, and resumes its sessions rather than being told a
  recap. `AgentKind::Acp` runs any other ACP agent by an `AcpAgent` the app's settings name (`AgentSetup::acp`): it
  gets the app's server, the briefing as its system prompt where it takes one, and is refused permission for anything
  but the app's tools. An agent that needs signing in says how. `typecase_agent::acp` is the client on its own, on
  `agent-client-protocol-schema`'s types, and `Talk` sets up, says to and hears any agent.
- **The ACP registry.** `typecase_agent::registry` reads the list editors such as Zed show, and `registry::prepare`
  makes an agent ready to run: an npm one (Codex, Claude) installed once into a folder of its own and run with `node`,
  as Zed does; a binary one (OpenCode, Cursor) from the `PATH` or downloaded and checked against its sha256; a Python
  one by `uvx`. Tried live with Codex, OpenCode, Cursor and Claude's adapter.
- **Pi and Pi in Go get the app's MCP server**, where they have MCP built in (Pi 1.x): it's written into the folder
  they work in (`.pi/mcp.json`, `.pig/mcp.json`), trusted for the run, and only its tools are allowed. An older one
  keeps its shell.
- **Model and effort**, chosen from menus under the panel's header, as each agent offers them; `AgentEvent::Chose`
  says what was chosen for the app to keep, and `AgentSetup::chosen` gives it again. ACP agents are put in their most
  careful mode (Codex's `read-only`, Cursor's `ask`, Claude's `default`, OpenCode's `plan`).

### Changed

- `AgentSetup` has `acp` and `chosen`: an app that offers neither sets both to `None`.
- `Heard` has `Session` (an ACP agent named its session) and `Settings` (what it lets be chosen).
- `AgentKind::ALL` has `Acp`, so an agent picker lists it unless the app leaves it out.
- `AgentKind::arguments` takes whether a Pi has MCP built in and what's chosen; `Talk::new` what's chosen.
- `AcpAgent` has `env`, what it's run with besides the panel's own.

### Fixed

- A Pi or Pi in Go reply its provider refused says why, rather than nothing.

## 0.16.0 — 2026-11-07

### Added

- **A tour.** `tour::Tour` walks someone through a window a step at a time, from driver.js's and React Joyride's
  ideas: each step dims the window but for what it points at, marks it, and puts a card beside it with `2 of 5`,
  Skip, Back and Next. The app marks targets with `.tour_target(name)`; a step points at one with `.on(name)`, at an
  area with `.area(bounds)`, or at nothing, for a card in the middle. A step goes on with Next, Return or →, with
  `.advance_on_click()`, or with `.until(signal)` when the app calls `tour.signal`; `.beacon()` waits as a pulsing
  dot first. It says `TourEvent::Shown`, `Done` and `Skipped`.
- **How a tour looks** is a `TourStyle`: plain, `hand_drawn()` (marker boxes, sketched buttons, an arrow, Noteworthy)
  or `highlighter()` with `.highlight(color)`, each setting changeable, the theme's colours unless it says
  otherwise. `with_card` draws a card of the app's own. `tour::beacon` is the dot alone, for a hint.
  [docs/tour.md](docs/tour.md) goes through adding one, and `cargo run --example tour` shows every kind.

## 0.15.0 — 2026-11-07

### Added

- **Welcome.** `welcome::open_window(title, steps, cx)` opens a few steps shown at a first launch, from Red Pen's,
  made general, on gpui-kit's `Stepper` and `Carousel`: click a step, use ← and → or swipe, or Back and Next, with
  Done at the last saying `WelcomeEvent::Done`. `KeyList` lists the keys worth knowing first as gpui-kit's `Kbd`s,
  looked up in the keymap by action or written out. `WelcomeFrame` goes in an app's own view for one that handles
  its actions there.

## 0.14.1 — 2026-11-07

### Added

- **An overlay for the parts that hold the keyboard.** `overlay(palette).on_dismiss(…)` puts the palette, or the help
  sheet, a prompt or the quick-add line, over the window near the top (`.top(offset)`, `.center()`), on gpui-kit's
  `Dialog`. A click outside the card dismisses it; Return and Escape stay the card's, so Return runs a command rather
  than closing the dialog.

## 0.14.0 — 2026-11-07

### Added

- **Lists the app searches itself.** `Source::searched()` makes a palette list a query box, as Microfiche's is: the
  palette says what's typed after the prefix as `PaletteEvent::Query(text)` and shows the commands the app gives
  `set_commands` in its order, without matching them again. `add_commands` adds results that come in later, and
  `search()` says what's typed now, to drop ones for a query since changed.
- Suggestions for the word being typed (`set_suggestions`): Tab takes the chosen one, Left and Right choose, and a
  word ending in `:` waits for its value.
- Finished words show as chips, which the app can name (`set_chips`, as `due before Friday` for `due:<fri`) and a
  click takes out.
- Lines of preview under the list (`set_preview`), in any list.
- `PaletteEvent::Moved(target)` when a key moves the selection, so a preview can follow it.
- `CommandPalette::searched()` for a palette that's only a query box, and `set_query` to open it on a saved query.

### Changed

- `PaletteEvent` has two more variants, `Query` and `Moved`, and every palette says `Moved`, not only one with a
  searched list. A `match` on it needs arms for them, or a `_ => {}`.

## 0.13.2 — 2026-11-07

### Added

- **Sources for the command palette.** `.source(Source::new('#', "headings", headings))` adds a list shown once its
  prefix is typed first. The prefix isn't searched for, and deleting it brings the commands back.
- What a command carries is the app's own type: `CommandPalette<Target>` says `PaletteEvent::Run(Target::…)`. It's
  still a `String` unless the app says otherwise.
- Keys of a list's own: `.key("ctrl-d", "done", "task.done")` says `PaletteEvent::Key { action, command }` with the
  selected command. `set_notice` shows why a key did nothing, until what's typed changes.
- `.narrow('@', "event")` keeps only commands of that `.kind(..)` when the sigil is typed after the prefix.
- Nesting: a command's `.depth(n)` puts the deeper ones after it under it. Tab goes in, Shift-Tab or Backspace with
  nothing typed comes out to what was typed.
- A line under the list says what the keys do there and which prefixes there are. `set_title` renames the list
  showing.

### Changed

- `PaletteEvent` has a `Key` variant, so a `match` on it needs an arm for it.
- `set_commands` replaces the list showing, which is the commands unless a prefix is typed.

## 0.13.1 — 2026-11-06

### Changed

- Every bundled theme colours doc comments, as Microfiche's own copy did, so Microfiche can take all its syntax
  colours from here.

## 0.13.0 — 2026-11-06

### Added

- A command palette (`palette::CommandPalette`) that finds the app's commands by a few letters of their names, and a
  keyboard help sheet (`help::KeyHelp`) narrowed by typing. Both fill from the leader tree. From Microfiche.
- `typecase_query::fuzzy_match` says which chars matched; `Binding::entries` lists every leader action with its keys.
- Relative times (`RelativeTime`, `Moment::relative_to`), a Repeat prompt (`RepeatPrompt`, `read_interval`,
  `Moment::repeats`) and a quick-add line (`QuickAdd`, `typecase_query::capture`). From Microfiche.
- Toasts with Undo (`toast`), a settings window (`settings`) and saved searches (`SavedSearches`).
- Themes have syntax colours, take the keyboard and preview on hover in the picker, choose a family for both modes at
  once, load from a watched folder, test their contrast, save with the `serde` feature, and come with leader
  commands.

### Fixed

- A later change to gpui-kit's `ThemeRegistry` no longer drops the app's refinements from the shown theme.

## 0.12.1 — 2026-11-06

### Fixed

- The Agent panel hears oh-my-pi finish answering (`session_settled`), so it takes a second message. Any
  `…_settled` event counts.

## 0.12.0 — 2026-11-06

### Added

- An Agent panel (`agent`) and `typecase-agent`, running the person's own Claude Code, Pi, oh-my-pi or Pi in Go,
  kept to the app's tools. A conversation for each thing the app names, at most three running, kept between runs.
  From Red Pen.

## 0.11.0 — 2026-11-06

### Added

- The patched editor shows other text in place of part of a line (`set_replacements`), keeping its highlighting and
  positions. The cursor's line and selected ones show their own text.

## 0.10.0 — 2026-11-06

### Added

- Gruvppuccin (light and dark) and Nightbrew Cove (dark) themes beside Typecase's pair.
- `ThemeSettings`, `theme::apply`, `theme::on_change` and `follow_system`, with `ThemePicker`, `AppearanceSwitch` and
  `ThemeSwatch` to choose them. Every bundled theme is tested for contrast at 4.5:1.

## 0.9.0 — 2026-11-05

### Added

- The Date prompt (`DatePrompt`), from Microfiche. `typecase-dates` gains `leading_date`, `Moment::short` and
  `Moment::now` behind the `clock` feature.

## 0.8.0 — 2026-11-05

### Added

- `typecase-dates` reads dates as people type them: `fri 3pm`, `+2w`, `in two weeks`, `+2h`, and Repeat intervals
  (`is_interval`, `Moment::after`). From Microfiche.

## 0.7.0 — 2026-11-05

### Added

- `typed_words` and `words` in `typecase-query`, splitting text as the filter bar reads it while it's typed.

## 0.6.0 — 2026-11-05

### Added

- The filter bar's reading moves to `typecase-query`, with no UI dependency.
- Ordered kinds compare (`due:<fri`, `Op::Before`), kinds can list words that stand alone (`open` for `is:open`), and
  `Kind::any` takes every key no other kind has.

## 0.5.0 — 2026-11-05

### Added

- `Filters::query` writes the filters as text and `Filters::from_query` reads it back. A value in quotes may have
  spaces: `label:"good first issue"`.

## 0.4.0 — 2026-11-04

### Added

- Filters and words that leave things out (`-key:value`, `!word`, `NOT …`) and phrases in quotes.
- A which-key panel for a leader other than Space.
- The patched gpui-base, carried for every app with one `[patch.crates-io]` line. Its behaviour changes are off
  unless an input asks.

## 0.3.0 — 2026-11-04

### Added

- `theme::init_with` lets an app add its fonts and syntax colours to both themes.

### Fixed

- Links use the theme's link colour, not the accent.

## 0.2.0 — 2026-11-04

### Added

- The shared theme, the cream and charcoal palette in light and dark.
- A leader menu (`typecase-leader`) and its which-key panel, from Microfiche. The repository is a workspace.

### Fixed

- The filter bar shows suggestions whenever it has focus.

## 0.1.0 — 2026-11-04

### Added

- A filter bar with pills, from Twisted Pair's Stream filter.
