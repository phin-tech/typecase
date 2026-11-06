//! Parts for Phin Tech's GPUI apps, on gpui-kit, shared so each needn't grow its own.
//!
//! - [`agent`]: a panel to talk to your own coding agent in, Claude Code or the Pi family, kept to the app's tools,
//!   with a conversation for each thing the app names. Running the agent is `typecase-agent`, which has no UI
//!   dependency.
//! - [`date_prompt`]: a calendar with a line to type a date into, as `fri 3pm` or `+2w`. Reading what's typed is
//!   `typecase-dates`, which has no UI dependency.
//! - [`filter_bar`]: a search box whose filters are pills, with suggestions as you type and a `+ Filter` menu.
//! - [`help`]: a sheet of every shortcut, in sections from the leader tree and the app, narrowed by typing.
//! - [`leader`]: a Spacemacs-style leader menu and its which-key panel. The menu itself is `typecase-leader`,
//!   which has no UI dependency.
//! - [`palette`]: a command palette, finding the app's commands by a few letters of their names. The matching is
//!   `typecase-query`'s `fuzzy`, which has no UI dependency.
//! - [`theme`]: the shared themes (Typecase, Gruvppuccin, Nightbrew Cove), switching between them and
//!   light, dark or the system's, and a picker to do it with.

pub mod agent;
pub mod date_prompt;
pub mod filter_bar;
pub mod help;
pub mod leader;
pub mod palette;
pub mod theme;

pub use date_prompt::{DateEvent, DatePrompt};
pub use filter_bar::{Choice, Filter, FilterBar, FilterBarEvent, Filters, Kind, Op, Search};
