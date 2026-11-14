//! A live check against a real provider: one tool call, then an answer, with the cost it reports.
//!
//! `OPENROUTER_API_KEY=… cargo run -p typecase-llm --example smoke -- openai/gpt-4o-mini`
//! `PROVIDER=fireworks FIREWORKS_API_KEY=… cargo run -p typecase-llm --example smoke -- accounts/fireworks/models/…`

use serde_json::json;
use typecase_llm::{Client, Limits, Message, Provider, Request, Tool, ToolCall};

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
    let request = Request::new(
        model,
        vec![Message::User(
            "Call read_file on README.md, then say in one sentence what it holds.".into(),
        )],
    )
    .tools(vec![read])
    .max_tokens(300);
    let mut tools = |call: &ToolCall| {
        println!("tool call: {} {}", call.name, call.arguments);
        "# Demo\nA tiny repository used to test tool calling.".to_string()
    };
    let outcome = client
        .run(request, &mut tools, &Limits::default().max_tool_calls(3))
        .expect("a run");
    println!("{:?}: {:?}", outcome.stop, outcome.answer);
    println!("{} tool calls, {:?}", outcome.tool_calls, outcome.usage);
}
