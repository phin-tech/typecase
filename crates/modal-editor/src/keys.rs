use gpui_kit::Keystroke;
use typecase_vim::Key;

/// Maps a keystroke onto engine input. Chords with cmd are left to the app.
pub(crate) fn translate(keystroke: &Keystroke) -> Option<Key> {
    if keystroke.modifiers.platform {
        return None;
    }
    if keystroke.modifiers.control {
        return keystroke.key.chars().next().map(Key::Ctrl);
    }
    // Option changes what a key types, as `ø` for `o`, so the key itself is what's bound.
    if keystroke.modifiers.alt {
        let mut chars = keystroke.key.chars();
        return match (chars.next(), chars.next()) {
            (Some(c), None) => Some(Key::Alt(c)),
            _ => None,
        };
    }
    match keystroke.key.as_str() {
        "escape" => Some(Key::Escape),
        // Left for the host to bind, since the engine can't tell it from a plain Enter.
        "enter" if keystroke.modifiers.shift => None,
        "enter" => Some(Key::Enter),
        "backspace" => Some(Key::Backspace),
        _ => keystroke.key_char.as_ref()?.chars().next().map(Key::Char),
    }
}
