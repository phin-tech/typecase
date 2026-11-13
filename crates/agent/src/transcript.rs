//! An agent's conversations, kept between runs: a file for each thing talked about, a line of JSON for each thing
//! said, so they can be read, searched or deleted by hand. The file also keeps the agent's session id, so the agent
//! picks up where it left off, as well as showing what was said.
//!
//! Lines are only ever added. A crash midway through one leaves half a line at the end, which reading skips, so
//! nothing before it is lost.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::AgentKind;

/// One line of a conversation's file. A version of Typecase that doesn't know a kind of line skips it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Entry {
    /// The agent's session from here on: a conversation that changes agent starts a new one.
    Session {
        agent: AgentKind,
        id: String,
    },
    You(String),
    Agent(String),
    Tool {
        name: String,
        input: String,
    },
    Failed(String),
    /// A task in one of the agent's answers ticked or unticked: the `answer`th answer, counting from 0, its `[ ]`
    /// at byte `at`. Lines are only added, so a tick is kept as one, not by writing the answer again.
    Ticked {
        answer: usize,
        at: usize,
        checked: bool,
    },
}

/// Sets the task's box at byte `at` of `text`, `[ ]` or `[x]`, to `checked`. False, with `text` left as it was, if
/// there's no box there.
pub fn tick(text: &mut String, at: usize, checked: bool) -> bool {
    match text.get(at..at + 3) {
        Some("[ ]" | "[x]" | "[X]") => {
            text.replace_range(at..at + 3, if checked { "[x]" } else { "[ ]" });
            true
        }
        _ => false,
    }
}

/// The agent's answers in `entries`, in order, with the ticks made in them since.
pub fn answers(entries: &[Entry]) -> Vec<String> {
    let mut answers: Vec<String> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Agent(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    for entry in entries {
        if let Entry::Ticked {
            answer,
            at,
            checked,
        } = entry
            && let Some(text) = answers.get_mut(*answer)
        {
            tick(text, *at, *checked);
        }
    }
    answers
}

/// The file in `folder` for the conversation about `topic`, or about nothing in particular. A topic with slashes,
/// such as `owner/repo#12` or `notes/plan.md`, is kept in folders the same way.
pub fn file(folder: &Path, topic: Option<&str>) -> PathBuf {
    let Some(topic) = topic else {
        return folder.join("none.jsonl");
    };
    // Whatever a name holds, the file stays inside `folder`.
    let mut path = folder.to_path_buf();
    let parts: Vec<&str> = topic.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        let safe: String = part
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "-_.#".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = if safe.trim_matches('.').is_empty() {
            "_".to_string()
        } else {
            safe
        };
        if index + 1 == parts.len() {
            path.push(format!("{safe}.jsonl"));
        } else {
            path.push(safe);
        }
    }
    path
}

/// What's kept in `path`, oldest first; nothing if there's no file yet.
pub fn read(path: &Path) -> io::Result<Vec<Entry>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(error),
    };
    Ok(text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect())
}

/// Where the messages queued in the conversation kept at `path` are kept, beside it: `owner/repo#12.queue.json`.
/// Unlike the conversation, the queue changes as messages are said or taken back, so it's a file of its own,
/// written whole.
pub fn queue_file(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{stem}.queue.json"))
}

/// The messages queued in the conversation kept at `path`, in order; none if there's no queue or it can't be read.
pub fn read_queue(path: &Path) -> Vec<String> {
    fs::read_to_string(queue_file(path))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Keeps `queued` as the queue of the conversation kept at `path`, or removes it when there's nothing queued. It's
/// written beside and then moved over the old one, so a crash midway never leaves half a queue.
pub fn write_queue(path: &Path, queued: &[String]) -> io::Result<()> {
    let file = queue_file(path);
    if queued.is_empty() {
        return match fs::remove_file(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let text = serde_json::to_string(queued).map_err(io::Error::other)?;
    let writing = file.with_extension("json.writing");
    fs::write(&writing, text)?;
    fs::rename(writing, file)
}

/// Adds `entries` to the end of `path`, making it and its folder if they're missing.
pub fn append(path: &Path, entries: &[Entry]) -> io::Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut text = String::new();
    for entry in entries {
        text.push_str(&serde_json::to_string(entry).map_err(io::Error::other)?);
        text.push('\n');
    }
    // One write, so a line is never split between two.
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Puts `path` aside, named for `now`, so the next message starts a new conversation and the old one is still there.
pub fn put_aside(path: &Path, now: SystemTime) -> io::Result<()> {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let seconds = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let aside = path.with_file_name(format!("{stem} {seconds}.jsonl"));
    match fs::rename(path, aside) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The agent's session, from the last line that says one.
pub fn session(entries: &[Entry]) -> Option<(AgentKind, String)> {
    entries.iter().rev().find_map(|entry| match entry {
        Entry::Session { agent, id } => Some((*agent, id.clone())),
        _ => None,
    })
}

/// What was said, for an agent that can't pick up its own session: the last of the conversation, as text.
pub fn recap(entries: &[Entry], most: usize) -> String {
    let said: Vec<String> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::You(text) => Some(format!("User: {text}")),
            Entry::Agent(text) => Some(format!("You: {text}")),
            _ => None,
        })
        .collect();
    said[said.len().saturating_sub(most)..].join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::{Entry, append, file, put_aside, read, recap, session};
    use crate::AgentKind;
    use std::path::Path;

    #[test]
    fn a_queue_is_kept_beside_its_conversation_and_gone_once_empty() {
        let folder = std::env::temp_dir().join(format!("typecase-queue-{}", std::process::id()));
        let path = super::file(&folder, Some("acme/api#12"));
        assert!(super::read_queue(&path).is_empty());
        super::write_queue(&path, &["One".into(), "Two".into()]).unwrap();
        assert_eq!(
            super::queue_file(&path),
            folder.join("acme/api#12.queue.json")
        );
        assert_eq!(super::read_queue(&path), ["One", "Two"]);
        super::write_queue(&path, &[]).unwrap();
        assert!(!super::queue_file(&path).exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn each_topic_has_a_file_in_folders_by_its_slashes_and_none_reaches_outside() {
        let folder = Path::new("/c");
        assert_eq!(
            file(folder, Some("acme/api#12")),
            Path::new("/c/acme/api#12.jsonl")
        );
        assert_eq!(file(folder, None), Path::new("/c/none.jsonl"));
        assert_eq!(
            file(folder, Some("../../etc#1")),
            Path::new("/c/_/_/etc#1.jsonl")
        );
    }

    #[test]
    fn a_conversation_is_kept_line_by_line_and_read_back_with_its_session() {
        let folder =
            std::env::temp_dir().join(format!("typecase-transcript-{}", std::process::id()));
        let path = file(&folder, Some("acme/api#12"));
        let said = [
            Entry::Session {
                agent: AgentKind::Claude,
                id: "s1".into(),
            },
            Entry::You("What does this change?".into()),
            Entry::Tool {
                name: "diff".into(),
                input: "acme/api#12".into(),
            },
            Entry::Agent("It moves the pool onto tokio.".into()),
        ];
        append(&path, &said[..2]).unwrap();
        append(&path, &said[2..]).unwrap();
        // Half a line, from a crash, is skipped.
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map(|mut file| std::io::Write::write_all(&mut file, b"{\"you\":\"half"))
            .unwrap()
            .unwrap();
        let read_back = read(&path).unwrap();
        assert_eq!(read_back, said);
        assert_eq!(session(&read_back), Some((AgentKind::Claude, "s1".into())));
        assert_eq!(
            recap(&read_back, 10),
            "User: What does this change?\n\nYou: It moves the pool onto tokio."
        );
        // Put aside, it's no longer read as the conversation, but it's still there.
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_793_955_600);
        put_aside(&path, then).unwrap();
        assert_eq!(read(&path).unwrap(), []);
        assert!(path.with_file_name("api#12 1793955600.jsonl").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_tick_sets_a_tasks_box_and_leaves_other_text_alone() {
        let mut text = "- [ ] Write tests\n- [x] Ship".to_string();
        assert!(super::tick(&mut text, 2, true));
        assert!(super::tick(&mut text, 20, false));
        assert_eq!(text, "- [x] Write tests\n- [ ] Ship");
        assert!(
            !super::tick(&mut text, 0, true),
            "there's no box at the list's dash"
        );
        assert!(
            !super::tick(&mut text, 100, true),
            "past the end is left alone"
        );
        assert_eq!(text, "- [x] Write tests\n- [ ] Ship");
    }

    #[test]
    fn answers_are_read_back_with_their_ticks_and_a_tick_is_kept_as_a_line() {
        let folder = std::env::temp_dir().join(format!("typecase-ticks-{}", std::process::id()));
        let path = file(&folder, Some("plan"));
        let entries = [
            Entry::You("What's left?".into()),
            Entry::Agent("Done.".into()),
            Entry::Agent("- [ ] One\n- [ ] Two".into()),
            Entry::Ticked {
                answer: 1,
                at: 12,
                checked: true,
            },
            // A tick of an answer that isn't there, or where there's no box, changes nothing.
            Entry::Ticked {
                answer: 5,
                at: 2,
                checked: true,
            },
            Entry::Ticked {
                answer: 0,
                at: 0,
                checked: true,
            },
        ];
        append(&path, &entries).unwrap();
        let read_back = read(&path).unwrap();
        assert_eq!(read_back, entries);
        assert_eq!(
            super::answers(&read_back),
            ["Done.", "- [ ] One\n- [x] Two"]
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
