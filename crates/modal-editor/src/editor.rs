use gpui_kit::base::input::{EditorState, Position};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

use typecase_vim::{
    Command, Key, Keymap, LeaderBinding, LeaderMenu, Modal, Mode, Output, Preset, Structure,
};

use crate::block_cursor::{CursorColors, block_cursor};
use crate::buffer::EditorBuffer;
use crate::clipboard::Clipboard;
use crate::keys::{menu_key, translate};
use crate::overlay::{Overlay, OverlayContent, overlays};
use crate::placing::placing_marks;

/// Rows in proportion to the font, roomier than the kit's for long writing.
const LINE_HEIGHT: f32 = 1.65;

/// An editor with modal keys. Render it as a child, and reach the underlying
/// [`EditorState`] through [`Self::state`] for anything else the kit offers. `:` commands
/// and leader actions that concern the host, such as saving, arrive as [`Output`] events.
pub struct ModalEditor {
    modal: Modal,
    state: Entity<EditorState>,
    /// The app's own, or else the theme's.
    cursor_colors: Option<CursorColors>,
    /// The cursor while a selection is drawn, since the kit keeps its own at the selection's
    /// end and Visual mode's end is inclusive.
    selection_head: Option<usize>,
    /// The selection the engine last drew, to tell it from one the mouse made since.
    drawn: Option<std::ops::Range<usize>>,
    /// A button is down over the text, so changes to the selection are the mouse's.
    mouse_down: bool,
    overlays: Vec<Overlay>,
    /// How the clipboard is written and read: by `copy` and `cut`, and by `y` and `p` too
    /// while `yanks_on_clipboard` is on.
    clipboard: Clipboard,
    yanks_on_clipboard: bool,
    _keys: Subscription,
    _selection: Subscription,
}

impl EventEmitter<Output> for ModalEditor {}

impl ModalEditor {
    /// `configure` runs before the text is loaded, so highlighters see the whole document.
    pub fn new(
        text: &str,
        configure: impl FnOnce(EditorState, &mut Context<EditorState>) -> EditorState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| {
            let mut state = configure(EditorState::new(window, cx), cx);
            state.set_value(text.to_string(), window, cx);
            state.set_selected_range(0..0, cx);
            state.set_readonly(true, cx);
            // Normal and Visual mode are read-only and draw a block cursor of their own, and a
            // Visual-line selection shows in the gutter as the text's does.
            state.set_caret_hidden_while_readonly(true, cx);
            state.set_selection_in_gutter(true, cx);
            state
        });
        state.update(cx, |state, cx| state.focus(window, cx));

        // Interceptors run before key bindings, so Normal mode sees keys the editor binds.
        let view = cx.entity().downgrade();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let handled = view
                .update(cx, |view, cx| {
                    view.on_keystroke(&event.keystroke, window, cx)
                })
                .unwrap_or(false);
            if handled {
                cx.stop_propagation();
            }
        });

        let selection = cx.observe_in(&state, window, |view, _, window, cx| {
            view.follow_mouse(window, cx);
        });

        Self {
            modal: Modal::default(),
            state,
            cursor_colors: None,
            selection_head: None,
            drawn: None,
            mouse_down: false,
            overlays: Vec::new(),
            clipboard: Clipboard::system(),
            yanks_on_clipboard: false,
            _keys: keys,
            _selection: selection,
        }
    }

    /// Draws the Normal mode block in `colors`, or in the theme's with none, as it does to begin with.
    pub fn set_cursor_colors(&mut self, colors: Option<CursorColors>, cx: &mut Context<Self>) {
        self.cursor_colors = colors;
        cx.notify();
    }

    pub fn state(&self) -> &Entity<EditorState> {
        &self.state
    }

    pub fn mode(&self) -> Mode {
        self.modal.mode()
    }

    /// Whether the host's rendered view should be up.
    pub fn is_reading(&self) -> bool {
        self.modal.is_reading()
    }

    /// Replaces the text and returns to Normal mode, at the start of `line`.
    pub fn load(&mut self, text: &str, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = Modal::with_leader_of(&self.modal);
        self.selection_head = None;
        self.state.update(cx, |state, cx| {
            state.set_value(text.to_string(), window, cx);
            state.set_cursor_position(Position::new(line as u32, 0), window, cx);
            state.set_cursor_head(None, cx);
            state.set_readonly(true, cx);
        });
        cx.notify();
    }

    /// Replaces a byte range as one undo step, leaving the cursor where it was.
    pub fn replace_range(
        &mut self,
        range: std::ops::Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |state, cx| {
            let cursor = state.cursor();
            state.set_selected_range(range.clone(), cx);
            state.replace(text.to_string(), window, cx);
            let moved = if cursor >= range.end {
                (cursor + text.len()).saturating_sub(range.len())
            } else if cursor > range.start && text.len() == range.len() {
                // Stepping a date repeatedly needs to stay on the part it's changing.
                cursor
            } else {
                cursor.min(range.start)
            };
            state.set_selected_range(moved..moved, cx);
        });
        cx.notify();
    }

    /// Moves the cursor to the start of `line`.
    pub fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.set_cursor_position(Position::new(line as u32, 0), window, cx);
        });
        cx.notify();
    }

    /// Starts typing at the cursor.
    pub fn enter_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drive(window, cx, |engine, buffer| {
            engine.execute(Command::EnterInsert, buffer)
        });
        cx.notify();
    }

    /// Opens the command line with `text` already typed, for a command the host defines.
    pub fn prompt(&mut self, text: &str, cx: &mut Context<Self>) {
        self.modal.prompt(text);
        cx.notify();
    }

    /// Moves focus into the editor, as after closing something drawn over it.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Runs a [`Command`] by name, returning whether the name was known.
    pub fn run_named(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(command) = Command::named(name) else {
            return false;
        };
        let output = self.drive(window, cx, |engine, buffer| engine.execute(command, buffer));
        if let Some(output) = output {
            cx.emit(output);
        }
        cx.notify();
        true
    }

    /// How [`Self::copy`] and [`Self::cut`] write the clipboard, and `y` and `p` while
    /// [`Self::set_yanks_on_clipboard`] has them share it. [`Clipboard::system`] until then.
    pub fn set_clipboard(&mut self, clipboard: Clipboard) {
        self.clipboard = clipboard;
    }

    /// Whether `y`, `d`, `c` and `x` put what they take on the clipboard too, and `p` pastes
    /// what's there, as Vim's `clipboard=unnamed` does. Off, they keep to the engine's register.
    pub fn set_yanks_on_clipboard(&mut self, on: bool) {
        self.yanks_on_clipboard = on;
    }

    /// Puts the selection on the system clipboard, as the clipboard given writes it.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        if self.selection_head.is_some() {
            let text = self.state.read(cx).selected_text().to_string();
            self.write_clipboard(&text, cx);
        }
    }

    fn write_clipboard(&self, text: &str, cx: &mut App) {
        (self.clipboard.write)(text, false, cx);
    }

    /// Moves the selection to the system clipboard, as one undo step.
    pub fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection_head.is_none() {
            return;
        }
        let text = self.state.read(cx).selected_text().to_string();
        self.write_clipboard(&text, cx);
        self.run_named("selection.delete", window, cx);
    }

    /// Pastes text at the cursor, replacing any selection.
    pub fn paste_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode() == Mode::Insert {
            self.state
                .update(cx, |state, cx| state.insert(text, window, cx));
        } else {
            self.drive(window, cx, |engine, buffer| {
                engine.paste_text(text, buffer);
                None
            });
        }
        cx.notify();
    }

    /// Sets the tree behind `SPC`.
    pub fn set_leader(&mut self, root: LeaderBinding) {
        self.modal.set_leader(root);
    }

    /// Sets which keys mean what in each mode.
    pub fn set_keymap(&mut self, keymap: Arc<Keymap>) {
        self.modal.set_keymap(keymap);
    }

    /// The set of keys the keymap started from, which decides how a selection behaves.
    pub fn preset(&self) -> Preset {
        self.modal.preset()
    }

    /// Sets the pictures drawn over lines of the text.
    pub fn set_overlays(&mut self, overlays: Vec<Overlay>, cx: &mut Context<Self>) {
        if self.overlays != overlays {
            self.overlays = overlays;
            cx.notify();
        }
    }

    pub fn overlays(&self) -> &[Overlay] {
        &self.overlays
    }

    /// Sets what structural commands and text objects use.
    pub fn set_structure(&mut self, structure: Structure) {
        self.modal.set_structure(structure);
    }

    /// The which-key panel's contents, while the leader menu is open.
    pub fn leader_menu(&self) -> Option<LeaderMenu> {
        self.modal.leader_menu()
    }

    /// The command line as shown, with its `:` or `/`, while it's open.
    pub fn command_line(&self) -> Option<String> {
        let line = self.modal.command_line()?;
        Some(format!("{}{line}", self.modal.command_prompt()))
    }

    /// Makes what the mouse selects a Visual selection, so every key can act on it, and
    /// ends the selection when a click collapses it.
    fn follow_mouse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mouse_down
            || !matches!(self.mode(), Mode::Normal | Mode::Visual | Mode::VisualLine)
        {
            return;
        }
        let (range, cursor) = {
            let state = self.state.read(cx);
            (state.selected_range(), state.cursor())
        };
        if self.drawn.as_ref() == Some(&range) {
            return;
        }
        // Already where the mouse put it, so nothing should move it back.
        self.selection_head = None;
        if range.is_empty() {
            if self.drawn.take().is_some() {
                self.drive(window, cx, |engine, buffer| {
                    engine.clear_selection(buffer);
                    None
                });
            }
        } else {
            let reversed = cursor == range.start && cursor != range.end;
            self.drive(window, cx, |engine, buffer| {
                let first = buffer.position(range.start);
                let last = buffer.last_position(range.end);
                engine.select(first, last.max(first), reversed, buffer);
                None
            });
        }
        cx.notify();
    }

    /// Runs the engine with the cursor where it expects it, then draws any selection.
    fn drive(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut Modal, &mut EditorBuffer<'_, '_>) -> Option<Output>,
    ) -> Option<Output> {
        let engine = &mut self.modal;
        let selection_head = &mut self.selection_head;
        let drawn = &mut self.drawn;
        let clipboard = self.yanks_on_clipboard.then_some(&self.clipboard);
        self.state.update(cx, |state, cx| {
            if let Some(head) = selection_head.take() {
                state.set_selected_range(head..head, cx);
            }
            let mut buffer = EditorBuffer {
                state,
                window,
                cx,
                clipboard,
            };
            let output = run(engine, &mut buffer);
            if let Some(span) = engine.selection(&buffer) {
                *selection_head = Some(buffer.state.cursor());
                let start = buffer.offset(span.start.0, span.start.1);
                let end = buffer.offset(span.end.0, span.end.1);
                buffer.state.set_selected_range(start..end, buffer.cx);
                buffer.state.set_selection_reversed(span.reversed);
                *drawn = Some(start..end);
            } else {
                *drawn = None;
            }
            let head = *selection_head;
            buffer.state.set_cursor_head(head, buffer.cx);
            buffer
                .state
                .set_readonly(engine.mode() != Mode::Insert, buffer.cx);
            output
        })
    }

    /// Returns whether the engine took the key. Keys are left alone while another
    /// element has focus. In Insert mode only Escape is taken, so typing reaches the
    /// editor directly and keeps IME composition. A ctrl chord the engine doesn't bind goes
    /// on to the app, which is where its ctrl shortcuts live off macOS. An option chord the
    /// engine doesn't bind goes on too, so it can still type its character.
    fn on_keystroke(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.state.focus_handle(cx).is_focused(window) {
            return false;
        }
        // A menu the editor has open, such as the fixes `cmd-.` offers, takes the keys that move
        // through it. Without this, Normal mode would take them for its own.
        if let Some(action) = menu_key(keystroke, self.modal.mode() != Mode::Insert)
            && self.state.read(cx).code_action_menu_state().open
        {
            return self.state.update(cx, |state, cx| {
                state.route_overlay_action(action, window, cx)
            });
        }
        let Some(key) = translate(keystroke) else {
            return false;
        };
        if self.modal.mode() == Mode::Insert && key != Key::Escape {
            return false;
        }
        if matches!(key, Key::Ctrl(_) | Key::Alt(_)) && !self.modal.binds(key) {
            return false;
        }

        let command = self.drive(window, cx, |engine, buffer| engine.handle_key(key, buffer));
        if let Some(command) = command {
            cx.emit(command);
        }
        cx.notify();
        true
    }
}

impl Render for ModalEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self
            .cursor_colors
            .unwrap_or_else(|| CursorColors::from_theme(cx));
        // Rows show the cursor's line themselves, and its character here is only source.
        let line = self.state.read(cx).cursor_position().line as usize;
        let on_rows = self.overlays.iter().any(|overlay| {
            matches!(overlay.content, OverlayContent::Rows(_))
                && (overlay.first_line..=overlay.last_line).contains(&line)
        });
        div()
            // Here as well as on the text, because the block cursor is drawn beside it and
            // has to shape its character in the same font.
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(cx.theme().mono_font_size)
            // Lets the host bind keys that apply only while the keys are modal.
            .key_context(if self.modal.mode() == Mode::Insert {
                "ModalInsert"
            } else {
                "ModalEditor"
            })
            .relative()
            .size_full()
            .capture_any_mouse_down(cx.listener(|view, _, _, _| view.mouse_down = true))
            .capture_any_mouse_up(cx.listener(|view, _, _, _| view.mouse_down = false))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.mouse_down = false),
            )
            .child(
                component::input::Editor::new(&self.state)
                    .appearance(false)
                    .line_height(relative(LINE_HEIGHT))
                    .h_full(),
            )
            .child(overlays(self.state.clone(), self.overlays.clone()))
            .when_some(self.modal.placement(), |this, placement| {
                this.child(placing_marks(
                    self.state.clone(),
                    placement,
                    cx.theme().selection.opacity(0.5),
                    cx.theme().primary,
                ))
            })
            .when(
                !matches!(self.modal.mode(), Mode::Insert | Mode::Placing) && !on_rows,
                |this| {
                    this.child(block_cursor(
                        self.state.clone(),
                        self.selection_head,
                        colors,
                    ))
                },
            )
    }
}

#[cfg(test)]
mod tests {
    // Not a glob: the kit's `test` macro would shadow the `#[test]` it expands to.
    use super::{ModalEditor, Mode};
    use gpui_kit::base::input::InputState;
    use gpui_kit::{
        AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render,
        TestAppContext, VisualTestContext, Window,
    };

    fn open<'a>(
        cx: &'a mut TestAppContext,
        text: &'static str,
    ) -> (Entity<ModalEditor>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.add_window_view(|window, cx| ModalEditor::new(text, |state, _| state, window, cx))
    }

    fn value(view: &Entity<ModalEditor>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |view, cx| view.state.read(cx).value().to_string())
    }

    #[gpui_kit::test]
    fn normal_mode_keys_move_and_never_edit(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "abc\ndef");
        cx.simulate_keystrokes("l j q backspace enter");
        assert_eq!(value(&view, cx), "abc\ndef");
        view.read_with(cx, |view, cx| {
            assert_eq!(view.state.read(cx).cursor(), 5);
            assert_eq!(view.mode(), Mode::Normal);
        });
    }

    #[gpui_kit::test]
    fn insert_mode_types_into_the_editor_and_escape_steps_back(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "ac");
        cx.simulate_keystrokes("l i b");
        assert_eq!(value(&view, cx), "abc");
        cx.simulate_keystrokes("backspace");
        assert_eq!(value(&view, cx), "ac");
        cx.simulate_keystrokes("enter");
        assert_eq!(value(&view, cx), "a\nc");
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |view, cx| {
            assert_eq!(view.mode(), Mode::Normal);
            assert!(view.state.read(cx).cursor() <= 2);
        });
        cx.simulate_keystrokes("q");
        assert_eq!(value(&view, cx), "a\nc");
    }

    #[gpui_kit::test]
    fn an_unbound_ctrl_chord_goes_on_to_the_app(cx: &mut TestAppContext) {
        gpui_kit::actions!(test, [Reached]);
        let reached = std::rc::Rc::new(std::cell::Cell::new(false));
        let (_view, cx) = open(cx, "abc");
        cx.update(|_, cx| {
            cx.bind_keys([gpui_kit::KeyBinding::new("ctrl-k", Reached, None)]);
            let reached = reached.clone();
            cx.on_action(move |_: &Reached, _| reached.set(true));
        });
        cx.simulate_keystrokes("ctrl-k");
        assert!(reached.get());
    }

    struct Host {
        editor: Entity<ModalEditor>,
        field: Entity<InputState>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui_kit::div()
                .child(self.editor.clone())
                .child(gpui_kit::component::input::Input::new(&self.field))
        }
    }

    #[gpui_kit::test]
    fn another_focused_field_keeps_its_keys(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (host, cx) = cx.add_window_view(|window, cx| Host {
            editor: cx.new(|cx| ModalEditor::new("abc", |state, _| state, window, cx)),
            field: cx.new(|cx| InputState::new(window, cx)),
        });
        cx.update(|window, cx| {
            let field = host.read(cx).field.focus_handle(cx);
            window.focus(&field, cx);
        });
        cx.simulate_keystrokes("j i");
        host.read_with(cx, |host, cx| {
            assert_eq!(host.field.read(cx).value(), "ji");
            assert_eq!(host.editor.read(cx).mode(), Mode::Normal);
        });
    }

    fn drag(cx: &mut VisualTestContext, from: f32, to: f32) {
        use gpui_kit::{Modifiers, MouseButton, point, px};
        let at = |x: f32| point(px(x), px(12.));
        cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(to), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_drag_is_a_visual_selection_that_keys_can_use(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "hello world, this is a line");
        drag(cx, 30., 120.);
        let selected = view.read_with(cx, |view, cx| {
            assert_eq!(view.mode(), Mode::Visual);
            view.state.read(cx).selected_text().to_string()
        });
        assert!(!selected.is_empty());
        cx.simulate_keystrokes("d");
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert_eq!(view.mode(), Mode::Normal));
        assert_eq!(
            value(&view, cx),
            "hello world, this is a line".replacen(&selected, "", 1)
        );
    }

    #[gpui_kit::test]
    fn a_drag_can_be_copied_and_stays_selected(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "hello world, this is a line");
        drag(cx, 30., 120.);
        let selected = view.read_with(cx, |view, cx| {
            view.state.read(cx).selected_text().to_string()
        });
        cx.update(|_, cx| view.update(cx, ModalEditor::copy));
        let copied = cx.update(|_, cx| cx.read_from_clipboard());
        assert_eq!(copied.and_then(|item| item.text()), Some(selected));
        view.read_with(cx, |view, _| assert_eq!(view.mode(), Mode::Visual));
    }

    #[gpui_kit::test]
    fn with_the_system_clipboard_y_and_p_meet_other_apps(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "one\ntwo");
        cx.update(|_, cx| {
            view.update(cx, |view, _| view.set_yanks_on_clipboard(true));
        });
        cx.simulate_keystrokes("y y");
        cx.run_until_parked();
        let copied = cx.update(|_, cx| cx.read_from_clipboard());
        assert_eq!(
            copied.and_then(|item| item.text()).as_deref(),
            Some("one\n")
        );

        cx.update(|_, cx| {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("three\n".into()));
        });
        cx.simulate_keystrokes("j p");
        cx.run_until_parked();
        assert_eq!(value(&view, cx), "one\ntwo\nthree");
    }

    #[gpui_kit::test]
    fn dragging_backwards_selects_the_same_text(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "hello world, this is a line");
        drag(cx, 120., 30.);
        view.read_with(cx, |view, cx| {
            assert_eq!(view.mode(), Mode::Visual);
            assert!(!view.state.read(cx).selected_range().is_empty());
        });
    }

    #[gpui_kit::test]
    fn a_click_ends_the_selection_and_a_click_alone_never_starts_one(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "hello world, this is a line");
        drag(cx, 60., 60.);
        view.read_with(cx, |view, _| assert_eq!(view.mode(), Mode::Normal));
        drag(cx, 30., 120.);
        drag(cx, 200., 200.);
        view.read_with(cx, |view, cx| {
            assert_eq!(view.mode(), Mode::Normal);
            assert!(view.state.read(cx).selected_range().is_empty());
        });
    }
}
