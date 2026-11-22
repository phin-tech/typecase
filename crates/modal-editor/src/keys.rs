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

/// What an open menu is asked to do for `keystroke`: `tab` and the arrows move through it round
/// the ends, `enter` takes the chosen row and `escape` closes it. Where the keys are commands
/// and not text, `j`, `k`, `ctrl-n` and `ctrl-p` move too.
pub(crate) fn menu_key(
    keystroke: &Keystroke,
    keys_are_commands: bool,
) -> Option<Box<dyn gpui_kit::Action>> {
    use gpui_kit::base::input::{Enter, Escape, MoveDown, MoveUp};
    let modifiers = keystroke.modifiers;
    if modifiers.platform || modifiers.alt {
        return None;
    }
    let plain = !modifiers.control && !modifiers.shift;
    let down: Box<dyn gpui_kit::Action> = Box::new(MoveDown);
    let up: Box<dyn gpui_kit::Action> = Box::new(MoveUp);
    match keystroke.key.as_str() {
        "tab" if modifiers.shift && !modifiers.control => Some(up),
        "tab" if !modifiers.control => Some(down),
        "down" if plain => Some(down),
        "up" if plain => Some(up),
        "enter" if plain => Some(Box::new(Enter {
            secondary: false,
            shift: false,
        })),
        "escape" if plain => Some(Box::new(Escape)),
        "j" if keys_are_commands && plain => Some(down),
        "k" if keys_are_commands && plain => Some(up),
        "n" if keys_are_commands && modifiers.control => Some(down),
        "p" if keys_are_commands && modifiers.control => Some(up),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::menu_key;
    use gpui_kit::base::input::{Enter, Escape, MoveDown, MoveUp};
    use gpui_kit::{Action, Keystroke};

    fn key(text: &'static str, commands: bool) -> Option<Box<dyn Action>> {
        menu_key(&Keystroke::parse(text).unwrap(), commands)
    }

    fn is<A: Action + PartialEq>(action: Option<Box<dyn Action>>, expected: &A) -> bool {
        action.is_some_and(|action| action.partial_eq(expected))
    }

    #[test]
    fn tab_and_the_arrows_move_through_an_open_menu_in_every_mode() {
        assert!(is(key("tab", false), &MoveDown));
        assert!(is(key("shift-tab", false), &MoveUp));
        assert!(is(key("down", false), &MoveDown));
        assert!(is(key("up", false), &MoveUp));
        assert!(is(key("escape", false), &Escape));
        assert!(is(
            key("enter", false),
            &Enter {
                secondary: false,
                shift: false
            }
        ));
    }

    #[test]
    fn j_and_k_move_through_an_open_menu_only_where_keys_are_commands() {
        assert!(is(key("j", true), &MoveDown));
        assert!(is(key("k", true), &MoveUp));
        assert!(is(key("ctrl-n", true), &MoveDown));
        assert!(is(key("ctrl-p", true), &MoveUp));
        // Typing a letter in Insert mode is typing it.
        assert!(key("j", false).is_none());
        assert!(key("k", false).is_none());
        assert!(key("ctrl-n", false).is_none());
    }

    #[test]
    fn chords_with_cmd_or_option_are_left_to_the_app() {
        assert!(key("cmd-tab", false).is_none());
        assert!(key("alt-down", false).is_none());
        assert!(key("shift-j", true).is_none());
    }
}
