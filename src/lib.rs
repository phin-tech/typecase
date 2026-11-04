//! Parts for Phin Tech's GPUI apps, on gpui-kit, shared so each needn't grow its own.
//!
//! - [`filter_bar`]: a search box whose filters are pills, with suggestions as you type and a `+ Filter` menu.

pub mod filter_bar;
pub mod theme;

pub use filter_bar::{Choice, Filter, FilterBar, FilterBarEvent, Filters, Kind};
