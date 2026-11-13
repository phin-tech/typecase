//! Where `y`, `d`, `c` and `x` keep what they take, and `p` finds it, beside the engine's own
//! register: the system clipboard, written however the app likes.

use std::rc::Rc;

use gpui_kit::{App, ClipboardItem};

/// Writes what was taken, `lines` when it was whole lines.
pub type WriteClipboard = Rc<dyn Fn(&str, bool, &mut App)>;
/// What there is to paste, as `(text, lines)`, or `None` to paste the engine's register.
pub type ReadClipboard = Rc<dyn Fn(&App) -> Option<(String, bool)>>;

/// How the editor writes and reads the clipboard, set with [`crate::ModalEditor::set_clipboard`]:
/// by `copy` and `cut`, and by `y` and `p` while they share it.
#[derive(Clone)]
pub struct Clipboard {
    pub write: WriteClipboard,
    pub read: ReadClipboard,
}

impl Clipboard {
    /// The system clipboard as other apps use it: whole lines go on it ending in a line break,
    /// and text that ends in one is pasted as whole lines, as Vim's `clipboard=unnamed` does.
    pub fn system() -> Self {
        Self {
            write: Rc::new(|text, lines, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(as_copied(text, lines)));
            }),
            read: Rc::new(|cx| {
                cx.read_from_clipboard()?
                    .text()
                    .map(|text| as_pasted(&text))
            }),
        }
    }
}

/// Text for the clipboard: whole lines end in a line break, as they do copied from any editor.
pub fn as_copied(text: &str, lines: bool) -> String {
    if lines {
        format!("{text}\n")
    } else {
        text.to_string()
    }
}

/// What text from the clipboard pastes as: whole lines when it ends in a line break, without it.
pub fn as_pasted(text: &str) -> (String, bool) {
    match text.strip_suffix('\n') {
        Some(lines) => (lines.strip_suffix('\r').unwrap_or(lines).to_string(), true),
        None => (text.to_string(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::{as_copied, as_pasted};

    #[test]
    fn whole_lines_round_trip_through_the_clipboard_as_lines() {
        assert_eq!(as_copied("one\ntwo", true), "one\ntwo\n");
        assert_eq!(as_pasted("one\ntwo\n"), ("one\ntwo".to_string(), true));
        assert_eq!(as_pasted("word"), ("word".to_string(), false));
        assert_eq!(
            as_pasted("from windows\r\n"),
            ("from windows".to_string(), true)
        );
    }
}
