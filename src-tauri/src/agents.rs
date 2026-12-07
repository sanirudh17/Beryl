// SPDX-License-Identifier: AGPL-3.0-only
//! The coding agents Beryl works with (BUILD §6), and which of them are installed.
//!
//! Detection only looks for each agent's command on `PATH`: nothing is run, read or signed in to.
//! Each agent keeps its own login; Beryl never asks for an API key.

use std::path::{Path, PathBuf};

use serde::Serialize;
use specta::Type;

/// One supported agent, as Settings and the agent picker show it.
#[derive(Serialize, Type, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    /// The command Beryl starts it with.
    pub command: String,
    /// How the user signs in, in the agent's own tool.
    pub sign_in: String,
    /// Where the command was found, when it was.
    pub path: Option<String>,
}

const AGENTS: &[(&str, &str, &str, &str)] = &[
    ("claude", "Claude Code", "claude", "Your Claude login (claude, then /login)"),
    ("codex", "Codex", "codex", "Your ChatGPT login (codex login)"),
    ("opencode", "OpenCode", "opencode", "OpenCode's own provider logins"),
    ("pi", "Pi", "pi", "Pi's own login"),
    ("grok", "Grok Build", "grok", "Your SuperGrok or X Premium+ login"),
    ("antigravity", "Antigravity CLI", "agy", "Your Google login (agy acp --login)"),
];

/// The first file on `PATH` that runs as `command` (on Windows, with any of `PATHEXT`).
fn find_on_path(command: &str, path: &std::ffi::OsStr, exts: &[String]) -> Option<PathBuf> {
    std::env::split_paths(path).find_map(|dir| {
        exts.iter().map(|e| dir.join(format!("{command}{e}"))).find(|p| is_file(p))
    })
}

fn is_file(p: &Path) -> bool {
    p.metadata().is_ok_and(|m| m.is_file())
}

fn extensions() -> Vec<String> {
    if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        pathext.split(';').filter(|e| !e.is_empty()).map(|e| e.to_ascii_lowercase()).collect()
    } else {
        vec![String::new()]
    }
}

pub fn detect() -> Vec<AgentInfo> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let exts = extensions();
    AGENTS
        .iter()
        .map(|(id, name, command, sign_in)| AgentInfo {
            id: (*id).into(),
            name: (*name).into(),
            command: (*command).into(),
            sign_in: (*sign_in).into(),
            path: find_on_path(command, &path, &exts).map(|p| p.display().to_string()),
        })
        .collect()
}

/// The supported agents and which are installed on this computer.
#[tauri::command]
#[specta::specta]
pub async fn agents_detect() -> Vec<AgentInfo> {
    tauri::async_runtime::spawn_blocking(detect).await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_a_command_on_path() {
        let dir = std::env::temp_dir().join(format!("beryl-agents-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ext = if cfg!(windows) { ".cmd" } else { "" };
        std::fs::write(dir.join(format!("agy{ext}")), "").unwrap();
        let path = std::env::join_paths([dir.clone()]).unwrap();
        let exts = vec![ext.to_owned()];
        assert!(super::find_on_path("agy", &path, &exts).is_some());
        assert!(super::find_on_path("claude", &path, &exts).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_the_six_agents() {
        let names: Vec<_> = super::detect().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Claude Code", "Codex", "OpenCode", "Pi", "Grok Build", "Antigravity CLI"]);
    }
}
