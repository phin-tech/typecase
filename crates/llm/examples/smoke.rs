//! A live check against a real provider: one tool call, then an answer, with the cost it reports.
//!
//! `OPENROUTER_API_KEY=… cargo run -p typecase-llm --example smoke -- openai/gpt-4o-mini`
//! Add `EFFORT=low|medium|high` to ask a reasoning model for that effort.
//! `PROVIDER=fireworks FIREWORKS_API_KEY=… cargo run -p typecase-llm --example smoke -- accounts/fireworks/models/…`

use serde_json::json;
use typecase_llm::{Client, Effort, Limits, Provider, Request, Tool, Toolbox};

fn main() {
    let model = std::env::args().nth(1).expect("a model id");
    let provider = if std::env::var("PROVIDER").as_deref() == Ok("fireworks") {
        Provider::fireworks(std::env::var("FIREWORKS_API_KEY").expect("FIREWORKS_API_KEY"))
    } else {
        Provider::openrouter(std::env::var("OPENROUTER_API_KEY").expect("OPENROUTER_API_KEY"))
    };
    let client = Client::new(provider).expect("a client");
    let read = Tool::new(
        "read_file",
        "Reads a file in the repository.",
        json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
    );
    let tools = Toolbox::new(vec![read], |name, arguments| {
        println!("tool call: {name} {arguments}");
        "# Demo\nA tiny repository used to test tool calling.".to_string()
    });
    let request = Request::new(
        model,
        std::env::var("PROMPT").unwrap_or_else(|_| {
            "Call read_file on README.md, then say in one sentence what it holds.".to_string()
        }),
    )
    .max_tokens(2000);
    let request = match std::env::var("EFFORT").as_deref() {
        Ok("low") => request.effort(Effort::Low),
        Ok("medium") => request.effort(Effort::Medium),
        Ok("high") => request.effort(Effort::High),
        _ => request,
    };
    let outcome = client
        .run(request, &tools, &Limits::default().max_tool_calls(3))
        .expect("a run");
    println!("{:?}: {}", outcome.stop, outcome.answer);
    println!("{} tool calls, {:?}", outcome.tool_calls, outcome.usage);
}
