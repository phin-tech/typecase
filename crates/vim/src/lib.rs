//! The headless modal layer: keys, keybindings and commands over any [`Buffer`].
//! It has no UI dependency, so it runs and tests without a window.

mod buffer;
mod command;
mod ex;
mod key;
pub mod keymap;
#[cfg(test)]
mod keymap_tests;
mod modal;
mod motion;
mod structure;
#[cfg(test)]
mod tests;

pub use buffer::{Buffer, RopeBuffer};
pub use command::{Command, Motion, Operator, Reader, Restructure, Scope, TextObject};
pub use ex::ExCommand;
pub use key::{Key, Mode};
pub use keymap::{Keymap, Layer, Preset, Target, parse_keys};
pub use modal::{Modal, Output, Placement, SelectionSpan};
pub use structure::{LineEdit, Structure};
pub use typecase_leader::{
    Binding as LeaderBinding, Item as LeaderItem, Leader, Menu as LeaderMenu, Press as LeaderPress,
};
