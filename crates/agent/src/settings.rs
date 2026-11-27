//! What an agent lets be chosen for a conversation: its model, how hard it thinks, and how freely it acts.
//!
//! An ACP agent says what it offers when its session begins, and again when it changes, as its `configOptions`; each
//! is a [`Setting`], with its [`Choice`]s, and one is changed while the agent runs. Claude Code, Pi and Pi in Go say
//! nothing of the kind, so [`line_settings`] gives what their command lines take, and a change starts them again.
//!
//! What the person chose is [`Chosen`], kept by the app for each agent and given to each new conversation, where it's
//! taken only if the agent still offers it. An ACP agent is also put in its most careful mode ([`CAREFUL`]), so it asks
//! before doing what the app's tools don't, and the panel refuses it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AgentKind;

/// Something an agent lets be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Setting {
    /// What the agent calls it, to change it by: `model`, `reasoning_effort`.
    pub id: String,
    /// As it's shown: `Model`, `Reasoning effort`.
    pub name: String,
    pub kind: SettingKind,
    /// The value chosen now; none for the agent's own, unsaid, as Claude Code's model before one's chosen.
    pub current: Option<String>,
    pub choices: Vec<Choice>,
}

impl Setting {
    /// The setting the agent calls `id`, shown as `name`, with `choices` and the agent's own value chosen.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: SettingKind,
        choices: Vec<Choice>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            current: None,
            choices,
        }
    }

    /// With `value` chosen now.
    pub fn current(mut self, value: impl Into<String>) -> Self {
        self.current = Some(value.into());
        self
    }
}

/// What a [`Setting`] is for, so the panel knows the model from the effort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingKind {
    Model,
    /// How hard it thinks: ACP's `thought_level`.
    Effort,
    /// How freely it acts: `read-only`, `plan`, `agent`.
    Mode,
    Other,
}

impl SettingKind {
    /// Whether a choice of it is shown, and kept for the agent's conversations after: its model, effort and mode.
    pub fn is_kept(self) -> bool {
        matches!(
            self,
            SettingKind::Model | SettingKind::Effort | SettingKind::Mode
        )
    }
}

/// One of a [`Setting`]'s values.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Choice {
    pub value: String,
    pub name: String,
    pub description: Option<String>,
    /// Whose it is, for a model: `fireworks`, `openai-codex`. Taken from a `provider/model` value, or else the
    /// group the agent put it in; none when neither says.
    pub provider: Option<String>,
}

impl Choice {
    /// `value`, shown as `name`, with no description or provider.
    pub fn new(value: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            name: name.into(),
            description: None,
            provider: None,
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn provider(mut self, provider: impl Into<String>) -> Self {
        self.provider = Some(provider.into());
        self
    }
}

/// The provider a `provider/model` value names, if it does.
fn provider_of(value: &str) -> Option<String> {
    let (provider, model) = value.split_once('/')?;
    (!provider.is_empty() && !model.is_empty()).then(|| provider.to_string())
}

/// What the person chose for an agent: kept by the app, and given to each conversation with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Chosen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// An ACP agent's mode, taken over [`CAREFUL`] where the agent offers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

impl Chosen {
    /// `model` and `effort` chosen; none is the agent's own.
    pub fn new(model: Option<String>, effort: Option<String>) -> Self {
        Self {
            model,
            effort,
            mode: None,
        }
    }

    /// With `mode` chosen; none leaves the agent in its most careful.
    pub fn mode(mut self, mode: Option<String>) -> Self {
        self.mode = mode;
        self
    }

    /// What's chosen for settings of `kind`.
    pub fn of(&self, kind: SettingKind) -> Option<&str> {
        match kind {
            SettingKind::Model => self.model.as_deref(),
            SettingKind::Effort => self.effort.as_deref(),
            SettingKind::Mode => self.mode.as_deref(),
            _ => None,
        }
    }

    /// With `value` chosen for settings of `kind`; none goes back to the agent's own.
    pub fn with(mut self, kind: SettingKind, value: Option<String>) -> Chosen {
        match kind {
            SettingKind::Model => self.model = value,
            SettingKind::Effort => self.effort = value,
            SettingKind::Mode => self.mode = value,
            _ => {}
        }
        self
    }
}

/// The modes an ACP agent is put in unless another's chosen, the first it offers, most careful first: Codex's
/// `read-only`, Cursor's `ask`, Claude's and oh-my-pi's `default` (which asks rather than going ahead). Each still
/// uses the app's MCP tools. A `plan` mode isn't one: Cursor's and Claude's only write a plan, and leave the app's
/// tools alone, so an agent offering none of these is left in its own.
pub const CAREFUL: [&str; 3] = ["read-only", "ask", "default"];

/// The settings an ACP agent's `configOptions` say, as `session/new` and `session/set_config_option` answer and
/// `config_option_update` says them. A choice in a group is taken as any other.
pub fn from_config_options(options: &Value) -> Vec<Setting> {
    options
        .as_array()
        .into_iter()
        .flatten()
        .filter(|option| option["type"] == "select" || option.get("options").is_some())
        .filter_map(|option| {
            let id = option["id"].as_str()?.to_string();
            let kind = match option["category"].as_str() {
                Some("model") => SettingKind::Model,
                Some("thought_level") => SettingKind::Effort,
                Some("mode") => SettingKind::Mode,
                _ => SettingKind::Other,
            };
            let mut choices = vec![];
            for choice in option["options"].as_array().into_iter().flatten() {
                match choice.get("options") {
                    Some(group) => {
                        let named = choice["name"].as_str().map(str::to_string);
                        choices.extend(
                            group
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(choice_of)
                                .map(|choice| Choice {
                                    provider: choice.provider.or_else(|| named.clone()),
                                    ..choice
                                }),
                        );
                    }
                    None => choices.extend(choice_of(choice)),
                }
            }
            Some(Setting {
                name: option["name"].as_str().unwrap_or(&id).to_string(),
                id,
                kind,
                current: option["currentValue"].as_str().map(str::to_string),
                choices,
            })
        })
        .collect()
}

fn choice_of(choice: &Value) -> Option<Choice> {
    let value = choice["value"].as_str()?.to_string();
    Some(Choice {
        name: choice["name"].as_str().unwrap_or(&value).to_string(),
        description: choice["description"].as_str().map(str::to_string),
        provider: provider_of(&value),
        value,
    })
}

/// What Claude Code, Pi and Pi in Go take on their command lines, with `chosen` as current: Claude Code's model by
/// alias and its effort, the Pi family's thinking and the `models` Pi lists (`path::models`). None for an ACP agent,
/// which says its own.
pub fn line_settings(kind: AgentKind, models: &[String], chosen: &Chosen) -> Vec<Setting> {
    let choices = |values: &[(&str, &str)]| -> Vec<Choice> {
        values
            .iter()
            .map(|(value, name)| Choice {
                value: value.to_string(),
                name: name.to_string(),
                description: None,
                provider: None,
            })
            .collect()
    };
    let setting = |id: &str, name: &str, kind: SettingKind, choices: Vec<Choice>| Setting {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        current: chosen.of(kind).map(str::to_string),
        choices,
    };
    match kind {
        AgentKind::Claude => vec![
            setting(
                "model",
                "Model",
                SettingKind::Model,
                choices(&[
                    ("fable", "Fable"),
                    ("opus", "Opus"),
                    ("sonnet", "Sonnet"),
                    ("haiku", "Haiku"),
                ]),
            ),
            setting(
                "effort",
                "Effort",
                SettingKind::Effort,
                choices(&[
                    ("low", "Low"),
                    ("medium", "Medium"),
                    ("high", "High"),
                    ("xhigh", "Extra high"),
                    ("max", "Max"),
                ]),
            ),
        ],
        AgentKind::Pi | AgentKind::Pig => {
            let mut settings = vec![];
            if !models.is_empty() {
                let models = models
                    .iter()
                    .map(|model| Choice {
                        // Pi lists `provider/model`; the provider is said beside it.
                        name: model
                            .split_once('/')
                            .map_or_else(|| model.clone(), |(_, name)| name.to_string()),
                        provider: provider_of(model),
                        value: model.clone(),
                        description: None,
                    })
                    .collect();
                settings.push(setting("model", "Model", SettingKind::Model, models));
            }
            settings.push(setting(
                "thinking",
                "Thinking",
                SettingKind::Effort,
                choices(&[
                    ("off", "Off"),
                    ("minimal", "Minimal"),
                    ("low", "Low"),
                    ("medium", "Medium"),
                    ("high", "High"),
                    ("xhigh", "Extra high"),
                    ("max", "Max"),
                ]),
            ));
            settings
        }
        AgentKind::Omp | AgentKind::Acp => vec![],
    }
}

/// The models `pi --list-models` (or Pi in Go's) lists, as `provider/model`, from its table.
pub fn parse_models(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let provider = columns.next()?;
            let model = columns.next()?;
            (provider != "provider").then(|| format!("{provider}/{model}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_acp_agents_options_are_read_with_their_kinds_and_choices() {
        // Cut down from Codex's and OpenCode's.
        let options = json!([
            { "id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": "agent",
              "options": [{ "value": "read-only", "name": "Read-only", "description": "Asks first" }, { "value": "agent", "name": "Agent" }] },
            { "id": "reasoning_effort", "name": "Reasoning effort", "category": "thought_level", "type": "select",
              "currentValue": "medium", "options": [{ "value": "low", "name": "Low" }, { "value": "medium", "name": "Medium" }] },
            { "id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "opencode/big-pickle",
              "options": [{ "group": "free", "name": "Free", "options": [{ "value": "opencode/big-pickle", "name": "Big Pickle" }] }] },
            { "id": "fast", "name": "Fast", "type": "boolean", "currentValue": false },
        ]);
        let settings = from_config_options(&options);
        assert_eq!(settings.len(), 3, "the switch isn't a choice of values");
        assert_eq!(settings[0].kind, SettingKind::Mode);
        assert_eq!(
            settings[0].choices[0].description.as_deref(),
            Some("Asks first")
        );
        assert_eq!(
            (settings[1].kind, settings[1].current.as_deref()),
            (SettingKind::Effort, Some("medium"))
        );
        assert_eq!(
            settings[2].choices[0].value, "opencode/big-pickle",
            "from its group"
        );
        assert_eq!(
            settings[2].choices[0].provider.as_deref(),
            Some("opencode"),
            "from its value, before its group's name"
        );
        assert_eq!(settings[1].choices[0].provider, None);
    }

    #[test]
    fn claude_code_and_pi_offer_what_their_command_lines_take() {
        let chosen = Chosen::new(Some("opus".into()), None);
        let claude = line_settings(AgentKind::Claude, &[], &chosen);
        assert_eq!(claude[0].current.as_deref(), Some("opus"));
        assert_eq!(claude[1].current, None, "its own until chosen");
        assert!(
            claude[1]
                .choices
                .iter()
                .any(|choice| choice.value == "xhigh")
        );
        let pi = line_settings(
            AgentKind::Pi,
            &["openai-codex/gpt-6.1-sol".into()],
            &Chosen::default(),
        );
        assert_eq!(
            pi.iter().map(|setting| setting.kind).collect::<Vec<_>>(),
            [SettingKind::Model, SettingKind::Effort]
        );
        assert!(
            line_settings(AgentKind::Omp, &[], &chosen).is_empty(),
            "it says its own"
        );
    }

    #[test]
    fn pis_model_list_is_read_from_its_table() {
        let listing = "provider       model           context  max-out  thinking  images\nopenai-codex   gpt-6.1-sol     500K     128K     yes       yes\nanthropic      claude-opus-5-5 1M       128K     yes       yes\n\n";
        assert_eq!(
            parse_models(listing),
            ["openai-codex/gpt-6.1-sol", "anthropic/claude-opus-5-5"]
        );
    }

    #[test]
    fn a_choice_is_kept_by_its_kind() {
        let chosen = Chosen::default().with(SettingKind::Effort, Some("high".into()));
        assert_eq!(chosen.of(SettingKind::Effort), Some("high"));
        assert_eq!(chosen.of(SettingKind::Model), None);
        assert_eq!(
            serde_json::to_value(&chosen).unwrap(),
            json!({ "effort": "high" })
        );
    }
}

/// The ACP agent an app runs when its agent is one: from the ACP registry, with its id there, or a command line of
/// the person's own, with none. Either way, how to run it. Apps keep it in their settings as it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AcpChoice {
    /// As the registry has it: `codex-acp`, `opencode`. Empty for a command of the person's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub agent: crate::AcpAgent,
}

impl AcpChoice {
    /// One the registry offers, as [`crate::registry::prepare`] made it ready.
    pub fn registered(id: impl Into<String>, agent: crate::AcpAgent) -> AcpChoice {
        AcpChoice {
            id: id.into(),
            agent,
        }
    }

    /// An ACP agent run by a command line of the person's own, such as `~/bin/agent --acp` or `gemini --acp`: a path
    /// from `/` or `~`, or a name found on the agent's `PATH`, then its arguments. Quotes keep a part with spaces
    /// whole.
    pub fn command(line: &str, home: Option<&std::path::Path>) -> Result<AcpChoice, String> {
        let mut words = split_words(line)?.into_iter();
        let program = words.next().ok_or("No command was given.")?;
        let program = match (program.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => std::path::PathBuf::from(&program),
        };
        if program.components().count() > 1 && !program.is_absolute() {
            return Err("A path to an agent starts from / or ~.".to_string());
        }
        if program.is_absolute() && !program.is_file() {
            return Err(format!("There's no file at {}.", program.display()));
        }
        let label = program
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let mut agent = crate::AcpAgent::new(label, program.to_string_lossy().into_owned());
        agent.args = words.collect();
        Ok(AcpChoice {
            id: String::new(),
            agent,
        })
    }

    /// The command line it runs, as [`AcpChoice::command`] reads one, if it's the person's own.
    pub fn own_command(&self) -> Option<String> {
        if !self.id.is_empty() {
            return None;
        }
        let quoted = |word: &String| {
            if word.is_empty() || word.contains(char::is_whitespace) {
                format!("\"{word}\"")
            } else {
                word.clone()
            }
        };
        let words: Vec<String> = std::iter::once(&self.agent.command)
            .chain(&self.agent.args)
            .map(quoted)
            .collect();
        Some(words.join(" "))
    }
}

/// A command line's words, split at spaces outside quotes.
fn split_words(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("A quote isn't closed.".to_string());
    }
    if started {
        words.push(word);
    }
    Ok(words)
}

#[cfg(test)]
mod acp_choice_tests {
    use super::AcpChoice;

    #[test]
    fn a_command_line_of_your_own_is_read_and_written_back_the_same() {
        let choice = AcpChoice::command("gemini --acp \"--name=two words\"", None).unwrap();
        assert_eq!(choice.agent.command, "gemini");
        assert_eq!(choice.agent.label, "gemini");
        assert_eq!(choice.agent.args, ["--acp", "--name=two words"]);
        assert_eq!(
            choice.own_command().as_deref(),
            Some("gemini --acp \"--name=two words\"")
        );
    }

    #[test]
    fn a_path_starts_from_the_root_or_home_and_names_a_file() {
        assert_eq!(
            AcpChoice::command("bin/agent", None).unwrap_err(),
            "A path to an agent starts from / or ~."
        );
        assert!(
            AcpChoice::command("/no/such/agent", None)
                .unwrap_err()
                .starts_with("There's no file at")
        );
        assert_eq!(
            AcpChoice::command("  ", None).unwrap_err(),
            "No command was given."
        );
        assert_eq!(
            AcpChoice::command("\"gemini", None).unwrap_err(),
            "A quote isn't closed."
        );
    }

    #[test]
    fn one_from_the_registry_has_no_command_line_of_your_own() {
        let choice = AcpChoice::registered("codex-acp", crate::AcpAgent::new("Codex", "codex-acp"));
        assert_eq!(choice.own_command(), None);
    }
}
