use std::sync::atomic::{AtomicBool, Ordering};

use crate::{
    client::{Chat, Client, Error},
    message::{Message, Request, ToolCall, Usage},
};

/// What answers the model's tool calls. The app's own, kept to what it allows: a call it doesn't know is its to refuse
/// in the text it returns.
pub trait Tools {
    fn call(&mut self, call: &ToolCall) -> String;
}

impl<F: FnMut(&ToolCall) -> String> Tools for F {
    fn call(&mut self, call: &ToolCall) -> String {
        self(call)
    }
}

/// What stops a run short.
#[derive(Debug)]
#[non_exhaustive]
pub struct Limits<'a> {
    /// Tool calls answered in all; the run stops asking after this many.
    pub max_tool_calls: usize,
    /// Set from another thread to stop the run before its next call to the model.
    pub cancel: Option<&'a AtomicBool>,
}

impl Default for Limits<'_> {
    fn default() -> Self {
        Limits {
            max_tool_calls: 30,
            cancel: None,
        }
    }
}

impl<'a> Limits<'a> {
    pub fn max_tool_calls(mut self, max: usize) -> Self {
        self.max_tool_calls = max;
        self
    }

    pub fn cancel(mut self, cancel: &'a AtomicBool) -> Self {
        self.cancel = Some(cancel);
        self
    }
}

/// Why the run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The model answered in words.
    Answered,
    /// The model was still asking for tools at `max_tool_calls`; it was asked once more, with none, to answer.
    CallsRanOut,
    /// `Limits::cancel` was set.
    Cancelled,
}

/// What a run came to.
#[derive(Debug)]
#[non_exhaustive]
pub struct Outcome {
    /// The model's last words, if it said any.
    pub answer: Option<String>,
    pub stop: Stop,
    /// The conversation, ending with the answer.
    pub messages: Vec<Message>,
    pub tool_calls: usize,
    pub usage: Usage,
}

impl Client {
    /// Calls the model, answers its tool calls through `tools`, and goes on until it answers in words.
    pub fn run(
        &self,
        request: Request,
        tools: &mut dyn Tools,
        limits: &Limits<'_>,
    ) -> Result<Outcome, Error> {
        run(self, request, tools, limits)
    }
}

pub(crate) fn run(
    chat: &dyn Chat,
    mut request: Request,
    tools: &mut dyn Tools,
    limits: &Limits<'_>,
) -> Result<Outcome, Error> {
    let mut usage = Usage::default();
    let mut answered = 0;
    let cancelled = || limits.cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    loop {
        if cancelled() {
            return Ok(finish(request, None, Stop::Cancelled, answered, usage));
        }
        let reply = chat.complete(&request)?;
        usage.add(reply.usage);
        if reply.tool_calls.is_empty() {
            request.messages.push(Message::Assistant {
                content: reply.content.clone(),
                tool_calls: Vec::new(),
            });
            return Ok(finish(
                request,
                reply.content,
                Stop::Answered,
                answered,
                usage,
            ));
        }
        request.messages.push(Message::Assistant {
            content: reply.content,
            tool_calls: reply.tool_calls.clone(),
        });
        for call in &reply.tool_calls {
            let content = if answered >= limits.max_tool_calls {
                "Not run: the tool-call limit is reached. Answer with what you have.".to_string()
            } else {
                answered += 1;
                tools.call(call)
            };
            request.messages.push(Message::Tool {
                id: call.id.clone(),
                content,
            });
        }
        if answered >= limits.max_tool_calls {
            // One more turn with no tools offered, so the model has to put what it found into words.
            request.tools.clear();
            let last = chat.complete(&request)?;
            usage.add(last.usage);
            request.messages.push(Message::Assistant {
                content: last.content.clone(),
                tool_calls: Vec::new(),
            });
            return Ok(finish(
                request,
                last.content,
                Stop::CallsRanOut,
                answered,
                usage,
            ));
        }
    }
}

fn finish(
    request: Request,
    answer: Option<String>,
    stop: Stop,
    tool_calls: usize,
    usage: Usage,
) -> Outcome {
    Outcome {
        answer,
        stop,
        messages: request.messages,
        tool_calls,
        usage,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use serde_json::json;

    use super::*;
    use crate::message::{Reply, Tool};

    /// Answers with the replies it was given, in order, and keeps the requests it was sent.
    struct Script {
        replies: RefCell<Vec<Reply>>,
        seen: RefCell<Vec<usize>>,
    }

    impl Script {
        fn new(replies: Vec<Reply>) -> Script {
            Script {
                replies: RefCell::new(replies.into_iter().rev().collect()),
                seen: RefCell::new(Vec::new()),
            }
        }
    }

    impl Chat for Script {
        fn complete(&self, request: &Request) -> Result<Reply, Error> {
            self.seen.borrow_mut().push(request.tools.len());
            Ok(self.replies.borrow_mut().pop().expect("a reply left"))
        }
    }

    fn asks(id: &str) -> Reply {
        Reply::from_json(
            &json!({"choices": [{"finish_reason": "tool_calls", "message": {
            "content": null,
            "tool_calls": [{"id": id, "type": "function",
                "function": {"name": "read", "arguments": "{\"path\":\"a.rs\"}"}}],
        }}], "usage": {"prompt_tokens": 10, "completion_tokens": 2, "cost": 0.001}}),
        )
        .expect("a reply")
    }

    fn says(text: &str) -> Reply {
        Reply::from_json(&json!({"choices": [{"finish_reason": "stop",
            "message": {"content": text}}], "usage": {"prompt_tokens": 5, "completion_tokens": 3}}))
        .expect("a reply")
    }

    fn request() -> Request {
        Request::new("m", vec![Message::User("review".into())]).tools(vec![Tool::new(
            "read",
            "reads a file",
            json!({"type": "object"}),
        )])
    }

    #[test]
    fn a_tool_call_is_answered_and_the_model_goes_on() {
        let script = Script::new(vec![asks("1"), says("done")]);
        let mut seen = Vec::new();
        let mut tools = |call: &ToolCall| {
            seen.push(call.arguments.clone());
            "file text".to_string()
        };
        let outcome = run(&script, request(), &mut tools, &Limits::default()).expect("a run");
        assert_eq!(outcome.answer.as_deref(), Some("done"));
        assert_eq!(outcome.stop, Stop::Answered);
        assert_eq!(outcome.tool_calls, 1);
        assert_eq!(seen, vec!["{\"path\":\"a.rs\"}".to_string()]);
        assert_eq!(outcome.usage.prompt_tokens, 15);
        assert_eq!(outcome.usage.cost, Some(0.001));
        assert!(matches!(
            &outcome.messages[2],
            Message::Tool { id, content } if id == "1" && content == "file text"
        ));
    }

    #[test]
    fn at_the_limit_the_model_is_asked_once_more_with_no_tools() {
        let script = Script::new(vec![asks("1"), says("so far")]);
        let mut tools = |_: &ToolCall| "x".to_string();
        let limits = Limits::default().max_tool_calls(1);
        let outcome = run(&script, request(), &mut tools, &limits).expect("a run");
        assert_eq!(outcome.stop, Stop::CallsRanOut);
        assert_eq!(outcome.answer.as_deref(), Some("so far"));
        assert_eq!(outcome.tool_calls, 1);
        assert_eq!(*script.seen.borrow(), vec![1, 0]);
    }

    #[test]
    fn a_cancelled_run_never_calls_the_model() {
        let script = Script::new(Vec::new());
        let cancel = AtomicBool::new(true);
        let mut tools = |_: &ToolCall| String::new();
        let limits = Limits::default().cancel(&cancel);
        let outcome = run(&script, request(), &mut tools, &limits).expect("a run");
        assert_eq!(outcome.stop, Stop::Cancelled);
        assert!(script.seen.borrow().is_empty());
    }

    #[test]
    fn effort_is_asked_for_the_way_the_provider_takes_it() {
        use crate::{
            Effort,
            client::{Dialect, body},
        };
        let request = request().effort(Effort::High);
        assert_eq!(body(&request, Dialect::OpenAi)["reasoning_effort"], "high");
        assert_eq!(
            body(&request, Dialect::OpenRouter)["reasoning"]["effort"],
            "high"
        );
        assert!(body(&request, Dialect::Plain).get("reasoning").is_none());
    }
}
