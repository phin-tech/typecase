//! gpui-cn's terminal on libghostty-vt, vendored into Typecase for gpui-kit 0.9. See `README.md`.

#![allow(missing_docs)]

pub mod shell;
pub mod terminal;
mod theme;

pub use terminal::*;
