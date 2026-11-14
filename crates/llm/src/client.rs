use std::{fmt, time::Duration};

use async_openai::{Client as OpenAi, config::OpenAIConfig};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use crate::message::{Reply, Request};

/// How a provider wants the reasoning effort asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// `reasoning_effort: "high"`, as OpenAI and Fireworks take it.
    OpenAi,
    /// `reasoning: {effort: "high"}`, as OpenRouter takes it.
    OpenRouter,
    /// The provider takes neither; effort is left out.
    Plain,
}

/// Where the model is, and the key to it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Provider {
    pub base_url: String,
    pub api_key: String,
    pub dialect: Dialect,
    pub timeout: Duration,
}

impl Provider {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>, dialect: Dialect) -> Self {
        Provider {
            base_url: base_url.into(),
            api_key: api_key.into(),
            dialect,
            timeout: Duration::from_secs(300),
        }
    }

    pub fn openai(api_key: impl Into<String>) -> Self {
        Provider::new("https://api.openai.com/v1", api_key, Dialect::OpenAi)
    }

    pub fn openrouter(api_key: impl Into<String>) -> Self {
        Provider::new("https://openrouter.ai/api/v1", api_key, Dialect::OpenRouter)
    }

    pub fn fireworks(api_key: impl Into<String>) -> Self {
        Provider::new(
            "https://api.fireworks.ai/inference/v1",
            api_key,
            Dialect::OpenAi,
        )
    }

    /// How long one call may take before it fails.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// Why a call failed.
#[derive(Debug)]
pub enum Error {
    /// The runtime couldn't start.
    Runtime(std::io::Error),
    /// The provider refused, or couldn't be reached; its words.
    Api(String),
    /// The call took longer than the provider's `timeout`.
    TimedOut,
    /// The answer wasn't a chat completion.
    Malformed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Runtime(error) => write!(f, "starting the runtime: {error}"),
            Error::Api(message) => write!(f, "the provider: {message}"),
            Error::TimedOut => write!(f, "the provider took too long"),
            Error::Malformed(body) => write!(f, "not a chat completion: {body}"),
        }
    }
}

impl std::error::Error for Error {}

/// One call to a model, whatever carries it; what the loop in `run` is tested against.
pub(crate) trait Chat {
    fn complete(&self, request: &Request) -> Result<Reply, Error>;
}

/// A provider and the runtime that talks to it. Shared between threads.
pub struct Client {
    http: OpenAi<OpenAIConfig>,
    runtime: Runtime,
    dialect: Dialect,
    timeout: Duration,
}

impl Client {
    pub fn new(provider: Provider) -> Result<Client, Error> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(Error::Runtime)?;
        let config = OpenAIConfig::new()
            .with_api_base(provider.base_url)
            .with_api_key(provider.api_key);
        Ok(Client {
            http: OpenAi::with_config(config),
            runtime,
            dialect: provider.dialect,
            timeout: provider.timeout,
        })
    }
}

/// The request as the provider reads it.
pub(crate) fn body(request: &Request, dialect: Dialect) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages.iter().map(crate::Message::to_json).collect::<Vec<_>>(),
    });
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    },
                })
            })
            .collect();
    }
    if let Some(max) = request.max_tokens {
        body["max_tokens"] = json!(max);
    }
    if let Some(effort) = request.effort {
        match dialect {
            Dialect::OpenAi => body["reasoning_effort"] = json!(effort.as_str()),
            Dialect::OpenRouter => body["reasoning"] = json!({"effort": effort.as_str()}),
            Dialect::Plain => {}
        }
    }
    body
}

impl Chat for Client {
    fn complete(&self, request: &Request) -> Result<Reply, Error> {
        let body = body(request, self.dialect);
        let answer: Value = self.runtime.block_on(async {
            tokio::time::timeout(self.timeout, self.http.chat().create_byot(body))
                .await
                .map_err(|_| Error::TimedOut)?
                .map_err(|error| Error::Api(error.to_string()))
        })?;
        Reply::from_json(&answer).ok_or_else(|| Error::Malformed(answer.to_string()))
    }
}
