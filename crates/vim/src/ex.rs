//! Commands typed after `:`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExCommand {
    /// `force` overwrites a file that changed on disk.
    Write {
        force: bool,
    },
    /// `force` discards unsaved changes.
    Quit {
        force: bool,
    },
    WriteQuit {
        force: bool,
    },
    GoToLine(usize),
    /// `e path`, which opens a file or folder.
    Edit(String),
    /// Anything else, for the host: the first word and the rest, trimmed. Hosts define their own
    /// commands this way, and say a name they don't know is unknown.
    Other {
        name: String,
        argument: String,
    },
}

pub fn parse(input: &str) -> ExCommand {
    let input = input.trim();
    let path = input
        .strip_prefix("e ")
        .or_else(|| input.strip_prefix("edit "));
    if let Some(path) = path {
        return ExCommand::Edit(path.trim().to_string());
    }
    match input {
        "w" => ExCommand::Write { force: false },
        "w!" => ExCommand::Write { force: true },
        "q" => ExCommand::Quit { force: false },
        "q!" => ExCommand::Quit { force: true },
        "wq" | "x" => ExCommand::WriteQuit { force: false },
        "wq!" | "x!" => ExCommand::WriteQuit { force: true },
        _ => input.parse().map_or_else(
            |_| {
                let (name, argument) = input.split_once(char::is_whitespace).unwrap_or((input, ""));
                ExCommand::Other {
                    name: name.to_string(),
                    argument: argument.trim().to_string(),
                }
            },
            ExCommand::GoToLine,
        ),
    }
}
