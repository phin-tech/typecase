//! Talking to a model over an OpenAI-style chat API (OpenAI, OpenRouter, Fireworks, a local server), with tools, from
//! an app that has no async of its own.
//!
//! `Client::new(Provider::openrouter(key))?.run(request, tools, &limits)`: the model is called, any tool it asks for
//! is answered by `tools`, and the loop goes on until it answers in words, the tool calls run out, or
//! `Limits::cancel` is set. [`Client`] is `Sync`: fan-out is one thread per reviewer, calling `run` on the same one.
//!
//! The providers, the loop and its hooks are `rig-agent`'s. This crate keeps its runtime inside [`Client`] and its
//! types out of the API, so an app takes neither tokio nor rig.

mod client;
mod run;

pub use client::{Client, Error, Provider};
pub use run::{Effort, Limits, Outcome, Request, Stop, Tool, Toolbox, Usage};
