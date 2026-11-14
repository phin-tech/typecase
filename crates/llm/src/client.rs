use std::fmt;

use rig_core::providers::openai::{self, OpenAIConfig};
use tokio::runtime::Runtime;

/// Where the model is, and the key to it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Provider {
    pub(crate) kind: Kind,
    pub(crate) api_key: String,
    pub(crate) base_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    OpenAi,
    OpenRouter,
}

impl Provider {
    pub fn openai(api_key: impl Into<String>) -> Self {
        Provider::new(Kind::OpenAi, api_key, None)
    }

    /// OpenRouter, which also reports what each call cost.
    pub fn openrouter(api_key: impl Into<String>) -> Self {
        Provider::new(Kind::OpenRouter, api_key, None)
    }

    pub fn fireworks(api_key: impl Into<String>) -> Self {
        Provider::compatible("https://api.fireworks.ai/inference/v1", api_key)
    }

    /// Any server that speaks OpenAI's chat API: a local one, or a provider with no preset.
    pub fn compatible(base_url: impl Into<String>, api_key: impl Into<String>) -> Self {
        Provider::new(Kind::OpenAi, api_key, Some(base_url.into()))
    }

    fn new(kind: Kind, api_key: impl Into<String>, base_url: Option<String>) -> Self {
        Provider {
            kind,
            api_key: api_key.into(),
            base_url,
        }
    }
}

/// Why a run failed.
#[derive(Debug)]
pub enum Error {
    /// The runtime couldn't start.
    Runtime(std::io::Error),
    /// The provider refused, couldn't be reached, or answered with something that wasn't a completion; its words.
    Provider(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Runtime(error) => write!(f, "starting the runtime: {error}"),
            Error::Provider(message) => write!(f, "the provider: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// A provider and the runtime that talks to it. Shared between threads.
pub struct Client {
    pub(crate) openai: openai::OpenAI,
    pub(crate) runtime: Runtime,
}

impl Client {
    pub fn new(provider: Provider) -> Result<Client, Error> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(Error::Runtime)?;
        let mut config = match provider.kind {
            Kind::OpenAi => OpenAIConfig::new(provider.api_key),
            Kind::OpenRouter => OpenAIConfig::with_key(&openai::wire::OPENROUTER, provider.api_key),
        };
        if let Some(base_url) = provider.base_url {
            config = config.with_base_url(base_url);
        }
        Ok(Client {
            openai: config.client(),
            runtime,
        })
    }
}
