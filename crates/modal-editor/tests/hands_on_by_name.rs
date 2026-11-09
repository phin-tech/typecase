//! The editor edits text and nothing more. Whatever it doesn't handle itself, a key or a `:`
//! command, reaches the host as a name, so the host's own ideas never need a place in here.
//! This test keeps those ideas out: a word the host means by one of them fails it.

use std::path::Path;

/// Words that belong to the apps that use it (Microfiche, Corkboard), not to editing text. A key that needs one goes in the
/// keymap as a name the host handles, as `gd` does with `link.follow`.
const HOST_WORDS: &[&str] = &[
    "microfiche",
    "fiche",
    "note",
    "notes",
    "commit",
    "branch",
    "git",
    "calendar",
    "agenda",
    "daily",
    "tag",
    "tags",
    "script",
    "linear",
    "issue",
    "issues",
];

/// Splits `text` into lowercase words, taking `snake_case` and `CamelCase` apart.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for c in text.chars() {
        let boundary = !c.is_alphabetic() || (c.is_uppercase() && previous_lower);
        if boundary && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if c.is_alphabetic() {
            word.extend(c.to_lowercase());
        }
        previous_lower = c.is_lowercase();
    }
    words.extend((!word.is_empty()).then_some(word));
    words
}

#[test]
fn the_editor_names_nothing_of_the_host() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&source).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // Tests may say anything, to show what a host does with what it's handed.
        if name.ends_with("tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
        for (number, line) in text.lines().enumerate() {
            for word in words(line) {
                if HOST_WORDS.contains(&word.as_str()) {
                    found.push(format!("{name}:{}: {word}", number + 1));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "hand these on by name instead: {found:#?}"
    );
}

#[test]
fn words_come_apart_at_case_and_punctuation() {
    assert_eq!(
        words("PromptForCommit git.new-branch"),
        ["prompt", "for", "commit", "git", "new", "branch"]
    );
}
