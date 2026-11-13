//! A Vim-style editor for GPUI apps: the kit's editor driven by the headless modal layer.
//! It knows nothing about any file format; configure languages through the kit's hooks.

mod block_cursor;
mod buffer;
mod clipboard;
mod editor;
mod keys;
mod overlay;
mod placing;

pub use block_cursor::CursorColors;
pub use clipboard::{Clipboard, ReadClipboard, WriteClipboard, as_copied, as_pasted};
pub use editor::ModalEditor;
pub use overlay::{Overlay, OverlayContent, OverlayRow};
pub use typecase_vim::{
    Command, ExCommand, Key, Keymap, Layer, LeaderBinding, LeaderItem, LeaderMenu, LineEdit, Mode,
    Output, Preset, Reader, Restructure, Scope, Structure, Target, TextObject, parse_keys,
};
