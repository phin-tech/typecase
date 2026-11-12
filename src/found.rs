//! Asking, as an app starts, about the other apps on this Mac it's found ([`typecase_agent::discovery`]): whether its
//! agent may use their tools. Each is answered Allow or Never in the dialog; closing it is Not now for the rest, which
//! are asked about again at the next launch, and in the Agent panel meanwhile.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogClose, DialogFooter};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::*;
use typecase_agent::discovery::{Announced, Answer};

/// The dialog's words, in English with `%{name}` where something goes, translated by the app.
pub struct Wording {
    pub translate: Rc<dyn Fn(&str) -> String>,
}

impl Wording {
    /// In English.
    pub fn english() -> Wording {
        Wording {
            translate: Rc::new(str::to_string),
        }
    }

    /// Translated with `translate`.
    pub fn translated(translate: impl Fn(&str) -> String + 'static) -> Wording {
        Wording {
            translate: Rc::new(translate),
        }
    }

    fn say(&self, english: &str, values: &[(&str, &str)]) -> String {
        values
            .iter()
            .fold((self.translate)(english), |said, (name, value)| {
                said.replace(&format!("%{{{name}}}"), value)
            })
    }
}

/// Asks about `apps` in a dialog over `window`, saying `agent` is the one that would use their tools, and gives
/// `answer` each one's id and answer as it's given. Nothing is asked when there are none.
pub fn ask(
    apps: Vec<Announced>,
    agent: &str,
    wording: Wording,
    window: &mut Window,
    cx: &mut App,
    answer: impl Fn(&str, Answer, &mut Window, &mut App) + 'static,
) {
    if apps.is_empty() {
        return;
    }
    let answer = Rc::new(answer);
    let wording = Rc::new(wording);
    // What's been answered so far, by id, so its row says so in place of its buttons.
    let given: Rc<RefCell<HashMap<String, Answer>>> = Rc::default();
    let agent = agent.to_string();
    window.open_dialog(cx, move |dialog, window, cx| {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let rows: Vec<AnyElement> = apps
            .iter()
            .map(|app| {
                let id = app.id.clone();
                let button = |name: &str, label: String, said: Answer| {
                    let (answer, given, id) = (answer.clone(), given.clone(), id.clone());
                    Button::new(SharedString::from(format!("found-{name}-{id}")))
                        .small()
                        .label(label)
                        .on_click(move |_, window, cx| {
                            given.borrow_mut().insert(id.clone(), said);
                            answer(&id, said, window, cx);
                            window.refresh();
                        })
                };
                let state = given.borrow().get(&app.id).copied();
                h_flex()
                    .gap_3()
                    .justify_between()
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(div().font_semibold().child(app.title.clone()))
                            .child(div().text_sm().text_color(muted).child(wording.say(
                                "Let %{agent} use %{app}'s tools?",
                                &[("agent", &agent), ("app", &app.title)],
                            ))),
                    )
                    .child(match state {
                        Some(Answer::Allow) => div()
                            .text_sm()
                            .text_color(muted)
                            .child(wording.say("Allowed", &[]))
                            .into_any_element(),
                        Some(_) => div()
                            .text_sm()
                            .text_color(muted)
                            .child(wording.say("Won't ask again", &[]))
                            .into_any_element(),
                        None => h_flex()
                            .flex_none()
                            .gap_2()
                            .child(button("never", wording.say("Never", &[]), Answer::Never).ghost())
                            .child(button("allow", wording.say("Allow", &[]), Answer::Allow).primary())
                            .into_any_element(),
                    })
                    .into_any_element()
            })
            .collect();
        let done = given.borrow().len() == apps.len();
        dialog
            // In rems, so it grows with the text size the app sets.
            .w(rems(30.).to_pixels(window.rem_size()))
            .title(wording.say("Your Other Apps", &[]))
            .child(
                v_flex()
                    .gap_3()
                    .child(div().text_sm().text_color(muted).child(wording.say(
                        "These are on this Mac too. Their tools can be the agent's as well, and you can change \
                         your mind in Settings › Agent.",
                        &[],
                    )))
                    .children(rows),
            )
            .footer(DialogFooter::new().child(DialogClose::new().trigger({
                let label = if done {
                    wording.say("Done", &[])
                } else {
                    wording.say("Not Now", &[])
                };
                move |button| button.label(label.clone())
            })))
    });
}
