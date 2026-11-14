//! A trial of the fan-out review: several reviewers, each its own model and lens, read one change with read-only tools
//! and answer with findings as JSON. No merging or posting; it prints what each said and what each cost.
//!
//! The reviewer prompt is adapted from AgentRun's `REVIEWER.md` (Apache-2.0), kept in Red Pen's docs.
//!
//! `OPENROUTER_API_KEY=… cargo run -p typecase-llm --example review -- <repo> <base> <head> <model>@<lens>…`
//! lenses: `general`, `concurrency`, `contracts`, `tests`, `security`, `removed`. `<base>` is the merge-base; the change is `git diff <base> <head>` in `<repo>`.

use std::{path::PathBuf, process::Command, thread};

use serde_json::{Value, json};
use typecase_llm::{Client, Effort, Limits, Provider, Request, Tool, Toolbox};

const SYSTEM: &str = include_str!("review_prompt.md");

fn lens(name: &str) -> &'static str {
    match name {
        "concurrency" => {
            "Your lens: concurrency and state. Two callers at once, a second call, a cancel, a step that fails halfway, shared or global state, lifetimes and ordering. Name the interleaving or order of events that breaks it."
        }
        "contracts" => {
            "Your lens: contracts and callers. What other code, other files, docs, clients or proxies depend on what changed. Find the other side of every promise (a returned shape, a header, an error, a text another file parses) and read it."
        }
        "tests" => {
            "Your lens: the tests and docs. Would the new or changed tests fail if the behavior broke? Does one still assert the old behavior? Does a doc line promise something the code doesn't do?"
        }
        "security" => {
            "Your lens: security and trust. Input that crosses a trust boundary, identity or permission taken from the wrong place, secrets, injection, unsafe memory or resource handling, and what an attacker or a malformed input does."
        }
        "removed" => {
            "Your lens: removed and changed behavior. What the code used to do that it no longer does, callers that relied on it, and anything deleted or renamed that something else still uses."
        }
        _ => "Your lens: whatever you judge most likely to be wrong.",
    }
}

struct Repo(PathBuf);

impl Repo {
    /// Runs git or grep with arguments, never a shell, and keeps what it prints to a size a model can read.
    fn run(&self, program: &str, args: &[&str]) -> String {
        let output = Command::new(program)
            .args(args)
            .current_dir(&self.0)
            .output();
        let text = match output {
            Ok(out) => format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            Err(error) => return format!("could not run: {error}"),
        };
        let lines: Vec<&str> = text.lines().take(300).collect();
        let mut out = lines.join("\n");
        out.truncate(14_000);
        out
    }

    /// A path inside the repository that isn't a secret.
    fn safe(path: &str) -> bool {
        let p = std::path::Path::new(path);
        !p.is_absolute()
            && !path.contains("..")
            && !path.contains(".git/")
            && ![".env", ".pem", ".key", "id_rsa", ".netrc", ".npmrc"]
                .iter()
                .any(|s| path.contains(s))
    }

    fn answer(&self, base: &str, head: &str, name: &str, arguments: &str) -> String {
        let args: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let number =
            |key: &str, default: i64| args.get(key).and_then(Value::as_i64).unwrap_or(default);
        let path = text("path");
        if !path.is_empty() && !Repo::safe(&path) {
            return "refused: that path is not readable".to_string();
        }
        match name {
            "diff" => {
                // `base` is the merge-base, so this is the change.
                if path.is_empty() {
                    self.run("git", &["diff", "-U8", base, head])
                } else {
                    self.run("git", &["diff", "-U8", base, head, "--", &path])
                }
            }
            "read_file" => {
                let (start, end) = (number("start", 1).max(1), number("end", 200));
                let content = self.run("git", &["show", &format!("{head}:{path}")]);
                content
                    .lines()
                    .enumerate()
                    .filter(|(i, _)| (*i as i64 + 1) >= start && (*i as i64 + 1) <= end)
                    .map(|(i, l)| format!("{:>5}  {l}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            "grep" => {
                let pattern = text("pattern");
                if path.is_empty() {
                    self.run("git", &["grep", "-n", "-e", &pattern, head])
                } else {
                    self.run("git", &["grep", "-n", "-e", &pattern, head, "--", &path])
                }
            }
            "list_files" => self.run("git", &["ls-tree", "-r", "--name-only", head, "--", &path]),
            other => format!("no such tool: {other}"),
        }
    }
}

fn tools() -> Vec<Tool> {
    let object = |props: Value, required: &[&str]| json!({"type": "object", "properties": props, "required": required});
    vec![
        Tool::new(
            "diff",
            "The change: git diff of base...head, with 8 lines of context. Give a path for one file.",
            object(json!({"path": {"type": "string"}}), &[]),
        ),
        Tool::new(
            "read_file",
            "Lines of a file at the change's head, numbered. Default lines 1-200.",
            object(
                json!({"path": {"type": "string"}, "start": {"type": "integer"}, "end": {"type": "integer"}}),
                &["path"],
            ),
        ),
        Tool::new(
            "grep",
            "Search the repository at the change's head for a regex; prints path:line:text. Give a path to narrow.",
            object(
                json!({"pattern": {"type": "string"}, "path": {"type": "string"}}),
                &["pattern"],
            ),
        ),
        Tool::new(
            "list_files",
            "List files under a path prefix at the change's head.",
            object(json!({"path": {"type": "string"}}), &["path"]),
        ),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [repo, base, head, reviewers @ ..] = args.as_slice() else {
        panic!("usage: review <repo> <base> <head> <model>@<lens>…");
    };
    let client = Client::new(Provider::openrouter(
        std::env::var("OPENROUTER_API_KEY").expect("OPENROUTER_API_KEY"),
    ))
    .expect("a client");
    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = reviewers
            .iter()
            .map(|spec| {
                let (client, repo, base, head) =
                    (&client, PathBuf::from(repo), base.clone(), head.clone());
                scope.spawn(move || {
                    let (model, lens_name) = spec.split_once('@').unwrap_or((spec, "general"));
                    let repo = std::sync::Arc::new(Repo(repo));
                    let toolbox = {
                        let (repo, base, head) = (repo, base.clone(), head.clone());
                        Toolbox::new(tools(), move |name, arguments| {
                            repo.answer(&base, &head, name, arguments)
                        })
                    };
                    let request = Request::new(
                        model,
                        format!("Review the change {base}...{head}. {}", lens(lens_name)),
                    )
                    .system(SYSTEM)
                    .effort(Effort::Medium)
                    .max_tokens(6000);
                    let started = std::time::Instant::now();
                    let outcome =
                        client.run(request, &toolbox, &Limits::default().max_tool_calls(25));
                    (spec.clone(), started.elapsed(), outcome)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a reviewer"))
            .collect()
    });
    for (spec, took, outcome) in results {
        println!("\n===== {spec}  ({:.0}s)", took.as_secs_f32());
        match outcome {
            Ok(o) => println!(
                "{:?}, {} tool calls, {:?}\n{}",
                o.stop, o.tool_calls, o.usage, o.answer
            ),
            Err(error) => println!("failed: {error}"),
        }
    }
}
