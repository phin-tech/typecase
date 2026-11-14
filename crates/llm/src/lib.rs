//! Talking to a model over an OpenAI-style chat API (OpenAI, OpenRouter, Fireworks, a local server), with tools, from
//! an app that has no async of its own.
//!
//! `Client::new(Provider::openrouter(key))` then `client.run(request, &mut tools, &limits)`: the call goes to the
//! model, any tool it asks for is answered by `tools`, and the loop goes on until the model answers in words, the
//! calls run out, or `Limits::cancel` is set. [`Client`] is `Sync`: fan-out is one thread per reviewer, calling `run`
//! on the same client.
//!
//! The HTTP, auth and TLS are `async-openai`'s, in its pass-through (`byot`) calls, so a field a provider adds, such
//! as OpenRouter's `usage.cost`, is read from the JSON, not lost to a typed struct. The runtime it needs lives in
//! [`Client`]; no tokio type is in this crate's API.

mod client;
mod message;
mod run;

pub use client::{Client, Dialect, Error, Provider};
pub use message::{Effort, Message, Reply, Request, Tool, ToolCall, Usage};
pub use run::{Limits, Outcome, Stop, Tools};
