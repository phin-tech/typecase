use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rig_agent::{
    AgentBuilder,
    agent::{
        AgentHook, CompletionCallAction, CompletionCallEvent, DispatchAction, DispatchEvent,
        HookContext, OutcomeAction, OutcomeEvent,
    },
};
use rig_core::{
    DynModel,
    completion::{Effort as RigEffort, GenerationOptions, Reasoning},
    effect::EffectKind,
    message::ToolName,
    operation::Completion,
    providers::openrouter::extension::OpenRouterExt,
    tool::{DynamicTool, ToolOutput},
};
use serde_json::Value;

use crate::client::{Client, Error};

/// A function the model may call, its arguments described by a JSON Schema.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

impl Tool {
    pub fn new(name: impl Into<String>, description: impl Into<String>, parameters: Value) -> Tool {
        Tool {
            name: name.into(),
            description: description.into(),
            parameters,
        }
    }
}

/// What answers a tool call, given its name and the JSON text of its arguments.
type Answer = Arc<dyn Fn(&str, &str) -> String + Send + Sync>;

/// The tools a run offers and what answers them. The app's own, kept to what it allows: a call it doesn't want is
/// its to refuse in the text it returns. The answerer is shared, so it must be `Send + Sync`.
#[derive(Clone)]
pub struct Toolbox {
    tools: Vec<Tool>,
    answer: Answer,
}

impl Toolbox {
    /// `answer` is given a tool's name and the JSON text of its arguments, and returns what the model is told.
    pub fn new(
        tools: Vec<Tool>,
        answer: impl Fn(&str, &str) -> String + Send + Sync + 'static,
    ) -> Toolbox {
        Toolbox {
            tools,
            answer: Arc::new(answer),
        }
    }

    /// No tools: the model answers from the prompt alone.
    pub fn none() -> Toolbox {
        Toolbox::new(Vec::new(), |_, _| String::new())
    }
}

/// How hard a reasoning model is asked to think.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

/// One run: a prompt to a model, with the tools it may use.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Request {
    pub model: String,
    pub system: Option<String>,
    pub prompt: String,
    pub effort: Option<Effort>,
    pub max_tokens: Option<u64>,
}

impl Request {
    pub fn new(model: impl Into<String>, prompt: impl Into<String>) -> Request {
        Request {
            model: model.into(),
            system: None,
            prompt: prompt.into(),
            effort: None,
            max_tokens: None,
        }
    }

    pub fn system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    pub fn effort(mut self, effort: Effort) -> Self {
        self.effort = Some(effort);
        self
    }

    /// The most the model may write in one turn.
    pub fn max_tokens(mut self, max_tokens: u64) -> Self {
        self.max_tokens = Some(max_tokens);
        self
    }
}

/// What stops a run short.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Limits {
    /// Tool calls run in all; past it a call is skipped and the model is told to answer with what it has.
    pub max_tool_calls: usize,
    /// Model calls in all, the first included.
    pub max_turns: usize,
    /// Set from another thread to stop the run before its next model or tool call.
    pub cancel: Arc<AtomicBool>,
    /// How long the whole run may take.
    pub timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_tool_calls: 30,
            max_turns: 40,
            cancel: Arc::new(AtomicBool::new(false)),
            timeout: Duration::from_secs(900),
        }
    }
}

impl Limits {
    pub fn max_tool_calls(mut self, max: usize) -> Self {
        self.max_tool_calls = max;
        self
    }

    pub fn max_turns(mut self, max: usize) -> Self {
        self.max_turns = max;
        self
    }

    pub fn cancel(mut self, cancel: Arc<AtomicBool>) -> Self {
        self.cancel = cancel;
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// Why the run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The model answered in words.
    Answered,
    /// `max_tool_calls` was reached; the model was told to answer with what it had.
    CallsRanOut,
    /// `Limits::cancel` was set.
    Cancelled,
}

/// What a run used.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[non_exhaustive]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// In dollars, where the provider says (OpenRouter does); otherwise `None`.
    pub cost: Option<f64>,
}

/// What a run came to.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Outcome {
    /// The model's last words, empty if it said none.
    pub answer: String,
    pub stop: Stop,
    pub tool_calls: usize,
    pub usage: Usage,
}

/// What the hook counts for the run it was made for.
#[derive(Default)]
struct Tally {
    tool_calls: usize,
    skipped: usize,
    cost: Option<f64>,
}

struct Guard {
    max_tool_calls: usize,
    cancel: Arc<AtomicBool>,
    tally: Arc<Mutex<Tally>>,
}

impl Guard {
    fn tally(&self) -> std::sync::MutexGuard<'_, Tally> {
        self.tally
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl AgentHook for Guard {
    async fn on_completion_call(
        &self,
        _: &HookContext,
        _: CompletionCallEvent<'_>,
    ) -> CompletionCallAction {
        if self.cancel.load(Ordering::Relaxed) {
            return CompletionCallAction::stop("cancelled");
        }
        CompletionCallAction::continue_run()
    }

    async fn on_dispatch(&self, _: &HookContext, event: DispatchEvent<'_>) -> DispatchAction {
        if !matches!(event.kind, EffectKind::ToolCall { .. }) {
            return DispatchAction::proceed();
        }
        if self.cancel.load(Ordering::Relaxed) {
            return DispatchAction::stop("cancelled");
        }
        let mut tally = self.tally();
        if tally.tool_calls >= self.max_tool_calls {
            tally.skipped += 1;
            return DispatchAction::skip(
                "Not run: the tool-call limit is reached. Answer with what you have.",
            );
        }
        tally.tool_calls += 1;
        DispatchAction::proceed()
    }

    async fn on_outcome(&self, _: &HookContext, event: OutcomeEvent<'_>) -> OutcomeAction {
        if let Some(response) = event.completion()
            && let Some(cost) = response.extras_lossy::<OpenRouterExt>().cost
        {
            let mut tally = self.tally();
            tally.cost = Some(tally.cost.unwrap_or(0.0) + cost);
        }
        OutcomeAction::proceed()
    }
}

impl Client {
    /// Calls the model, answers its tool calls through `tools`, and goes on until it answers in words.
    pub fn run(
        &self,
        request: Request,
        tools: &Toolbox,
        limits: &Limits,
    ) -> Result<Outcome, Error> {
        let model = self.openai.chat(request.model.clone());
        drive(&self.runtime, model, request, tools, limits)
    }
}

/// The run itself, on any model; `Client::run` gives it a provider's and the tests a scripted one.
fn drive(
    runtime: &tokio::runtime::Runtime,
    model: impl Into<DynModel<Completion>>,
    request: Request,
    tools: &Toolbox,
    limits: &Limits,
) -> Result<Outcome, Error> {
    {
        let tally = Arc::new(Mutex::new(Tally::default()));
        let guard = Guard {
            max_tool_calls: limits.max_tool_calls,
            cancel: Arc::clone(&limits.cancel),
            tally: Arc::clone(&tally),
        };
        let mut options = GenerationOptions::default();
        options.reasoning = request.effort.map(|effort| {
            Reasoning::Effort(match effort {
                Effort::Low => RigEffort::Low,
                Effort::Medium => RigEffort::Medium,
                Effort::High => RigEffort::High,
            })
        });
        let mut builder = AgentBuilder::new(model)
            .options(options)
            .dynamic_tools(dynamic_tools(tools))
            .add_hook(guard);
        if let Some(system) = request.system {
            builder = builder.preamble(system);
        }
        if let Some(max) = request.max_tokens {
            builder = builder.max_tokens(max);
        }
        let agent = builder.build();
        let timeout = limits.timeout;
        let result = runtime.block_on(async {
            tokio::time::timeout(
                timeout,
                agent.prompt(request.prompt).max_turns(limits.max_turns),
            )
            .await
        });
        let cancelled = limits.cancel.load(Ordering::Relaxed);
        let tally = tally
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let response = match result {
            Ok(Ok(response)) => response,
            _ if cancelled => {
                return Ok(Outcome {
                    answer: String::new(),
                    stop: Stop::Cancelled,
                    tool_calls: tally.tool_calls,
                    usage: Usage {
                        cost: tally.cost,
                        ..Usage::default()
                    },
                });
            }
            Ok(Err(error)) => return Err(Error::Provider(error.to_string())),
            Err(_) => return Err(Error::Provider("the run took too long".to_string())),
        };
        let usage = response.usage();
        Ok(Outcome {
            answer: response.output(),
            stop: if tally.skipped > 0 {
                Stop::CallsRanOut
            } else {
                Stop::Answered
            },
            tool_calls: tally.tool_calls,
            usage: Usage {
                input_tokens: usage.input_tokens.unwrap_or(0),
                output_tokens: usage.output_tokens.unwrap_or(0),
                cost: tally.cost,
            },
        })
    }
}

fn dynamic_tools(tools: &Toolbox) -> Vec<DynamicTool> {
    tools
        .tools
        .iter()
        .filter_map(|tool| {
            let name = tool.name.clone();
            let answer = Arc::clone(&tools.answer);
            Some(DynamicTool::new(
                ToolName::new(tool.name.clone()).ok()?,
                tool.description.clone(),
                tool.parameters.clone(),
                move |arguments: Value| {
                    let name = name.clone();
                    let answer = Arc::clone(&answer);
                    Box::pin(async move {
                        let text = tokio::task::spawn_blocking(move || {
                            answer(&name, &arguments.to_string())
                        })
                        .await
                        .unwrap_or_else(|error| format!("the tool failed: {error}"));
                        Ok(ToolOutput::from(text))
                    })
                },
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use rig_core::test_utils::{MockCompletionModel, MockTurn};
    use serde_json::json;

    use super::*;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime")
    }

    fn read_tool() -> Tool {
        Tool::new(
            "read",
            "reads a file",
            json!({"type": "object", "properties": {"path": {"type": "string"}}}),
        )
    }

    fn call(id: &str) -> MockTurn {
        MockTurn::tool_call(id, "read", json!({"path": "a.rs"}))
    }

    /// A toolbox that records the arguments it was called with.
    fn recording() -> (Toolbox, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let tools = Toolbox::new(vec![read_tool()], move |name, arguments| {
            log.lock()
                .expect("the log")
                .push(format!("{name} {arguments}"));
            "file text".to_string()
        });
        (tools, seen)
    }

    #[test]
    fn a_tool_call_is_answered_and_the_model_goes_on() {
        let model = MockCompletionModel::from_turns([call("1"), MockTurn::text("done")]);
        let (tools, seen) = recording();
        let outcome = drive(
            &runtime(),
            model,
            Request::new("m", "review"),
            &tools,
            &Limits::default(),
        )
        .expect("a run");
        assert_eq!(outcome.answer, "done");
        assert_eq!(outcome.stop, Stop::Answered);
        assert_eq!(outcome.tool_calls, 1);
        assert_eq!(
            *seen.lock().expect("the log"),
            vec![r#"read {"path":"a.rs"}"#.to_string()]
        );
    }

    #[test]
    fn past_the_limit_a_call_is_skipped_and_the_model_answers_with_what_it_has() {
        let model =
            MockCompletionModel::from_turns([call("1"), call("2"), MockTurn::text("so far")]);
        let (tools, seen) = recording();
        let limits = Limits::default().max_tool_calls(1);
        let outcome = drive(
            &runtime(),
            model,
            Request::new("m", "review"),
            &tools,
            &limits,
        )
        .expect("a run");
        assert_eq!(outcome.stop, Stop::CallsRanOut);
        assert_eq!(outcome.answer, "so far");
        assert_eq!(outcome.tool_calls, 1);
        assert_eq!(seen.lock().expect("the log").len(), 1);
    }

    #[test]
    fn a_cancelled_run_calls_nothing() {
        let model = MockCompletionModel::from_turns([call("1"), MockTurn::text("done")]);
        let (tools, seen) = recording();
        let cancel = Arc::new(AtomicBool::new(true));
        let limits = Limits::default().cancel(cancel);
        let outcome = drive(
            &runtime(),
            model,
            Request::new("m", "review"),
            &tools,
            &limits,
        )
        .expect("a run");
        assert_eq!(outcome.stop, Stop::Cancelled);
        assert!(seen.lock().expect("the log").is_empty());
    }

    #[test]
    fn tokens_are_totalled_across_turns() {
        use rig_core::completion::Usage as Used;
        let model = MockCompletionModel::from_turns([
            call("1").with_usage(Used::new().input_tokens(10).output_tokens(2)),
            MockTurn::text("done").with_usage(Used::new().input_tokens(5).output_tokens(3)),
        ]);
        let (tools, _) = recording();
        let outcome = drive(
            &runtime(),
            model,
            Request::new("m", "review"),
            &tools,
            &Limits::default(),
        )
        .expect("a run");
        assert_eq!(
            (outcome.usage.input_tokens, outcome.usage.output_tokens),
            (15, 5)
        );
        assert_eq!(outcome.usage.cost, None);
    }
}
