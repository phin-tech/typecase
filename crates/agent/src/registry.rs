//! The ACP registry (<https://agentclientprotocol.com/get-started/registry>): agents that speak ACP and how to run
//! each, as editors such as Zed and JetBrains' list them. [`Registry::fetch`] reads it, kept at most an hour
//! old; [`prepare`] makes one ready to run as an [`AcpAgent`], installing it into a folder of the app's if it must.
//!
//! An agent comes as an npm package, a binary for each platform, or a Python package:
//!
//! - **npm**: installed once into a folder of its own with `npm install <package>@<version> --save-exact`, as Zed does,
//!   and run with `node`, so it starts without npm and offline. A newer version is installed only when asked.
//! - **binary**: the one on the `PATH` if the person has it, as from Homebrew; otherwise its archive, downloaded,
//!   checked against its sha256, and unpacked into a folder for its version.
//! - **uvx**: run by `uvx`, which keeps its own copies.
//!
//! Each is slow the first time, so an app prepares an agent off the main thread, when it's chosen, and keeps the
//! [`AcpAgent`] it gives. It uses `curl`, `npm`, `unzip`, `tar` and `shasum`, as the person's shell has them.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::Value;

use crate::{AcpAgent, path};

/// Where the registry is published.
pub const URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
/// How old a copy of the registry can be and still be used rather than fetched again.
const FRESH: Duration = Duration::from_secs(60 * 60);

/// The agents the registry lists.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Registry {
    #[serde(default)]
    pub agents: Vec<Agent>,
}

/// An agent in the registry.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Agent {
    /// As `codex-acp` or `opencode`.
    pub id: String,
    /// As people know it: `Codex`.
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
    pub distribution: Distribution,
}

/// The ways an agent is shipped; at least one is given.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Distribution {
    #[serde(default)]
    pub binary: Option<HashMap<String, Binary>>,
    #[serde(default)]
    pub npx: Option<Package>,
    #[serde(default)]
    pub uvx: Option<Package>,
}

/// A binary for one platform: an archive, and the command in it once it's unpacked.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Binary {
    pub archive: String,
    /// The program in the archive, as `./opencode`.
    pub cmd: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// An npm or Python package, by name and version, as `@agentclientprotocol/codex-acp@2.5.0`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Package {
    pub package: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

impl Registry {
    /// The registry, from `cache` (a file of the app's, such as one in `~/Library/Caches`) if it's less than an hour
    /// old, or else fetched and kept there. Fetching that fails falls back on the copy kept, however old.
    pub fn fetch(cache: &Path) -> io::Result<Registry> {
        let fresh = fs::metadata(cache)
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| SystemTime::now().duration_since(at).unwrap_or_default() < FRESH);
        if !fresh {
            let fetched = cache.with_extension("fetching");
            if let Some(folder) = cache.parent() {
                fs::create_dir_all(folder)?;
            }
            let ok = run(Command::new("curl")
                .args(["-fsSL", "--max-time", "30", "-o"])
                .arg(&fetched)
                .arg(URL))
            .is_ok();
            // Only a copy that reads is kept.
            if ok && Registry::read(&fetched).is_ok() {
                fs::rename(&fetched, cache)?;
            } else {
                let _ = fs::remove_file(&fetched);
            }
        }
        Registry::read(cache)
    }

    /// The registry as `file` has it.
    pub fn read(file: &Path) -> io::Result<Registry> {
        let text = fs::read_to_string(file)?;
        Registry::parse(&text)
    }

    pub fn parse(text: &str) -> io::Result<Registry> {
        serde_json::from_str(text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// The agent with `id`.
    pub fn agent(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|agent| agent.id == id)
    }

    /// The agents that can run here: a binary for this platform, or a package.
    pub fn runnable(&self) -> impl Iterator<Item = &Agent> {
        self.agents.iter().filter(|agent| agent.how().is_some())
    }
}

/// How an agent is run here, as [`Agent::how`] chooses.
#[derive(Debug, Clone, PartialEq)]
pub enum How<'a> {
    Binary(&'a Binary),
    Npm(&'a Package),
    Uvx(&'a Package),
}

impl Agent {
    /// How it's run here: its binary for this platform, if there's one, or else its npm package, or its Python one.
    pub fn how(&self) -> Option<How<'_>> {
        let distribution = &self.distribution;
        if let Some(binary) = distribution
            .binary
            .as_ref()
            .and_then(|binaries| binaries.get(&platform()))
        {
            return Some(How::Binary(binary));
        }
        distribution
            .npx
            .as_ref()
            .map(How::Npm)
            .or_else(|| distribution.uvx.as_ref().map(How::Uvx))
    }
}

/// This platform as the registry names it: `darwin-aarch64`, `linux-x86_64`, `windows-x86_64`.
pub fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

/// Makes `agent` ready to run, installing it under `folder` (a folder of the app's, with one inside for each agent) if
/// it must, and says how to run it. `search` is the agent's `PATH`, from [`path::search_path`]. Slow the first time:
/// call it off the main thread.
pub fn prepare(agent: &Agent, folder: &Path, search: &str) -> io::Result<AcpAgent> {
    let home = folder.join(&agent.id);
    let mut prepared = match agent.how() {
        Some(How::Binary(binary)) => prepare_binary(agent, binary, &home, search)?,
        Some(How::Npm(package)) => prepare_npm(agent, package, &home, search)?,
        Some(How::Uvx(package)) => AcpAgent {
            label: agent.name.clone(),
            command: "uvx".to_string(),
            args: [package.package.clone()]
                .into_iter()
                .chain(package.args.clone())
                .collect(),
            env: package.env.clone(),
        },
        None => {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("{} has no build for {}", agent.name, platform()),
            ));
        }
    };
    quirks(&agent.id, &mut prepared);
    Ok(prepared)
}

/// What an agent needs that the registry doesn't say, as Zed found.
fn quirks(id: &str, agent: &mut AcpAgent) {
    // Claude's adapter would sign in with a stray API key in the environment over the person's subscription.
    if id == "claude-acp" {
        agent
            .env
            .insert("ANTHROPIC_API_KEY".to_string(), String::new());
    }
}

/// A binary agent: the one on the `PATH`, as from Homebrew, or else its archive's, unpacked into a folder for its
/// version, with older versions' removed.
fn prepare_binary(
    agent: &Agent,
    binary: &Binary,
    home: &Path,
    search: &str,
) -> io::Result<AcpAgent> {
    let cmd = safe_command(&binary.cmd)?;
    let ready = |command: PathBuf| AcpAgent {
        label: agent.name.clone(),
        command: command.to_string_lossy().into_owned(),
        args: binary.args.clone(),
        env: binary.env.clone(),
    };
    if let Some(name) = cmd.file_name().and_then(|name| name.to_str())
        && let Some(installed) = path::find(name, search)
    {
        return Ok(ready(installed));
    }
    let version = home.join(&agent.version);
    let program = version.join(&cmd);
    if program.is_file() {
        return Ok(ready(program));
    }
    let _lock = Lock::take(home)?;
    let archive = home.join(format!(
        "download-{}",
        binary.archive.rsplit('/').next().unwrap_or("archive")
    ));
    run(Command::new("curl")
        .args(["-fsSL", "--max-time", "600", "-o"])
        .arg(&archive)
        .arg(&binary.archive))?;
    if let Some(expected) = &binary.sha256 {
        let found = sha256(&archive, search)?;
        if !found.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&archive);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}'s download isn't the one the registry lists", agent.name),
            ));
        }
    }
    let _ = fs::remove_dir_all(&version);
    fs::create_dir_all(&version)?;
    unpack(&archive, &binary.archive, &version, &cmd)?;
    let _ = fs::remove_file(&archive);
    if !program.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{}'s download has no {}", agent.name, binary.cmd),
        ));
    }
    // The older versions it replaces.
    for entry in fs::read_dir(home)?.flatten() {
        let name = entry.file_name();
        if entry.path().is_dir() && name != agent.version.as_str() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(ready(program))
}

/// The command in an archive, which must be inside it: `./opencode`, never `../` anything or an absolute path.
fn safe_command(cmd: &str) -> io::Result<PathBuf> {
    let relative = cmd.strip_prefix("./").unwrap_or(cmd);
    let path = PathBuf::from(relative);
    let inside = !relative.is_empty()
        && path
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
    if inside {
        Ok(path)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the registry's command {cmd} isn't inside its archive"),
        ))
    }
}

/// Unpacks `archive`, downloaded from `url`, into `into`: a zip, a tarball, or else the program itself.
fn unpack(archive: &Path, url: &str, into: &Path, cmd: &Path) -> io::Result<()> {
    let url = url.to_ascii_lowercase();
    if url.ends_with(".zip") {
        run(Command::new("unzip")
            .arg("-q")
            .arg(archive)
            .arg("-d")
            .arg(into))
    } else if url.ends_with(".tar.gz") || url.ends_with(".tgz") {
        run(Command::new("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(into))
    } else if url.ends_with(".tar.bz2") {
        run(Command::new("tar")
            .arg("-xjf")
            .arg(archive)
            .arg("-C")
            .arg(into))
    } else {
        let program = into.join(cmd);
        if let Some(folder) = program.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::copy(archive, &program)?;
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
    }
}

/// An npm agent, installed into `home` at the registry's version, exactly, and run with `node`. A package left half
/// unpacked, as an install cut short leaves it, is installed again from nothing, which npm won't do by itself.
fn prepare_npm(
    agent: &Agent,
    package: &Package,
    home: &Path,
    search: &str,
) -> io::Result<AcpAgent> {
    let (name, version) = split_package(&package.package);
    let version = version.unwrap_or(&agent.version);
    let installed = home.join("node_modules").join(name);
    let _lock = Lock::take(home)?;
    let manifest = fs::read_to_string(installed.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let current = manifest
        .as_ref()
        .is_some_and(|manifest| manifest["version"] == version);
    if !current {
        if installed.exists() && manifest.is_none() {
            let _ = fs::remove_dir_all(home.join("node_modules"));
        }
        let own = home.join("package.json");
        if !own.exists() {
            fs::write(&own, "{ \"private\": true }\n")?;
        }
        run(Command::new("npm")
            .args([
                "install",
                "--save-exact",
                "--no-audit",
                "--no-fund",
                "--loglevel=error",
            ])
            .arg(format!("{name}@{version}"))
            .current_dir(home)
            .env("PATH", search))?;
    }
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(installed.join("package.json"))?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let bin = bin(&manifest, name).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{name} names no program to run"),
        )
    })?;
    Ok(AcpAgent {
        label: agent.name.clone(),
        command: "node".to_string(),
        args: [installed.join(bin).to_string_lossy().into_owned()]
            .into_iter()
            .chain(package.args.clone())
            .collect(),
        env: package.env.clone(),
    })
}

/// `@scope/name@1.2.3` as its name and version, which may not be given.
fn split_package(package: &str) -> (&str, Option<&str>) {
    // The scope's `@` is the first character; a version's is after it.
    match package[1..].rfind('@') {
        Some(at) => (&package[..at + 1], Some(&package[at + 2..])),
        None => (package, None),
    }
}

/// The program a package's manifest names in `bin`: the one, or the one named for the package.
fn bin<'a>(manifest: &'a Value, name: &str) -> Option<&'a str> {
    match &manifest["bin"] {
        Value::String(bin) => Some(bin),
        Value::Object(bins) => {
            let short = name.rsplit('/').next().unwrap_or(name);
            bins.get(short)
                .or_else(|| (bins.len() == 1).then(|| bins.values().next()).flatten())
                .and_then(Value::as_str)
        }
        _ => None,
    }
}

/// `file`'s sha256, in hex, by `shasum`.
fn sha256(file: &Path, search: &str) -> io::Result<String> {
    let output = Command::new("shasum")
        .args(["-a", "256"])
        .arg(file)
        .env("PATH", search)
        .stdin(Stdio::null())
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace()
        .next()
        .map(str::to_string)
        .ok_or_else(|| io::Error::other("shasum said nothing"))
}

/// Runs `command`, saying what it wrote on stderr if it fails.
fn run(command: &mut Command) -> io::Result<()> {
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(io::Error::other(if why.is_empty() {
            format!("{:?} failed", command.get_program())
        } else {
            why
        }))
    }
}

/// An agent's folder held while it's installed into, so two installs at once don't leave it half done: a file made
/// only if there's none, waited on for up to two minutes, and taken anyway if it's older than ten.
struct Lock(PathBuf);

impl Lock {
    fn take(home: &Path) -> io::Result<Lock> {
        fs::create_dir_all(home)?;
        let file = home.join(".installing");
        let started = SystemTime::now();
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file)
            {
                Ok(_) => return Ok(Lock(file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&file)
                        .and_then(|meta| meta.modified())
                        .is_ok_and(|at| {
                            SystemTime::now().duration_since(at).unwrap_or_default()
                                > Duration::from_secs(600)
                        });
                    if stale {
                        let _ = fs::remove_file(&file);
                        continue;
                    }
                    if SystemTime::now()
                        .duration_since(started)
                        .unwrap_or_default()
                        > Duration::from_secs(120)
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "another install of this agent is still going",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut down from the registry as published.
    const REGISTRY: &str = r#"{"version":"1.0.0","agents":[
{"id":"codex-acp","name":"Codex","version":"2.5.0","description":"ACP adapter for OpenAI's coding assistant","distribution":{"npx":{"package":"@agentclientprotocol/codex-acp@2.5.0"}}},
{"id":"opencode","name":"OpenCode","version":"2.2.6","description":"The open source coding agent","distribution":{"binary":{"darwin-aarch64":{"archive":"https://example.com/opencode-darwin-arm64.zip","cmd":"./opencode","args":["acp"],"sha256":"15491608"},"linux-x86_64":{"archive":"https://example.com/opencode-linux-x64.tar.gz","cmd":"./opencode","args":["acp"]}}}},
{"id":"python-one","name":"Py","version":"0.1.0","distribution":{"uvx":{"package":"py-acp@0.1.0","args":["--acp"]}}},
{"id":"elsewhere","name":"Elsewhere","version":"1","distribution":{"binary":{"plan9-mips":{"archive":"https://example.com/x","cmd":"./x"}}}}
],"extensions":[]}"#;

    #[test]
    fn the_registry_is_read_and_each_agent_run_as_it_can_be_here() {
        let registry = Registry::parse(REGISTRY).unwrap();
        assert_eq!(registry.agents.len(), 4);
        let codex = registry.agent("codex-acp").unwrap();
        assert!(
            matches!(codex.how(), Some(How::Npm(package)) if package.package.ends_with("@2.5.0"))
        );
        assert!(matches!(
            registry.agent("python-one").unwrap().how(),
            Some(How::Uvx(_))
        ));
        assert_eq!(
            registry.agent("elsewhere").unwrap().how(),
            None,
            "no build for here"
        );
        let runnable: Vec<&str> = registry.runnable().map(|agent| agent.id.as_str()).collect();
        assert!(runnable.contains(&"codex-acp") && !runnable.contains(&"elsewhere"));
        if platform() == "darwin-aarch64" {
            assert!(
                matches!(registry.agent("opencode").unwrap().how(), Some(How::Binary(binary)) if binary.args == ["acp"])
            );
        }
    }

    #[test]
    fn a_package_is_named_with_its_scope_and_version_apart() {
        assert_eq!(
            split_package("@agentclientprotocol/codex-acp@2.5.0"),
            ("@agentclientprotocol/codex-acp", Some("2.5.0"))
        );
        assert_eq!(split_package("pi-acp@0.0.34"), ("pi-acp", Some("0.0.34")));
        assert_eq!(split_package("@scope/name"), ("@scope/name", None));
    }

    #[test]
    fn a_packages_program_is_the_one_its_manifest_names() {
        let one = serde_json::json!({ "bin": { "codex-acp": "dist/index.js" } });
        assert_eq!(
            bin(&one, "@agentclientprotocol/codex-acp"),
            Some("dist/index.js")
        );
        let plain = serde_json::json!({ "bin": "cli.js" });
        assert_eq!(bin(&plain, "x"), Some("cli.js"));
        let several = serde_json::json!({ "bin": { "a": "a.js", "b": "b.js" } });
        assert_eq!(bin(&several, "c"), None, "which isn't said");
    }

    #[test]
    fn an_archives_command_must_be_inside_it() {
        assert_eq!(
            safe_command("./opencode").unwrap(),
            PathBuf::from("opencode")
        );
        assert_eq!(
            safe_command("./dist-package/cursor-agent").unwrap(),
            PathBuf::from("dist-package/cursor-agent")
        );
        for outside in ["../escape", "./a/../../b", "/usr/bin/env", "./"] {
            assert!(safe_command(outside).is_err(), "{outside}");
        }
    }

    #[test]
    fn a_binary_on_the_path_is_used_rather_than_downloaded() {
        let registry = Registry::parse(REGISTRY).unwrap();
        let mut agent = registry.agent("opencode").unwrap().clone();
        // Make it this platform's, pointing at a program the test puts on its own PATH.
        let binary = agent
            .distribution
            .binary
            .as_ref()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .clone();
        agent.distribution.binary = Some(HashMap::from([(platform(), binary)]));
        let folder = std::env::temp_dir().join(format!("typecase-registry-{}", std::process::id()));
        let bin = folder.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("opencode"), "").unwrap();
        let prepared = prepare(&agent, &folder.join("agents"), &bin.to_string_lossy()).unwrap();
        assert_eq!(prepared.command, bin.join("opencode").to_string_lossy());
        assert_eq!(prepared.args, ["acp"]);
        assert!(
            !folder.join("agents/opencode/2.2.6").exists(),
            "nothing downloaded"
        );
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn claudes_adapter_is_kept_from_a_stray_api_key() {
        let mut agent = AcpAgent {
            label: "Claude".into(),
            command: "node".into(),
            args: vec![],
            env: BTreeMap::new(),
        };
        quirks("claude-acp", &mut agent);
        assert_eq!(
            agent.env.get("ANTHROPIC_API_KEY").map(String::as_str),
            Some("")
        );
    }

    #[test]
    fn a_registry_kept_fresh_is_read_without_fetching() {
        let file = std::env::temp_dir().join(format!(
            "typecase-registry-cache-{}.json",
            std::process::id()
        ));
        fs::write(&file, REGISTRY).unwrap();
        assert_eq!(Registry::fetch(&file).unwrap().agents.len(), 4);
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn only_one_install_holds_an_agents_folder_at_once() {
        let home = std::env::temp_dir().join(format!("typecase-lock-{}", std::process::id()));
        let held = Lock::take(&home).unwrap();
        assert!(home.join(".installing").exists());
        drop(held);
        assert!(!home.join(".installing").exists());
        let _again = Lock::take(&home).unwrap();
        fs::remove_dir_all(&home).unwrap();
    }
}
