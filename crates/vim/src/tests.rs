use crate::{
    Buffer, Command, ExCommand, Key, LeaderBinding, LineEdit, Modal, Mode, Output, Reader,
    Restructure, RopeBuffer, Scope, Structure, TextObject,
};

struct Editor {
    modal: Modal,
    buffer: RopeBuffer,
}

impl Editor {
    fn new(text: &str) -> Self {
        Self {
            modal: Modal::default(),
            buffer: RopeBuffer::new(text),
        }
    }

    fn handle_key(&mut self, key: Key) {
        let _ = self.modal.handle_key(key, &mut self.buffer);
    }

    fn mode(&self) -> Mode {
        self.modal.mode()
    }

    fn text(&self) -> String {
        self.buffer.text()
    }

    fn cursor(&self) -> (usize, usize) {
        self.buffer.cursor()
    }
}

fn press(editor: &mut Editor, keys: &str) {
    for c in keys.chars() {
        editor.handle_key(Key::Char(c));
    }
}

#[test]
fn hjkl_moves_and_stays_in_bounds() {
    let mut editor = Editor::new("abc\ndef");
    press(&mut editor, "hk");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "lllll");
    assert_eq!(editor.cursor(), (0, 2));
    press(&mut editor, "jjj");
    assert_eq!(editor.cursor(), (1, 2));
}

#[test]
fn vertical_motion_keeps_goal_column_across_short_lines() {
    let mut editor = Editor::new("abcd\nx\nabcd");
    press(&mut editor, "lll");
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (2, 3));
}

#[test]
fn normal_mode_ignores_unbound_keys() {
    let mut editor = Editor::new("abc");
    press(&mut editor, "zq");
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.text(), "abc");
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn insert_then_escape_edits_and_steps_back() {
    let mut editor = Editor::new("ac");
    press(&mut editor, "li");
    assert_eq!(editor.mode(), Mode::Insert);
    press(&mut editor, "b");
    assert_eq!(editor.text(), "abc");
    assert_eq!(editor.cursor(), (0, 2));
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Normal);
    assert_eq!(editor.cursor(), (0, 1));
}

#[test]
fn enter_and_backspace_join_and_split_lines() {
    let mut editor = Editor::new("ab");
    press(&mut editor, "li");
    editor.handle_key(Key::Enter);
    assert_eq!(editor.text(), "a\nb");
    assert_eq!(editor.cursor(), (1, 0));
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.text(), "ab");
    assert_eq!(editor.cursor(), (0, 1));
}

#[test]
fn backspace_at_start_of_text_does_nothing() {
    let mut editor = Editor::new("a");
    press(&mut editor, "i");
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.text(), "a");
}

#[test]
fn empty_text_and_non_ascii_are_safe() {
    let mut editor = Editor::new("");
    press(&mut editor, "hjkl");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "ié");
    press(&mut editor, "日");
    assert_eq!(editor.text(), "é日");
    editor.handle_key(Key::Escape);
    assert_eq!(editor.cursor(), (0, 1));
}

#[test]
fn trailing_newline_gives_a_reachable_empty_last_line() {
    let mut editor = Editor::new("a\n");
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (1, 0));
}

#[test]
fn word_motions_cross_lines_and_punctuation() {
    let mut editor = Editor::new("one, two\n\n  three");
    press(&mut editor, "w");
    assert_eq!(editor.cursor(), (0, 3));
    press(&mut editor, "w");
    assert_eq!(editor.cursor(), (0, 5));
    press(&mut editor, "w");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "w");
    assert_eq!(editor.cursor(), (2, 2));
    press(&mut editor, "w");
    assert_eq!(editor.cursor(), (2, 6));
    press(&mut editor, "bbbb");
    assert_eq!(editor.cursor(), (0, 3));
    press(&mut editor, "bb");
    assert_eq!(editor.cursor(), (0, 0));
}

#[test]
fn line_start_and_end_keep_end_goal_across_lines() {
    let mut editor = Editor::new("abc\nabcdef\nab");
    press(&mut editor, "$");
    assert_eq!(editor.cursor(), (0, 2));
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (1, 5));
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (2, 1));
    press(&mut editor, "0");
    assert_eq!(editor.cursor(), (2, 0));
}

#[test]
fn dd_removes_lines_and_undo_restores_them() {
    let mut editor = Editor::new("a\nb\nc");
    press(&mut editor, "jdd");
    assert_eq!(editor.text(), "a\nc");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "dd");
    assert_eq!(editor.text(), "a");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "dd");
    assert_eq!(editor.text(), "");
    press(&mut editor, "uu");
    assert_eq!(editor.text(), "a\nc");
    editor.handle_key(Key::Ctrl('r'));
    assert_eq!(editor.text(), "a");
}

#[test]
fn an_unfinished_sequence_does_nothing_and_clears() {
    let mut editor = Editor::new("abc\ndef");
    press(&mut editor, "dj");
    assert_eq!(editor.text(), "abc\ndef");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "d");
    editor.handle_key(Key::Escape);
    press(&mut editor, "d");
    assert_eq!(editor.text(), "abc\ndef");
}

#[test]
fn motions_step_over_hidden_lines() {
    let mut editor = Editor::new("a\nb\nc\nd");
    editor.buffer.hide_lines(1..3);
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (3, 0));
    press(&mut editor, "k");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "w");
    assert_eq!(editor.cursor(), (3, 0));
}

fn run(editor: &mut Editor, line: &str) -> Option<Output> {
    let mut buffer = editor.buffer.clone();
    let _ = editor.modal.handle_key(Key::Char(':'), &mut buffer);
    for c in line.chars() {
        let _ = editor.modal.handle_key(Key::Char(c), &mut buffer);
    }
    let command = editor.modal.handle_key(Key::Enter, &mut buffer);
    editor.buffer = buffer;
    command
}

#[test]
fn the_command_line_returns_ex_commands() {
    let mut editor = Editor::new("a\nb\nc");
    assert_eq!(
        run(&mut editor, "w"),
        Some(Output::Ex(ExCommand::Write { force: false }))
    );
    assert_eq!(
        run(&mut editor, "wq!"),
        Some(Output::Ex(ExCommand::WriteQuit { force: true }))
    );
    assert_eq!(
        run(&mut editor, "q!"),
        Some(Output::Ex(ExCommand::Quit { force: true }))
    );
    assert_eq!(
        run(&mut editor, "nope"),
        Some(Output::Ex(ExCommand::Other {
            name: "nope".into(),
            argument: String::new(),
        }))
    );
    assert_eq!(run(&mut editor, "3"), None);
    assert_eq!(editor.cursor(), (2, 0));
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn escape_and_backspace_leave_the_command_line_and_keys_stay_in_it() {
    let mut editor = Editor::new("abc");
    press(&mut editor, ":lx");
    assert_eq!(editor.modal.command_line(), Some("lx"));
    assert_eq!(editor.cursor(), (0, 0));
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Normal);
    press(&mut editor, ":");
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn append_and_open_commands_place_the_cursor() {
    let mut editor = Editor::new("ac\nz");
    press(&mut editor, "ab");
    assert_eq!(editor.text(), "abc\nz");
    editor.handle_key(Key::Escape);
    press(&mut editor, "Ad");
    assert_eq!(editor.text(), "abcd\nz");
    editor.handle_key(Key::Escape);
    press(&mut editor, "ox");
    assert_eq!(editor.text(), "abcd\nx\nz");
    editor.handle_key(Key::Escape);
    press(&mut editor, "Oy");
    assert_eq!(editor.text(), "abcd\ny\nx\nz");
}

#[test]
fn append_on_an_empty_line_stays_in_bounds() {
    let mut editor = Editor::new("");
    press(&mut editor, "ax");
    assert_eq!(editor.text(), "x");
}

#[test]
fn gg_and_capital_g_jump_to_the_ends() {
    let mut editor = Editor::new("abc\ndef\nghi");
    press(&mut editor, "G");
    assert_eq!(editor.cursor(), (2, 0));
    press(&mut editor, "ll");
    press(&mut editor, "gg");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "gk");
    assert_eq!(editor.cursor(), (0, 0));
}

#[test]
fn dd_takes_folded_lines_with_it_and_undoes_as_one() {
    let mut editor = Editor::new("# A\nb\nc\n# D");
    editor.buffer.hide_lines(1..3);
    press(&mut editor, "dd");
    assert_eq!(editor.text(), "# D");
    press(&mut editor, "u");
    assert_eq!(editor.text(), "# A\nb\nc\n# D");
}

#[test]
fn o_opens_below_a_fold_rather_than_inside_it() {
    let mut editor = Editor::new("# A\nb\n# C");
    editor.buffer.hide_lines(1..2);
    press(&mut editor, "ox");
    assert_eq!(editor.text(), "# A\nb\nx\n# C");
}

#[test]
fn g_lands_above_a_fold_that_reaches_the_end() {
    let mut editor = Editor::new("# A\nb\nc");
    editor.buffer.hide_lines(1..3);
    press(&mut editor, "G");
    assert_eq!(editor.cursor(), (0, 0));
}

fn with_leader() -> Editor {
    let mut editor = Editor::new("a\nb\nc");
    editor.modal.set_leader(LeaderBinding::group(
        "leader",
        vec![
            (
                'f',
                LeaderBinding::group(
                    "file",
                    vec![('s', LeaderBinding::action("save", "file.save"))],
                ),
            ),
            ('G', LeaderBinding::action("bottom", "cursor.bottom")),
        ],
    ));
    editor
}

#[test]
fn the_leader_walks_groups_and_hands_host_actions_back() {
    let mut editor = with_leader();
    let mut buffer = editor.buffer.clone();
    let mut key = |modal: &mut Modal, c| modal.handle_key(Key::Char(c), &mut buffer);
    assert_eq!(key(&mut editor.modal, ' '), None);
    assert_eq!(editor.modal.mode(), Mode::Leader);
    let menu = editor.modal.leader_menu().unwrap();
    assert_eq!(menu.path, "");
    assert_eq!(menu.items.len(), 2);
    assert!(menu.items[0].is_group);

    assert_eq!(key(&mut editor.modal, 'f'), None);
    let menu = editor.modal.leader_menu().unwrap();
    assert_eq!(menu.path, "f");
    assert_eq!(menu.items[0].label, "save");

    assert_eq!(
        key(&mut editor.modal, 's'),
        Some(Output::Action("file.save".to_string()))
    );
    assert_eq!(editor.modal.mode(), Mode::Normal);
    assert!(editor.modal.leader_menu().is_none());
}

#[test]
fn the_leader_runs_editor_commands_itself() {
    let mut editor = with_leader();
    press(&mut editor, " G");
    assert_eq!(editor.cursor(), (2, 0));
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn the_leader_backs_up_cancels_and_closes_on_unbound_keys() {
    let mut editor = with_leader();
    press(&mut editor, " f");
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.modal.leader_menu().unwrap().path, "");
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.mode(), Mode::Normal);

    press(&mut editor, " ");
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Normal);

    press(&mut editor, " f");
    editor.handle_key(Key::Ctrl('g'));
    assert_eq!(editor.mode(), Mode::Normal);

    press(&mut editor, " x");
    assert_eq!(editor.mode(), Mode::Normal);
    press(&mut editor, "j");
    assert_eq!(editor.cursor(), (1, 0));
}

#[test]
fn space_does_nothing_without_a_leader_tree() {
    let mut editor = Editor::new("a");
    press(&mut editor, " ");
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn counts_repeat_motions_and_reach_a_line_with_capital_g() {
    let mut editor = Editor::new("a\nb\nc\nd\ne");
    press(&mut editor, "3j");
    assert_eq!(editor.cursor(), (3, 0));
    press(&mut editor, "2G");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "99j");
    assert_eq!(editor.cursor(), (4, 0));
    press(&mut editor, "99G");
    assert_eq!(editor.cursor(), (4, 0));
}

#[test]
fn zero_is_a_motion_unless_a_count_is_being_typed() {
    let mut editor = Editor::new("abcdefghijklmnop");
    press(&mut editor, "10l");
    assert_eq!(editor.cursor(), (0, 10));
    press(&mut editor, "0");
    assert_eq!(editor.cursor(), (0, 0));
}

#[test]
fn a_count_is_dropped_by_an_unbound_key() {
    let mut editor = Editor::new("a\nb\nc");
    press(&mut editor, "2qj");
    assert_eq!(editor.cursor(), (1, 0));
}

#[test]
fn delete_operators_cover_their_motions() {
    let check = |start: &str, keys: &str, expected: &str| {
        let mut editor = Editor::new(start);
        press(&mut editor, keys);
        assert_eq!(editor.text(), expected, "{keys}");
    };
    check("one two three", "dw", "two three");
    check("one two three", "2dw", "three");
    check("one two three", "d2w", "three");
    check("one two", "wdw", "one ");
    check("one two three", "wdb", "two three");
    check("one two", "ld$", "o");
    check("one two", "wd0", "two");
    check("abc", "x", "bc");
    check("abc", "3x", "");
    check("abc", "$x", "ab");
    check("one two", "wD", "one ");
    check("one\ntwo", "dw", "\ntwo");
    check("a b", "dw", "b");
    check("one two", "wdw", "one ");
}

#[test]
fn change_operators_enter_insert_and_keep_the_space_after_a_word() {
    let mut editor = Editor::new("one two");
    press(&mut editor, "cwX");
    assert_eq!(editor.text(), "X two");
    assert_eq!(editor.mode(), Mode::Insert);

    let mut editor = Editor::new("one\ntwo\nthree");
    press(&mut editor, "jccX");
    assert_eq!(editor.text(), "one\nX\nthree");

    let mut editor = Editor::new("one two");
    press(&mut editor, "wCX");
    assert_eq!(editor.text(), "one X");
}

#[test]
fn yank_and_paste_lines_and_words() {
    let mut editor = Editor::new("a\nb");
    press(&mut editor, "yyjp");
    assert_eq!(editor.text(), "a\nb\na");
    assert_eq!(editor.cursor(), (2, 0));
    press(&mut editor, "ggP");
    assert_eq!(editor.text(), "a\na\nb\na");

    let mut editor = Editor::new("one two");
    press(&mut editor, "dwp");
    assert_eq!(editor.text(), "tone wo");

    let mut editor = Editor::new("ab");
    press(&mut editor, "yl3p");
    assert_eq!(editor.text(), "aaaab");

    let mut editor = Editor::new("a\nb\nc");
    press(&mut editor, "2ddp");
    assert_eq!(editor.text(), "c\na\nb");
}

#[test]
fn yanking_does_not_change_text_and_paste_undoes_as_one() {
    let mut editor = Editor::new("one two");
    press(&mut editor, "wyb");
    assert_eq!(editor.text(), "one two");
    assert_eq!(editor.cursor(), (0, 0));
    press(&mut editor, "3p");
    press(&mut editor, "u");
    assert_eq!(editor.text(), "one two");
}

#[test]
fn nothing_to_paste_is_harmless() {
    let mut editor = Editor::new("a");
    press(&mut editor, "pP");
    assert_eq!(editor.text(), "a");
}

fn search(editor: &mut Editor, query: &str) -> Option<Output> {
    let mut buffer = editor.buffer.clone();
    let _ = editor.modal.handle_key(Key::Char('/'), &mut buffer);
    for c in query.chars() {
        let _ = editor.modal.handle_key(Key::Char(c), &mut buffer);
    }
    let output = editor.modal.handle_key(Key::Enter, &mut buffer);
    editor.buffer = buffer;
    output
}

#[test]
fn search_finds_wraps_and_repeats_in_both_directions() {
    let mut editor = Editor::new("alpha beta\ngamma\nbeta again");
    assert_eq!(search(&mut editor, "beta"), None);
    assert_eq!(editor.cursor(), (0, 6));
    press(&mut editor, "n");
    assert_eq!(editor.cursor(), (2, 0));
    press(&mut editor, "n");
    assert_eq!(editor.cursor(), (0, 6));
    press(&mut editor, "N");
    assert_eq!(editor.cursor(), (2, 0));
    press(&mut editor, "2n");
    assert_eq!(editor.cursor(), (2, 0));
}

#[test]
fn search_ignores_case_until_the_query_has_a_capital() {
    let mut editor = Editor::new("BETA\nbeta");
    search(&mut editor, "beta");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "n");
    assert_eq!(editor.cursor(), (0, 0));
    search(&mut editor, "BETA");
    assert_eq!(editor.cursor(), (0, 0));
}

#[test]
fn a_failed_search_says_so_and_stays_put() {
    let mut editor = Editor::new("alpha");
    assert_eq!(
        search(&mut editor, "zzz"),
        Some(Output::Notice("not found: zzz".to_string()))
    );
    assert_eq!(editor.cursor(), (0, 0));
    assert_eq!(editor.mode(), Mode::Normal);
}

/// Moves lines and covers two-line objects, which is all the keys need to show.
fn fake_structure() -> Structure {
    Structure {
        restructure: |_, line, change| match change {
            Restructure::MoveDown => Ok(LineEdit {
                first: line,
                last: line + 1,
                text: "two\none".to_string(),
                cursor: line + 1,
                moves: Vec::new(),
            }),
            Restructure::Demote => Ok(LineEdit {
                first: line,
                last: line,
                text: "##two".to_string(),
                cursor: line,
                moves: Vec::new(),
            }),
            _ => Err("can't"),
        },
        restructure_lines: |_, first, last, change| match change {
            Restructure::ToCallout => Ok(LineEdit {
                first,
                last,
                text: format!("lines {first} to {last}"),
                cursor: first,
                moves: Vec::new(),
            }),
            _ => Err("can't"),
        },
        object: |_, line, object: TextObject| match (object.scope, object.inner) {
            (Scope::Item, false) => Some((line, line + 1)),
            (Scope::Block, true) => Some((line + 1, line + 1)),
            _ => None,
        },
        widen: |_, first, last, strict| match (first, strict) {
            (0, true) => None,
            (_, true) => Some((first - 1, last)),
            (_, false) => Some((first, last + 1)),
        },
        heading: |_, line, forward| {
            if forward {
                Some(line + 2).filter(|&line| line < 5)
            } else {
                line.checked_sub(2)
            }
        },
        gaps: |_, first, _| vec![0, first, first + 2],
        place: |_, first, last, gap| {
            Ok(LineEdit {
                first: 0,
                last: 0,
                text: format!("{first} to {last} before {gap}"),
                cursor: 0,
                moves: Vec::new(),
            })
        },
    }
}

#[test]
fn double_brackets_go_between_headings_and_say_when_there_are_no_more() {
    let mut editor = structured("a\nb\nc\nd\ne");
    press(&mut editor, "]]");
    assert_eq!(editor.cursor(), (2, 0));
    press(&mut editor, "]]");
    assert_eq!(editor.cursor(), (4, 0));
    press(&mut editor, "]");
    let output = editor.modal.handle_key(Key::Char(']'), &mut editor.buffer);
    assert_eq!(output, Some(Output::Notice("no heading below".to_string())));
    assert_eq!(editor.cursor(), (4, 0));
    press(&mut editor, "2[[");
    assert_eq!(editor.cursor(), (0, 0));
}

#[test]
fn a_heading_jump_steps_over_folded_headings_and_extends_a_selection() {
    let mut editor = structured("a\nb\nc\nd\ne");
    editor.buffer.hide_lines(2..3);
    press(&mut editor, "V]]");
    assert_eq!(editor.cursor(), (4, 0));
    assert_eq!(editor.modal.mode(), Mode::VisualLine);
    assert_eq!(
        editor.modal.selection(&editor.buffer).unwrap().start,
        (0, 0)
    );
}

#[test]
fn a_heading_jump_in_insert_mode_lands_ready_to_type_after_the_heading() {
    let mut editor = structured("a\nb\nheading\nd");
    press(&mut editor, "i");
    editor
        .modal
        .execute(Command::NextHeading, &mut editor.buffer);
    assert_eq!(editor.modal.mode(), Mode::Insert);
    assert_eq!(editor.cursor(), (2, 7));
}

#[test]
fn ai_widens_a_step_each_time_and_minus_goes_back() {
    let mut editor = structured("a\nb\nc\nd");
    press(&mut editor, "jjvai");
    assert_eq!(editor.modal.mode(), Mode::VisualLine);
    let lines = |editor: &Editor| {
        let span = editor.modal.selection(&editor.buffer).unwrap();
        (span.start.0, span.end.0)
    };
    assert_eq!(lines(&editor), (2, 3));
    press(&mut editor, "ai");
    assert_eq!(lines(&editor), (1, 3));
    press(&mut editor, "ai");
    assert_eq!(lines(&editor), (0, 3));
    let wider = editor.modal.handle_key(Key::Char('a'), &mut editor.buffer);
    assert_eq!(wider, None);
    press(&mut editor, "i");
    assert_eq!(lines(&editor), (0, 3));
    press(&mut editor, "-");
    assert_eq!(lines(&editor), (1, 3));
    press(&mut editor, "-");
    assert_eq!(lines(&editor), (2, 3));
}

#[test]
fn m_steps_through_the_gaps_and_enter_puts_the_lines_in_the_chosen_one() {
    let mut editor = structured("a\nb\nc\nd");
    press(&mut editor, "jm");
    assert_eq!(editor.modal.mode(), Mode::Placing);
    let placement = editor.modal.placement().unwrap();
    assert_eq!((placement.first, placement.last, placement.gap), (1, 2, 1));
    assert_eq!(editor.modal.selection(&editor.buffer), None);
    press(&mut editor, "j");
    assert_eq!(editor.modal.placement().unwrap().gap, 3);
    assert_eq!(editor.cursor(), (3, 0));
    press(&mut editor, "j");
    assert_eq!(editor.modal.placement().unwrap().gap, 3);
    editor.modal.handle_key(Key::Enter, &mut editor.buffer);
    assert_eq!(editor.modal.mode(), Mode::Normal);
    assert_eq!(editor.text(), "1 to 2 before 3\nb\nc\nd");
}

#[test]
fn escape_or_the_starting_gap_leaves_the_text_alone() {
    let mut editor = structured("a\nb\nc\nd");
    press(&mut editor, "jmk");
    editor.modal.handle_key(Key::Escape, &mut editor.buffer);
    assert_eq!(editor.modal.mode(), Mode::Normal);
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "mm");
    assert_eq!(editor.modal.mode(), Mode::Normal);
    assert_eq!(editor.text(), "a\nb\nc\nd");
}

#[test]
fn nothing_but_placing_runs_while_lines_are_picked_up() {
    let mut editor = structured("a\nb\nc\nd");
    press(&mut editor, "m");
    editor
        .modal
        .execute(Command::WidenSelection, &mut editor.buffer);
    editor.modal.execute(Command::Undo, &mut editor.buffer);
    assert_eq!(editor.modal.mode(), Mode::Placing);
    assert_eq!(editor.modal.selection(&editor.buffer), None);
}

#[test]
fn a_leader_action_hears_which_lines_were_selected() {
    let mut editor = structured("a\nb\nc");
    editor.modal.set_leader(LeaderBinding::group(
        "root",
        vec![
            ('r', LeaderBinding::action("refile", "item.refile")),
            ('v', LeaderBinding::action("select", "item.select")),
        ],
    ));
    press(&mut editor, "Vj ");
    let output = editor.modal.handle_key(Key::Char('r'), &mut editor.buffer);
    assert_eq!(
        output,
        Some(Output::ActionOnLines("item.refile".to_string(), (0, 1)))
    );
    assert_eq!(editor.modal.mode(), Mode::Normal);
    press(&mut editor, " v");
    assert_eq!(editor.modal.mode(), Mode::VisualLine);
}

fn structured(text: &str) -> Editor {
    let mut editor = Editor::new(text);
    editor.modal.set_structure(fake_structure());
    editor
}

#[test]
fn structural_keys_reach_the_structure() {
    let mut editor = structured("one\ntwo\nend");
    press(&mut editor, "]e");
    assert_eq!(editor.text(), "two\none\nend");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "u");
    assert_eq!(editor.text(), "one\ntwo\nend");
}

#[test]
fn the_cursor_follows_text_added_before_it() {
    let mut editor = structured("#two");
    press(&mut editor, "ll>>");
    assert_eq!(editor.text(), "##two");
    assert_eq!(editor.cursor(), (0, 3));
}

#[test]
fn a_count_repeats_a_structural_move() {
    let mut editor = structured("#two");
    press(&mut editor, "2>>");
    assert_eq!(editor.text(), "##two");
    let mut editor = structured("one\ntwo\nthree");
    press(&mut editor, "2]e");
    assert_eq!(editor.cursor(), (2, 0));
}

#[test]
fn a_refusal_becomes_a_notice_and_changes_nothing() {
    let mut editor = structured("one");
    let output = editor.modal.execute(
        Command::Restructure(Restructure::Promote),
        &mut editor.buffer,
    );
    assert_eq!(output, Some(Output::Notice("can't".to_string())));
    assert_eq!(editor.text(), "one");
}

#[test]
fn text_objects_take_whole_lines_for_any_operator() {
    let mut editor = structured("one\ntwo\nend");
    press(&mut editor, "dai");
    assert_eq!(editor.text(), "end");
    press(&mut editor, "P");
    assert_eq!(editor.text(), "one\ntwo\nend");

    let mut editor = structured("one\ntwo\nend");
    press(&mut editor, "yib");
    assert_eq!(editor.text(), "one\ntwo\nend");
    press(&mut editor, "Gp");
    assert_eq!(editor.text(), "one\ntwo\nend\ntwo");

    let mut editor = structured("one\n\nend");
    press(&mut editor, "cai");
    assert_eq!(editor.mode(), Mode::Insert);
    assert_eq!(editor.text(), "\n\nend");
}

#[test]
fn an_unknown_object_key_cancels_and_a_missing_object_is_harmless() {
    let mut editor = structured("one\ntwo");
    press(&mut editor, "daqj");
    assert_eq!(editor.text(), "one\ntwo");
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "dah");
    assert_eq!(editor.text(), "one\ntwo");
}

#[test]
fn without_a_structure_these_keys_do_nothing() {
    let mut editor = Editor::new("one\ntwo");
    press(&mut editor, "]e>>dai");
    assert_eq!(editor.text(), "one\ntwo");
}

#[test]
fn a_fresh_modal_keeps_the_structure() {
    let mut editor = structured("one\ntwo");
    editor.modal = Modal::with_leader_of(&editor.modal);
    press(&mut editor, "]e");
    assert_eq!(editor.text(), "two\none");
}

#[test]
fn v_selects_and_y_takes_the_inclusive_end() {
    let mut editor = Editor::new("abcd\nef");
    press(&mut editor, "lvl");
    assert_eq!(editor.mode(), Mode::Visual);
    press(&mut editor, "y");
    assert_eq!(editor.mode(), Mode::Normal);
    assert_eq!(editor.cursor(), (0, 1));
    press(&mut editor, "$p");
    assert_eq!(editor.text(), "abcdbc\nef");
}

#[test]
fn a_selection_works_backward_and_across_lines() {
    let mut editor = Editor::new("abc\ndef");
    press(&mut editor, "jlvkd");
    assert_eq!(editor.text(), "af");
    assert_eq!(editor.mode(), Mode::Normal);
    assert_eq!(editor.cursor(), (0, 1));
}

#[test]
fn capital_v_takes_whole_lines_and_c_leaves_insert_mode() {
    let mut editor = Editor::new("one\ntwo\nthree");
    press(&mut editor, "Vj");
    assert_eq!(editor.mode(), Mode::VisualLine);
    press(&mut editor, "d");
    assert_eq!(editor.text(), "three");
    press(&mut editor, "Pgg");
    assert_eq!(editor.text(), "one\ntwo\nthree");
    press(&mut editor, "Vc");
    assert_eq!(editor.mode(), Mode::Insert);
    assert_eq!(editor.text(), "\ntwo\nthree");
}

#[test]
fn escape_and_the_same_key_leave_and_the_other_key_switches() {
    let mut editor = Editor::new("abc");
    press(&mut editor, "v");
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Normal);
    press(&mut editor, "vv");
    assert_eq!(editor.mode(), Mode::Normal);
    press(&mut editor, "vV");
    assert_eq!(editor.mode(), Mode::VisualLine);
    press(&mut editor, "d");
    assert_eq!(editor.text(), "");
}

#[test]
fn o_swaps_the_ends_and_counts_extend() {
    let mut editor = Editor::new("abcdef");
    press(&mut editor, "llv2l");
    assert_eq!(editor.cursor(), (0, 4));
    press(&mut editor, "oh");
    assert_eq!(editor.cursor(), (0, 1));
    press(&mut editor, "d");
    assert_eq!(editor.text(), "af");
}

#[test]
fn folded_lines_go_with_a_linewise_selection() {
    let mut editor = Editor::new("head\nbody\nmore\nend");
    editor.buffer.hide_lines(1..3);
    press(&mut editor, "Vd");
    assert_eq!(editor.text(), "end");
}

#[test]
fn the_span_is_exclusive_and_says_which_way_it_runs() {
    let mut editor = Editor::new("abcd\nef");
    press(&mut editor, "lvl");
    let span = editor.modal.selection(&editor.buffer).unwrap();
    assert_eq!(
        (span.start, span.end, span.reversed),
        ((0, 1), (0, 3), false)
    );
    editor.handle_key(Key::Escape);
    assert!(editor.modal.selection(&editor.buffer).is_none());

    let mut editor = Editor::new("ab\ncd");
    press(&mut editor, "jVk");
    let span = editor.modal.selection(&editor.buffer).unwrap();
    assert_eq!(
        (span.start, span.end, span.reversed),
        ((0, 0), (1, 2), true)
    );
}

#[test]
fn a_text_object_becomes_a_line_selection() {
    let mut editor = structured("one\ntwo\nend");
    press(&mut editor, "vai");
    assert_eq!(editor.mode(), Mode::VisualLine);
    assert_eq!(editor.cursor(), (1, 0));
    press(&mut editor, "d");
    assert_eq!(editor.text(), "end");
}

#[test]
fn the_leader_acts_on_the_selection_and_keeps_it_until_then() {
    let mut editor = structured("one\ntwo\nend");
    editor.modal.set_leader(LeaderBinding::group(
        "leader",
        vec![
            ('c', LeaderBinding::action("callout", "item.to-callout")),
            ('d', LeaderBinding::action("delete", "item.delete")),
        ],
    ));
    press(&mut editor, "Vj ");
    assert_eq!(editor.mode(), Mode::Leader);
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::VisualLine);
    press(&mut editor, " c");
    assert_eq!(editor.text(), "lines 0 to 1\nend");
    assert_eq!(editor.mode(), Mode::Normal);
    assert!(editor.modal.selection(&editor.buffer).is_none());

    press(&mut editor, "V d");
    assert_eq!(editor.text(), "end");
}

#[test]
fn a_refused_selection_change_ends_the_selection_with_a_notice() {
    let mut editor = structured("one");
    press(&mut editor, "V");
    let output = editor.modal.execute(
        Command::Restructure(Restructure::Demote),
        &mut editor.buffer,
    );
    assert_eq!(output, Some(Output::Notice("can't".to_string())));
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn select_all_takes_every_line_from_any_cursor() {
    let mut editor = Editor::new("one\ntwo\nend");
    press(&mut editor, "j");
    let output = editor.modal.execute(Command::SelectAll, &mut editor.buffer);
    assert_eq!(output, None);
    assert_eq!(editor.mode(), Mode::VisualLine);
    press(&mut editor, "d");
    assert_eq!(editor.text(), "");
}

#[test]
fn only_keys_that_mean_something_are_bound() {
    let mut modal = Modal::default();
    let mut buffer = RopeBuffer::new("abc");
    assert!(modal.binds(Key::Ctrl('r')));
    assert!(!modal.binds(Key::Ctrl('s')));
    modal.set_leader(LeaderBinding::group("leader", Vec::new()));
    let _ = modal.handle_key(Key::Char(' '), &mut buffer);
    assert!(modal.binds(Key::Ctrl('g')));
}

#[test]
fn pasted_text_replaces_the_selection_not_itself() {
    let mut editor = Editor::new("abcd");
    press(&mut editor, "lvl");
    editor.modal.paste_text("Z".to_string(), &mut editor.buffer);
    assert_eq!(editor.text(), "aZd");
    assert_eq!(editor.mode(), Mode::Normal);

    let mut editor = Editor::new("abcd");
    press(&mut editor, "llvl");
    editor.modal.paste_text("Z".to_string(), &mut editor.buffer);
    assert_eq!(editor.text(), "abZ");

    let mut editor = Editor::new("one\ntwo\nend");
    press(&mut editor, "V");
    editor
        .modal
        .paste_text("new".to_string(), &mut editor.buffer);
    assert_eq!(editor.text(), "new\ntwo\nend");

    let mut editor = Editor::new("abc");
    press(&mut editor, "l");
    editor.modal.paste_text("Z".to_string(), &mut editor.buffer);
    assert_eq!(editor.text(), "aZbc");
}

fn reading(text: &str) -> Editor {
    let mut editor = Editor::new(text);
    editor
        .modal
        .execute(Command::ToggleReading, &mut editor.buffer);
    editor
}

#[test]
fn reading_keys_ask_the_host_and_never_touch_the_text() {
    let mut editor = reading("one\ntwo");
    assert_eq!(editor.mode(), Mode::Reading);
    let mut last = None;
    for key in [Key::Char('5'), Key::Char('j')] {
        last = editor.modal.handle_key(key, &mut editor.buffer);
    }
    assert_eq!(last, Some(Output::Reader(Reader::Down, 5)));
    let top = [Key::Char('g'), Key::Char('g')]
        .map(|key| editor.modal.handle_key(key, &mut editor.buffer));
    assert_eq!(top[1], Some(Output::Reader(Reader::Top, 1)));
    press(&mut editor, "ddpxu");
    assert_eq!(editor.text(), "one\ntwo");
    assert_eq!(editor.cursor(), (0, 0));
}

#[test]
fn escape_and_i_leave_reading_and_the_leader_comes_back_to_it() {
    let mut editor = reading("one");
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Normal);
    assert!(!editor.modal.is_reading());

    let mut editor = reading("one");
    press(&mut editor, "i");
    assert_eq!(editor.mode(), Mode::Insert);
    assert!(!editor.modal.is_reading());

    let mut editor = reading("one");
    editor
        .modal
        .set_leader(LeaderBinding::group("leader", Vec::new()));
    press(&mut editor, " ");
    assert_eq!(editor.mode(), Mode::Leader);
    assert!(editor.modal.is_reading());
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Reading);
}

#[test]
fn reading_survives_a_fresh_modal() {
    let editor = reading("one");
    let fresh = Modal::with_leader_of(&editor.modal);
    assert_eq!(fresh.mode(), Mode::Reading);
}

#[test]
fn reading_ends_any_selection() {
    let mut editor = Editor::new("one");
    press(&mut editor, "v");
    editor
        .modal
        .execute(Command::ToggleReading, &mut editor.buffer);
    assert_eq!(editor.mode(), Mode::Reading);
    assert!(editor.modal.selection(&editor.buffer).is_none());
}

#[test]
fn the_file_prompt_takes_a_pasted_path_and_submits_it() {
    let mut editor = Editor::new("note");
    editor
        .modal
        .execute(Command::PromptForFile, &mut editor.buffer);
    assert_eq!(editor.mode(), Mode::CommandLine);
    assert_eq!(editor.modal.command_line(), Some("e "));
    editor.modal.paste_text(
        "/tmp/a b.fiche\nsecond line".to_string(),
        &mut editor.buffer,
    );
    assert_eq!(editor.text(), "note");
    assert_eq!(editor.modal.command_line(), Some("e /tmp/a b.fiche"));
    let output = editor.modal.handle_key(Key::Enter, &mut editor.buffer);
    assert_eq!(
        output,
        Some(Output::Ex(ExCommand::Edit("/tmp/a b.fiche".to_string())))
    );
    assert_eq!(editor.mode(), Mode::Normal);
}

#[test]
fn typing_e_works_too_and_alone_it_means_nothing() {
    let mut editor = Editor::new("note");
    press(&mut editor, ":edit x.fiche");
    let output = editor.modal.handle_key(Key::Enter, &mut editor.buffer);
    assert_eq!(
        output,
        Some(Output::Ex(ExCommand::Edit("x.fiche".to_string())))
    );
    press(&mut editor, ":e");
    let output = editor.modal.handle_key(Key::Enter, &mut editor.buffer);
    assert_eq!(
        output,
        Some(Output::Ex(ExCommand::Other {
            name: "e".to_string(),
            argument: String::new(),
        }))
    );
}

#[test]
fn the_command_line_and_leader_return_to_reading() {
    let mut editor = reading("one");
    editor
        .modal
        .set_leader(LeaderBinding::group("leader", Vec::new()));
    editor
        .modal
        .execute(Command::PromptForFile, &mut editor.buffer);
    editor.handle_key(Key::Escape);
    assert_eq!(editor.mode(), Mode::Reading);
    press(&mut editor, " ");
    editor.handle_key(Key::Backspace);
    assert_eq!(editor.mode(), Mode::Reading);
}

#[test]
fn a_prompt_opens_the_command_line_with_its_text_typed() {
    let mut editor = Editor::new("text");
    editor.modal.prompt("commit ");
    assert_eq!(editor.mode(), Mode::CommandLine);
    assert_eq!(editor.modal.command_line(), Some("commit "));
}

#[test]
fn a_command_the_host_defines_comes_back_as_its_name_and_the_rest_of_the_line() {
    let other = |name: &str, argument: &str| ExCommand::Other {
        name: name.to_string(),
        argument: argument.to_string(),
    };
    assert_eq!(
        crate::ex::parse("commit fix the  notes "),
        other("commit", "fix the  notes")
    );
    assert_eq!(crate::ex::parse("branch  draft "), other("branch", "draft"));
    assert_eq!(crate::ex::parse("commit"), other("commit", ""));
    assert_eq!(crate::ex::parse("commit "), other("commit", ""));
}

/// A buffer with a clipboard of its own, as a host that shares `y` and `p` with the system's.
struct Clipped {
    buffer: RopeBuffer,
    clipboard: Option<(String, bool)>,
}

impl Buffer for Clipped {
    fn line_count(&self) -> usize {
        self.buffer.line_count()
    }
    fn line(&self, line: usize) -> String {
        self.buffer.line(line)
    }
    fn cursor(&self) -> (usize, usize) {
        self.buffer.cursor()
    }
    fn set_cursor(&mut self, line: usize, column: usize) {
        self.buffer.set_cursor(line, column);
    }
    fn insert(&mut self, c: char) {
        self.buffer.insert(c);
    }
    fn delete_backward(&mut self) {
        self.buffer.delete_backward();
    }
    fn replace_span(&mut self, start: (usize, usize), end: (usize, usize), text: &str) {
        self.buffer.replace_span(start, end, text);
    }
    fn delete_lines(&mut self, lines: std::ops::RangeInclusive<usize>) {
        self.buffer.delete_lines(lines);
    }
    fn undo(&mut self) {
        self.buffer.undo();
    }
    fn redo(&mut self) {
        self.buffer.redo();
    }
    fn yanked(&mut self, text: &str, lines: bool) {
        self.clipboard = Some((text.to_string(), lines));
    }
    fn to_paste(&mut self) -> Option<(String, bool)> {
        self.clipboard.clone()
    }
}

#[test]
fn a_host_hears_each_yank_and_supplies_what_p_pastes() {
    let mut modal = Modal::default();
    let mut buffer = Clipped {
        buffer: RopeBuffer::new("one\ntwo"),
        clipboard: None,
    };
    for c in "yy".chars() {
        let _ = modal.handle_key(Key::Char(c), &mut buffer);
    }
    assert_eq!(buffer.clipboard, Some(("one".to_string(), true)));
    for c in "jdw".chars() {
        let _ = modal.handle_key(Key::Char(c), &mut buffer);
    }
    assert_eq!(buffer.clipboard, Some(("two".to_string(), false)));

    // Copied in another app since: p pastes that, not what was last yanked here.
    buffer.clipboard = Some(("three".to_string(), true));
    let _ = modal.handle_key(Key::Char('p'), &mut buffer);
    assert_eq!(buffer.buffer.text(), "one\n\nthree");
}
