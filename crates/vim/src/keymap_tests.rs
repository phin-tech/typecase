//! The Helix preset and keymaps changed by hand.

use std::sync::Arc;

use crate::keymap::HANDED_ON;
use crate::{
    Buffer, Command, Key, Keymap, Layer, Modal, Mode, Output, Preset, RopeBuffer, Target,
    parse_keys,
};

struct Editor {
    modal: Modal,
    buffer: RopeBuffer,
}

impl Editor {
    fn with(keymap: Keymap, text: &str) -> Self {
        let mut modal = Modal::default();
        modal.set_keymap(Arc::new(keymap));
        Self {
            modal,
            buffer: RopeBuffer::new(text),
        }
    }

    fn helix(text: &str) -> Self {
        Self::with(Keymap::preset(Preset::Helix), text)
    }

    /// Presses keys written as a config writes them.
    fn press(&mut self, keys: &str) -> Option<Output> {
        let mut output = None;
        for key in parse_keys(keys).unwrap() {
            output = self.modal.handle_key(key, &mut self.buffer).or(output);
        }
        output
    }

    fn text(&self) -> String {
        self.buffer.text()
    }

    fn selected(&self) -> Option<String> {
        let span = self.modal.selection(&self.buffer)?;
        let offset = |(line, column): (usize, usize)| {
            (0..line)
                .map(|at| self.buffer.line_len(at) + 1)
                .sum::<usize>()
                + column
        };
        let chars: Vec<char> = self.text().chars().collect();
        Some(chars[offset(span.start)..offset(span.end)].iter().collect())
    }
}

#[test]
fn helix_w_selects_a_word_and_each_press_selects_the_next() {
    let mut editor = Editor::helix("one two three");
    editor.press("w");
    assert_eq!(editor.selected().as_deref(), Some("one "));
    assert_eq!(editor.modal.mode(), Mode::Normal);
    editor.press("w");
    assert_eq!(editor.selected().as_deref(), Some("two "));
    editor.press("d");
    assert_eq!(editor.text(), "one three");
    assert_eq!(editor.selected(), None);
}

#[test]
fn helix_b_selects_back_to_the_start_of_the_word() {
    let mut editor = Editor::helix("one two");
    editor.press("gl b");
    assert_eq!(editor.selected().as_deref(), Some("two"));
    editor.press("b");
    assert_eq!(editor.selected().as_deref(), Some("one "));
}

#[test]
fn helix_x_selects_the_line_and_presses_after_take_in_the_next() {
    let mut editor = Editor::helix("a\nb\nc");
    editor.press("x x");
    assert_eq!(editor.selected().as_deref(), Some("a\nb"));
    editor.press("d");
    assert_eq!(editor.text(), "c");
}

#[test]
fn helix_acts_on_the_character_under_the_cursor_without_a_selection() {
    let mut editor = Editor::helix("abc");
    editor.press("l d");
    assert_eq!(editor.text(), "ac");
}

#[test]
fn helix_moving_drops_the_selection() {
    let mut editor = Editor::helix("one two");
    editor.press("w l");
    assert_eq!(editor.selected(), None);
    editor.press("d");
    assert_eq!(editor.text(), "one wo");
}

#[test]
fn helix_v_stretches_the_selection_and_escape_keeps_it() {
    let mut editor = Editor::helix("abcdef");
    editor.press("v l l");
    assert_eq!(editor.modal.mode(), Mode::Visual);
    assert_eq!(editor.selected().as_deref(), Some("abc"));
    editor.press("esc");
    assert_eq!(editor.modal.mode(), Mode::Normal);
    assert_eq!(editor.selected().as_deref(), Some("abc"));
    editor.press(";");
    assert_eq!(editor.selected(), None);
}

#[test]
fn helix_select_mode_words_stretch_rather_than_replace() {
    let mut editor = Editor::helix("one two three");
    editor.press("v w w");
    assert_eq!(editor.selected().as_deref(), Some("one two t"));
}

#[test]
fn helix_flips_the_selection_with_alt_semicolon() {
    let mut editor = Editor::helix("one two");
    editor.press("w alt-;");
    assert!(editor.modal.selection(&editor.buffer).unwrap().reversed);
    assert_eq!(editor.buffer.cursor(), (0, 0));
}

#[test]
fn helix_c_replaces_the_selection_with_what_is_typed() {
    let mut editor = Editor::helix("one two");
    editor.press("w c");
    assert_eq!(editor.modal.mode(), Mode::Insert);
    editor.press("1 space");
    assert_eq!(editor.text(), "1 two");
}

#[test]
fn helix_inserts_before_or_appends_after_the_selection() {
    let mut editor = Editor::helix("one two");
    editor.press("w w a");
    editor.press("!");
    assert_eq!(editor.text(), "one two!");

    let mut editor = Editor::helix("one two");
    editor.press("w w i");
    editor.press("!");
    assert_eq!(editor.text(), "one !two");
}

#[test]
fn helix_pastes_after_the_selection() {
    let mut editor = Editor::helix("ab cd");
    editor.press("w y w w p");
    assert_eq!(editor.text(), "ab cdab ");
}

#[test]
fn helix_undoes_with_u_and_redoes_with_shift_u() {
    let mut editor = Editor::helix("abc");
    editor.press("d");
    editor.press("u");
    assert_eq!(editor.text(), "abc");
    editor.press("U");
    assert_eq!(editor.text(), "bc");
}

#[test]
fn helix_counts_repeat_motions() {
    let mut editor = Editor::helix("a\nb\nc\nd");
    editor.press("3 j");
    assert_eq!(editor.buffer.cursor(), (3, 0));
}

#[test]
fn a_rebound_key_runs_its_command() {
    let mut keymap = Keymap::default();
    keymap.bind(Layer::Normal, "Q", "edit.delete-line").unwrap();
    let mut editor = Editor::with(keymap, "a\nb");
    editor.press("Q");
    assert_eq!(editor.text(), "b");
}

#[test]
fn a_key_bound_to_a_name_no_command_has_goes_to_the_host() {
    let mut keymap = Keymap::default();
    keymap.bind(Layer::Normal, "ctrl-s", "file.save").unwrap();
    let mut editor = Editor::with(keymap, "a");
    assert_eq!(
        editor.press("ctrl-s"),
        Some(Output::Action("file.save".to_string()))
    );
    assert!(editor.modal.binds(Key::Ctrl('s')));
}

#[test]
fn none_takes_a_binding_away() {
    let mut keymap = Keymap::default();
    keymap.bind(Layer::Normal, "x", "none").unwrap();
    let mut editor = Editor::with(keymap, "abc");
    editor.press("x");
    assert_eq!(editor.text(), "abc");
}

#[test]
fn a_new_sequence_replaces_bindings_that_would_hide_it() {
    let mut keymap = Keymap::default();
    keymap.bind(Layer::Normal, "g", "cursor.bottom").unwrap();
    let mut editor = Editor::with(keymap.clone(), "a\nb");
    editor.press("g");
    assert_eq!(editor.buffer.cursor(), (1, 0));
    assert!(
        keymap
            .bindings(Layer::Normal)
            .all(|(keys, _)| keys[0] != Key::Char('g') || keys.len() == 1)
    );

    keymap.bind(Layer::Normal, "g x", "cursor.top").unwrap();
    let mut editor = Editor::with(keymap, "a\nb");
    editor.press("G g x");
    assert_eq!(editor.buffer.cursor(), (0, 0));
}

#[test]
fn keys_read_as_a_config_writes_them() {
    assert_eq!(parse_keys("gg").unwrap(), parse_keys("g g").unwrap());
    assert_eq!(
        parse_keys("ctrl-r alt-o space esc enter backspace C-x A-;").unwrap(),
        [
            Key::Ctrl('r'),
            Key::Alt('o'),
            Key::Char(' '),
            Key::Escape,
            Key::Enter,
            Key::Backspace,
            Key::Ctrl('x'),
            Key::Alt(';'),
        ]
    );
    assert!(parse_keys("ctrl-xy").is_err());
    assert!(parse_keys("  ").is_err());
}

#[test]
fn every_preset_binding_names_a_command_or_hands_on_an_action() {
    for preset in [Preset::Vim, Preset::Helix] {
        let keymap = Keymap::preset(preset);
        for layer in Layer::ALL {
            for (keys, target) in keymap.bindings(layer) {
                let command = match target {
                    Target::Command(command) => command,
                    Target::Action(name) => {
                        assert!(
                            HANDED_ON.iter().any(|&(_, handed)| handed == name),
                            "{preset:?} {keys:?} hands on {name}, which isn't listed"
                        );
                        continue;
                    }
                };
                let named = Command::names().any(|name| Command::named(name) == Some(*command));
                assert!(
                    named
                        || matches!(
                            command,
                            Command::Operate(..)
                                | Command::OperateObject(..)
                                | Command::SelectObject(_)
                        ),
                    "{preset:?} {} {keys:?} runs {command:?}, which has no name",
                    layer.name()
                );
            }
        }
    }
}

#[test]
fn links_lines_and_files_are_handed_to_the_host_by_name() {
    let action = |name: &str| Some(Output::Action(name.to_string()));
    for preset in [Preset::Vim, Preset::Helix] {
        let mut editor = Editor::with(Keymap::preset(preset), "text");
        assert_eq!(editor.press("gd"), action("link.follow"), "{preset:?}");
        assert_eq!(editor.press("gf"), action("file.find"), "{preset:?}");
        assert_eq!(editor.press("ctrl-o"), action("link.back"), "{preset:?}");
        assert_eq!(editor.press("enter"), action("line.activate"), "{preset:?}");
    }
    // Helix keeps them while a selection is stretching, as it keeps its other Normal keys.
    let mut editor = Editor::helix("text");
    editor.press("v");
    assert_eq!(editor.modal.mode(), Mode::Visual);
    assert_eq!(editor.press("gd"), action("link.follow"));
}
