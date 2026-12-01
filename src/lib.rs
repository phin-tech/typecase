//! Parts for Phin Tech's GPUI apps, on gpui-kit, shared so each needn't grow its own.
//!
//! - [`agent`]: a panel to talk to your own coding agent in, Claude Code, the Pi family or any ACP agent, kept to the
//!   app's tools, with a conversation for each thing the app names. Running the agent is `typecase-agent`, which has
//!   no UI dependency.
//! - [`charts`]: a dashboard's charts in GPUI's own elements: a waffle of squares, one for each thing counted;
//!   stacked bars, one for each day; a strip of one thing's last results; and a count shown large.
//! - [`date_prompt`]: a calendar with a line to type a date into, as `fri 3pm` or `+2w`. Reading what's typed is
//!   `typecase-dates`, which has no UI dependency.
//! - [`driver`] (feature `driver`): driving the app from a Unix socket while it runs, hidden: keys, typing, clicks
//!   on an element's id or label, shots and recordings for demos. The commands are `typecase-drive`'s, which has
//!   no UI dependency, and whose binary sends them.
//! - [`filter_bar`]: a search box whose filters are pills, with suggestions as you type and a `+ Filter` menu.
//! - [`help`]: a sheet of every shortcut, in sections from the leader tree and the app, narrowed by typing.
//! - [`leader`]: a Spacemacs-style leader menu and its which-key panel. The menu itself is `typecase-leader`,
//!   which has no UI dependency.
//! - [`pan`]: moving around a scrolling part by holding and dragging it, as a map or a canvas is moved.
//! - [`overlay`]: a place over the window for a part that holds the keyboard, such as the palette, near the top
//!   or in the middle, dismissed by a click outside it. It's gpui-kit's Dialog, with the part keeping its own keys.
//! - [`palette`]: a command palette, finding the app's commands by a few letters of their names, with more lists the
//!   app chooses by a prefix, keys of their own, nesting, and lists the app searches itself. The matching is
//!   `typecase-query`'s `fuzzy`, which has no UI dependency.
//! - [`quick_add`]: a line to add something by typing it all at once, as `Pay rent fri 3pm +home due:+2w`, showing
//!   what it understood as it's typed. Reading the line is `typecase_query::capture`, which has no UI dependency.
//! - [`relative_time`]: a time said from now, as `3 min ago` or `in 2 days`, said again as the minutes pass. Saying
//!   it is `Moment::relative_to` in `typecase-dates`.
//! - [`repeat_prompt`]: choosing how often something repeats, from common choices or by typing `2w` or
//!   `every 3 months`, with the dates it would land on.
//! - [`saved_searches`]: a sidebar list of named searches, kept as the filter bar's text, to add, rename,
//!   reorder, remove and choose. Keeping them is the app's.
//! - [`settings`]: a settings window's frame, a sidebar of sections beside the one chosen, with the app's
//!   sections and an Appearance one, and a way to open it as a window of its own. [`settings::Choice`] is the
//!   pop-up button for a setting that's one of several things.
//! - [`shell`]: the window Phin Tech's apps share, as Red Pen draws it: rounded panels on the window's colour, with
//!   the gutters, recessed lists, chips, badges, sidebar rows and footer that go with them.
//! - [`font_picker`]: a pop-up of the fonts installed, each named in its own face, with a box to find one, and the
//!   app's own choices first.
//! - [`terminal`] (feature `terminal`): a terminal on libghostty-vt, gpui-cn's, and a scripted one that shows how a
//!   command line is used, typing each command and printing what it prints. Building it needs Zig 0.17.
//! - [`theme`]: the shared themes (Typecase, Gruvppuccin, Nightbrew Cove), switching between them and
//!   light, dark or the system's, and a picker to do it with.
//! - [`toast`]: a few words in a corner about what just happened, such as `Archived 3`, with a button
//!   such as Undo. They go by themselves, but not while the pointer is over them.
//! - [`tour`]: a few steps that each point at a part of the window, dimming the rest, with a card beside it. A step
//!   goes on with Next, with a click on what it points at, or when the app says the person did what it asks.
//! - [`zoom`]: zooming a part of a window with its text, as a canvas or a board is zoomed, with the steps ⌘= and ⌘-
//!   go through and what ⌘ with the wheel and a pinch do.
//! - [`welcome`]: a few steps shown at a first launch, on gpui-kit's Stepper and Carousel, with a list of the keys
//!   worth knowing first as gpui-kit's Kbds, from the keymap. When to show it is the app's.

pub mod agent;
pub mod agent_settings;
pub mod apps_settings;
pub mod charts;
pub mod date_prompt;
#[cfg(feature = "driver")]
pub mod driver;
pub mod extensions_settings;
pub mod filter_bar;
pub mod font_picker;
pub mod found;
#[cfg(target_os = "macos")]
mod full_screen;
pub mod help;
pub mod leader;
pub mod overlay;
pub mod palette;
pub mod pan;
pub mod quick_add;
pub mod relative_time;
pub mod repeat_prompt;
#[cfg(feature = "rich-answers")]
mod rich;
pub mod saved_searches;
pub mod setting_picker;
pub mod settings;
pub mod shell;
#[cfg(feature = "terminal")]
pub mod terminal;
pub mod theme;
pub mod toast;
pub mod tour;
pub mod welcome;
pub mod zoom;

pub use date_prompt::{DateEvent, DatePrompt};
pub use filter_bar::{Choice, Filter, FilterBar, FilterBarEvent, Filters, Kind, Op, Search};
pub use overlay::{Overlay, overlay};
pub use quick_add::{Capture, QuickAdd, QuickAddEvent};
pub use relative_time::RelativeTime;
pub use repeat_prompt::{RepeatEvent, RepeatPrompt};
pub use saved_searches::{SavedSearch, SavedSearches, SavedSearchesEvent};
pub use toast::Toast;
