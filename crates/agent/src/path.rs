//! Finding the agents, and giving them the app's command. An app opened from the Finder gets only the system's
//! `PATH`, which has none of the places agents are installed, so the agent's is the one the login shell sets.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// The `PATH` an agent gets: `bin` first, for the app's command, then the one the login shell sets, then where agents
/// usually install themselves, for a shell that can't be asked. The shell is asked once a run.
pub fn search_path(bin: &Path) -> String {
    static SHELL: OnceLock<String> = OnceLock::new();
    let shell = SHELL.get_or_init(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        let found = Command::new(&shell)
            .args(["-l", "-c", "printenv PATH"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
            .filter(|path| !path.is_empty());
        let home = std::env::var("HOME").unwrap_or_default();
        let usual = [
            format!("{home}/.local/bin"),
            format!("{home}/.bun/bin"),
            "/opt/homebrew/bin".to_string(),
            "/usr/local/bin".to_string(),
            std::env::var("PATH").unwrap_or_default(),
        ]
        .join(":");
        match found {
            Some(path) => format!("{path}:{usual}"),
            None => usual,
        }
    });
    format!("{}:{shell}", bin.display())
}

/// `program` in one of `path`'s folders.
pub fn find(program: &str, path: &str) -> Option<PathBuf> {
    path.split(':')
        .map(|folder| Path::new(folder).join(program))
        .find(|candidate| candidate.is_file())
}

/// Whether `program`, Pi or Pi in Go, has MCP built in, as an `mcp <command>` line in its help says: older ones have
/// only their shell. Asked once a run for each program, with the agent's `PATH`, which a Node program needs for `node`.
pub fn has_builtin_mcp(program: &Path, path: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static ASKED: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    let asked = ASKED.get_or_init(Default::default);
    if let Some(known) = asked
        .lock()
        .ok()
        .and_then(|asked| asked.get(program).copied())
    {
        return known;
    }
    let has = Command::new(program)
        .arg("--help")
        .env("PATH", path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(" mcp <command>"));
    if let Ok(mut asked) = asked.lock() {
        asked.insert(program.to_path_buf(), has);
    }
    has
}

/// The models Pi or Pi in Go lists (`--list-models`), as `provider/model`, for choosing one. Asked once a run for each
/// program; none if it lists none, or can't.
pub fn models(program: &Path, path: &str) -> Vec<String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static LISTED: OnceLock<Mutex<HashMap<PathBuf, Vec<String>>>> = OnceLock::new();
    let listed = LISTED.get_or_init(Default::default);
    if let Some(known) = listed
        .lock()
        .ok()
        .and_then(|listed| listed.get(program).cloned())
    {
        return known;
    }
    let models = Command::new(program)
        .arg("--list-models")
        .env("PATH", path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| crate::settings::parse_models(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default();
    if let Ok(mut listed) = listed.lock() {
        listed.insert(program.to_path_buf(), models.clone());
    }
    models
}

/// Puts `name` in `folder/bin`, a link to `binary`, so the agent's shell runs the app by that name. Made again if
/// the app has moved.
pub fn link_command(folder: &Path, name: &str, binary: &Path) -> io::Result<()> {
    let bin = folder.join("bin");
    std::fs::create_dir_all(&bin)?;
    let link = bin.join(name);
    if std::fs::read_link(&link).ok().as_deref() != Some(binary) {
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(binary, &link)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{find, link_command};

    #[test]
    fn the_apps_command_is_a_link_to_it_made_again_if_the_app_moves() {
        let folder = std::env::temp_dir().join(format!("typecase-agent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        link_command(
            &folder,
            "redpen",
            "/Applications/Red Pen.app/Contents/MacOS/redpen".as_ref(),
        )
        .unwrap();
        let here = std::env::current_exe().unwrap();
        link_command(&folder, "redpen", &here).unwrap();
        assert_eq!(std::fs::read_link(folder.join("bin/redpen")).unwrap(), here);
        let path = format!("/nowhere:{}", folder.join("bin").display());
        assert_eq!(find("redpen", &path), Some(folder.join("bin/redpen")));
        assert_eq!(find("absent", &path), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
