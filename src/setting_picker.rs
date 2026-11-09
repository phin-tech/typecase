//! A pop-up for one of an agent's settings, such as its model or how hard it thinks: the choices in a list with a
//! search box, each with its provider beside it, as `fireworks` beside DeepSeek. Typing narrows the list to the
//! choices whose name, value or provider has what's typed, so a model can be found among hundreds.
//!
//! It's gpui-kit's searchable `Select`, as the font picker is. The Agent panel shows one for each of its agent's
//! settings, and an app can show the same in its settings window. It says [`SettingPickerEvent::Chose`]; the owner
//! keeps the choice.

use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath, Sizable as _, h_flex};
use gpui_kit::*;
use typecase_agent::Setting;

/// A line in the list: a choice, or the agent's own when it has one unsaid.
#[derive(Debug, Clone)]
pub struct ChoiceLine {
    name: SharedString,
    provider: Option<SharedString>,
    /// The setting's name, for the button: `Model: Ember-1`.
    setting: SharedString,
    /// None for the agent's own.
    value: Option<String>,
}

impl SearchableListItem for ChoiceLine {
    type Value = Option<String>;

    fn title(&self) -> SharedString {
        format!("{}: {}", self.setting, self.name).into()
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(
            div()
                .child(format!("{}: {}", self.setting, self.name))
                .into_any_element(),
        )
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        h_flex()
            .w_full()
            .gap_3()
            .justify_between()
            .child(div().min_w_0().child(self.name.clone()))
            .children(self.provider.clone().map(|provider| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(provider)
            }))
    }

    fn value(&self) -> &Option<String> {
        &self.value
    }

    fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&query);
        has(&self.name)
            || self.value.as_deref().is_some_and(has)
            || self.provider.as_deref().is_some_and(has)
    }
}

/// The lines for `setting`: the agent's own first if `own` names it, then each choice.
pub fn lines(setting: &Setting, own: Option<&str>) -> Vec<ChoiceLine> {
    let name: SharedString = setting.name.clone().into();
    own.map(|own| ChoiceLine {
        name: own.to_string().into(),
        provider: None,
        setting: name.clone(),
        value: None,
    })
    .into_iter()
    .chain(setting.choices.iter().map(|choice| ChoiceLine {
        name: choice.name.clone().into(),
        provider: choice.provider.clone().map(SharedString::from),
        setting: name.clone(),
        value: Some(choice.value.clone()),
    }))
    .collect()
}

/// What the picker says when something is chosen from it: a choice's value, or none for the agent's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingPickerEvent {
    Chose(Option<String>),
}

/// A pop-up button naming what's chosen, opening the searchable list.
pub struct SettingPicker {
    setting: Setting,
    select: Entity<SelectState<SearchableVec<ChoiceLine>>>,
    _chose: Subscription,
}

impl EventEmitter<SettingPickerEvent> for SettingPicker {}

impl SettingPicker {
    /// Lists `setting`'s choices, with its current one on the button. `own` names the agent's own choice, listed
    /// first, for a setting that can be left to the agent, such as "Default".
    pub fn new(
        setting: Setting,
        own: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lines = lines(&setting, own.as_deref());
        let at = lines
            .iter()
            .position(|line| line.value == setting.current)
            .map(|row| IndexPath::default().row(row));
        let select = cx
            .new(|cx| SelectState::new(SearchableVec::new(lines), at, window, cx).searchable(true));
        let chose = cx.subscribe(
            &select,
            |_, _, event: &SelectEvent<SearchableVec<ChoiceLine>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    cx.emit(SettingPickerEvent::Chose(value.clone()));
                }
            },
        );
        SettingPicker {
            setting,
            select,
            _chose: chose,
        }
    }

    /// The setting it was made for, so its owner can tell when the agent's offer has changed.
    pub fn setting(&self) -> &Setting {
        &self.setting
    }
}

impl Render for SettingPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let find = format!("Find a {}", self.setting.name.to_lowercase());
        div().max_w(rems(16.)).child(
            Select::new(&self.select)
                .xsmall()
                .menu_width(rems(20.))
                .menu_max_h(px(360.))
                .search_placeholder(find),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::lines;
    use gpui_kit::component::searchable_list::SearchableListItem as _;
    use typecase_agent::{Choice, Setting, SettingKind};

    fn model() -> Setting {
        let choice = |value: &str, name: &str, provider: &str| Choice {
            value: value.into(),
            name: name.into(),
            description: None,
            provider: Some(provider.into()),
        };
        Setting {
            id: "model".into(),
            name: "Model".into(),
            kind: SettingKind::Model,
            current: None,
            choices: vec![
                choice("fireworks/ember-1", "Ember-1", "fireworks"),
                choice("openai-codex/gpt-6.1-sol", "GPT-6.1 Sol", "openai-codex"),
            ],
        }
    }

    #[test]
    fn a_choice_is_found_by_its_name_its_value_or_its_provider() {
        let lines = lines(&model(), Some("Default"));
        let found = |query: &str| -> Vec<Option<String>> {
            lines
                .iter()
                .filter(|line| line.matches(query))
                .map(|line| line.value.clone())
                .collect()
        };
        assert_eq!(found("sol"), [Some("openai-codex/gpt-6.1-sol".into())]);
        assert_eq!(found("FIREWORKS"), [Some("fireworks/ember-1".into())]);
        assert_eq!(found("default"), [None], "the agent's own, listed first");
        assert_eq!(lines[1].title(), "Model: Ember-1");
    }
}
