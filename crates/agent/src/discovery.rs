//! The apps on this Mac finding each other's MCP servers, so one app's agent can be given another's tools. Each app
//! announces its own server as it starts, as a file of its own in a folder they share
//! (`~/Library/Application Support/tech.phin/mcp/<id>.json`), and reads the others'. Which of them the person has
//! let the agent use, or said never to, the app keeps as [`Decisions`] in its own settings, so one app allowing
//! another says nothing about the rest.
//!
//! An app is remembered by its id, not where it is, so one that's moved or updated is still reached: its server is
//! read again from its announcement each time an agent starts.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Server;

/// One app's MCP server, as it announces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Announced {
    /// Its name to the agent and in the folder: `corkboard`.
    pub id: String,
    /// What the person calls it: `Corkboard`.
    pub title: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    /// The name its program answers to as a command line, if it is one: `corkboard`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<String>,
    /// What it offers other apps to do, run as its command line with these arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
}

/// Something an app offers the others to do, such as Corkboard's New Issue: its program run with `args`, in which
/// `{url}` and `{text}` are replaced with what the asking app gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Action {
    /// `new-issue`.
    pub id: String,
    /// What it's called in a menu: `New Issue`.
    pub title: String,
    pub args: Vec<String>,
}

impl Action {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Action {
        Action {
            id: id.into(),
            title: title.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    /// Its arguments with `url` and `text` put in.
    pub fn arguments(&self, url: &str, text: &str) -> Vec<String> {
        self.args
            .iter()
            .map(|arg| arg.replace("{url}", url).replace("{text}", text))
            .collect()
    }
}

impl Announced {
    /// The app `title`, known as `id`, whose server is `server`. The server's name is taken to be `id`.
    pub fn new(id: impl Into<String>, title: impl Into<String>, server: &Server) -> Announced {
        Announced {
            id: id.into(),
            title: title.into(),
            command: server.command.clone(),
            args: server.args.clone(),
            env: server.env.clone(),
            cli: server.cli.clone(),
            actions: vec![],
        }
    }

    /// Answering to `name` as a command line.
    pub fn cli(mut self, name: impl Into<String>) -> Announced {
        self.cli = Some(name.into());
        self
    }

    /// Offering `actions` to the other apps.
    pub fn actions(mut self, actions: impl IntoIterator<Item = Action>) -> Announced {
        self.actions = actions.into_iter().collect();
        self
    }

    /// Its server, as an agent is given it.
    pub fn server(&self) -> Server {
        let mut server = Server::new(&self.id, &self.command).args(self.args.clone());
        server.cli.clone_from(&self.cli);
        self.env
            .iter()
            .fold(server, |server, (name, value)| server.env(name, value))
    }

    /// Whether it can still be run: an app that's been deleted leaves its announcement behind.
    fn runs(&self) -> bool {
        let command = Path::new(&self.command);
        !command.is_absolute() || command.is_file()
    }
}

/// What the person said about the apps an app found: the ones its agent may use, and the ones never to ask about
/// again. The app keeps it in its settings, as `[apps]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Decisions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declined: Vec<String>,
}

/// An answer to an app found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The agent may use its tools.
    Allow,
    /// Not this time: it's asked about again at the next launch.
    NotNow,
    /// Never ask again, and don't give the agent its tools.
    Never,
}

impl Decisions {
    pub fn is_empty(&self) -> bool {
        self.allowed.is_empty() && self.declined.is_empty()
    }

    /// Whether the person has said one way or the other about `id`.
    pub fn decided(&self, id: &str) -> bool {
        self.allowed
            .iter()
            .chain(&self.declined)
            .any(|kept| kept == id)
    }

    /// With `answer` about `id` kept. Not now changes nothing kept.
    pub fn answered(mut self, id: &str, answer: Answer) -> Decisions {
        if answer == Answer::NotNow {
            return self;
        }
        self.allowed.retain(|kept| kept != id);
        self.declined.retain(|kept| kept != id);
        match answer {
            Answer::Allow => self.allowed.push(id.to_string()),
            _ => self.declined.push(id.to_string()),
        }
        self
    }

    /// The servers of the apps allowed, of those `found`.
    pub fn servers(&self, found: &[Announced]) -> Vec<Server> {
        found
            .iter()
            .filter(|app| self.allowed.contains(&app.id))
            .map(Announced::server)
            .collect()
    }

    /// The apps `found` the person hasn't answered about yet.
    pub fn undecided<'a>(&self, found: &'a [Announced]) -> Vec<&'a Announced> {
        found.iter().filter(|app| !self.decided(&app.id)).collect()
    }
}

/// The folder the apps announce themselves in.
pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/tech.phin/mcp"))
}

/// Announces `app` in `folder`, written beside and moved over the last, so another app never reads half of it.
pub fn announce_in(folder: &Path, app: &Announced) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let file = folder.join(format!("{}.json", app.id));
    let writing = folder.join(format!(".{}.json.writing", app.id));
    let text = serde_json::to_string_pretty(app).map_err(io::Error::other)?;
    fs::write(&writing, text)?;
    fs::rename(writing, file)
}

/// Announces `app` in the shared [`folder`], as it starts.
pub fn announce(app: &Announced) -> io::Result<()> {
    let folder = folder().ok_or_else(|| io::Error::other("there's no home folder"))?;
    announce_in(&folder, app)
}

/// The apps announced in `folder` that still run, but `except` (the app asking), by title.
pub fn found_in(folder: &Path, except: &str) -> Vec<Announced> {
    let Ok(entries) = fs::read_dir(folder) else {
        return vec![];
    };
    let mut found: Vec<Announced> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter_map(|text| serde_json::from_str::<Announced>(&text).ok())
        .filter(|app| app.id != except && app.runs())
        .collect();
    found.sort_by(|a, b| a.title.cmp(&b.title));
    found
}

/// The other apps announced in the shared [`folder`], that still run.
pub fn found(except: &str) -> Vec<Announced> {
    folder().map_or_else(Vec::new, |folder| found_in(&folder, except))
}

#[cfg(test)]
mod tests {
    use super::{Announced, Answer, Decisions, announce_in, found_in};
    use crate::Server;

    fn scratch(name: &str) -> std::path::PathBuf {
        let folder =
            std::env::temp_dir().join(format!("typecase-discovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn each_app_finds_the_others_that_still_run_but_not_itself() {
        let folder = scratch("found");
        let shell = Server::new("x", "/bin/sh").args(["-c", "true"]);
        announce_in(&folder, &Announced::new("redpen", "Red Pen", &shell)).unwrap();
        announce_in(&folder, &Announced::new("corkboard", "Corkboard", &shell)).unwrap();
        announce_in(
            &folder,
            &Announced::new(
                "gone",
                "Gone",
                &Server::new("x", "/Applications/Gone.app/gone"),
            ),
        )
        .unwrap();
        let found = found_in(&folder, "redpen");
        assert_eq!(found.len(), 1, "not itself, nor one deleted");
        assert_eq!(found[0].title, "Corkboard");
        assert_eq!(
            found[0].server(),
            Server::new("corkboard", "/bin/sh").args(["-c", "true"])
        );
        // Announcing again replaces it, as after an update moves the app.
        announce_in(
            &folder,
            &Announced::new("corkboard", "Corkboard", &Server::new("x", "/bin/echo")),
        )
        .unwrap();
        assert_eq!(found_in(&folder, "redpen")[0].command, "/bin/echo");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn answers_are_kept_by_app_and_only_the_allowed_are_given_to_the_agent() {
        let shell = Server::new("x", "/bin/sh");
        let found = vec![
            Announced::new("corkboard", "Corkboard", &shell),
            Announced::new("microfiche", "Microfiche", &shell),
        ];
        let decisions = Decisions::default().answered("corkboard", Answer::NotNow);
        assert_eq!(
            decisions.undecided(&found).len(),
            2,
            "not now keeps nothing"
        );
        let decisions = decisions
            .answered("corkboard", Answer::Allow)
            .answered("microfiche", Answer::Never);
        assert!(decisions.undecided(&found).is_empty());
        let servers = decisions.servers(&found);
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].name, "corkboard");
        // Changing one's mind moves it.
        let decisions = decisions.answered("microfiche", Answer::Allow);
        assert_eq!(decisions.allowed, ["corkboard", "microfiche"]);
        assert!(decisions.declined.is_empty());
        let kept = serde_json::to_string(&decisions).unwrap();
        assert_eq!(serde_json::from_str::<Decisions>(&kept).unwrap(), decisions);
    }
}
