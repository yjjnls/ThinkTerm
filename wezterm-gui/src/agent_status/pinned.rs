//! Claude conversations the agents panel keeps in view even when no pane
//! shows them.
//!
//! The list comes from `pinned_claude_sessions` in the configuration: a host
//! (`ssh` name; empty for this device) and the names the sessions carry in
//! `~/.claude/sessions/<pid>.json`. A small thread refreshes them every few
//! seconds; the panel reads the last snapshot.

use std::sync::Mutex;
use std::time::Duration;

/// One pinned conversation, as its session file describes it.
#[derive(Clone, Debug)]
pub(crate) struct PinnedSession {
    pub name: String,
    /// `idle`, `working`, `blocked`, as Claude writes it.
    pub status: String,
    /// Milliseconds since the epoch, from the session's `updatedAt`.
    pub updated_ms: u64,
    pub session_id: String,
    pub cwd: String,
    /// The conversation's own task list, as its host keeps it.
    pub tasks: Vec<thinkterm_proto::agent::AgentTask>,
}

lazy_static::lazy_static! {
    static ref CACHE: Mutex<Vec<PinnedSession>> = Mutex::new(Vec::new());
    static ref ALL: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    static ref STARTED: Mutex<bool> = Mutex::new(false);
}

/// The pinned conversations, newest snapshot first.
pub(crate) fn sessions() -> Vec<PinnedSession> {
    start();
    CACHE.lock().map(|cache| cache.clone()).unwrap_or_default()
}

/// Every conversation on the pinned host, as (name, status): what the
/// panel's picker offers.
pub(crate) fn all_sessions() -> Vec<(String, String)> {
    start();
    ALL.lock().map(|all| all.clone()).unwrap_or_default()
}

/// Add or remove a conversation from the pinned list, persisted beside the
/// other runtime state. Takes effect on the next poll.
pub(crate) fn toggle(name: &str) {
    let mut names = names();
    if let Some(index) = names.iter().position(|n| n == name) {
        names.remove(index);
    } else {
        names.push(name.to_string());
    }
    save(&names);
    // Clear the panel snapshot so the row appears without waiting a tick.
    crate::agent_status::invalidate_agent_pane_cache();
    let fetched = fetch();
    if let Ok(mut cache) = CACHE.lock() {
        *cache = fetched;
    }
}

fn store_path() -> Option<std::path::PathBuf> {
    let home = std::env::home_dir()?;
    Some(
        home.join(".local")
            .join("share")
            .join("thinkterm")
            .join("pinned_claude.json"),
    )
}

/// The pinned names: the panel's own file when it exists, else the
/// configuration's list.
pub(crate) fn names() -> Vec<String> {
    if let Some(path) = store_path() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(items) = value["names"].as_array() {
                    return items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect();
                }
            }
        }
    }
    config::configuration().pinned_claude_sessions.names.clone()
}

fn save(names: &[String]) {
    let Some(path) = store_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let host = config::configuration()
        .pinned_claude_sessions
        .host
        .clone()
        .unwrap_or_default();
    let value = serde_json::json!({ "host": host, "names": names });
    if let Ok(text) = serde_json::to_string_pretty(&value) {
        let _ = std::fs::write(path, text);
    }
}

fn start() {
    let mut started = match STARTED.lock() {
        Ok(started) => started,
        Err(_) => return,
    };
    if *started {
        return;
    }
    *started = true;
    std::thread::Builder::new()
        .name("pinned-claude".into())
        .spawn(|| loop {
            let fetched = fetch();
            if let Ok(mut cache) = CACHE.lock() {
                *cache = fetched;
            }
            std::thread::sleep(Duration::from_secs(3));
        })
        .ok();
}

fn fetch() -> Vec<PinnedSession> {
    let config = config::configuration();
    let pinned_names = names();
    let host = config
        .pinned_claude_sessions
        .host
        .as_deref()
        .unwrap_or("")
        .trim();
    if pinned_names.is_empty() && host.is_empty() {
        return Vec::new();
    }
    let objects = if host.is_empty() {
        local_objects()
    } else {
        remote_objects(host)
    };

    let mut all: Vec<(String, String)> = Vec::new();
    let mut by_name = std::collections::HashMap::new();
    for text in objects {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(name) = value["name"].as_str() else {
            continue;
        };
        // Shell panes keep session files too; the picker is about Claude.
        if value["kind"].as_str() == Some("shell") {
            continue;
        }
        all.push((
            name.to_string(),
            value["status"].as_str().unwrap_or_default().to_string(),
        ));
        by_name.insert(
            name.to_string(),
            PinnedSession {
                name: name.to_string(),
                status: value["status"].as_str().unwrap_or_default().to_string(),
                updated_ms: value["updatedAt"].as_u64().unwrap_or(0),
                session_id: value["sessionId"].as_str().unwrap_or_default().to_string(),
                cwd: value["cwd"].as_str().unwrap_or_default().to_string(),
                tasks: Vec::new(),
            },
        );
    }

    if let Ok(mut cache) = ALL.lock() {
        *cache = all;
    }
    let mut kept: Vec<PinnedSession> = pinned_names
        .iter()
        .filter_map(|name| by_name.remove(name))
        .collect();
    if !kept.is_empty() {
        let ids: Vec<String> = kept.iter().map(|s| s.session_id.clone()).collect();
        let mut tasks = tasks_for(host, &ids);
        for session in kept.iter_mut() {
            session.tasks = tasks.remove(&session.session_id).unwrap_or_default();
        }
    }
    kept
}

fn local_objects() -> Vec<String> {
    let Some(home) = std::env::home_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(home.join(".claude").join("sessions")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .collect()
}

fn remote_objects(host: &str) -> Vec<String> {
    let script = "for f in \"$HOME\"/.claude/sessions/*.json; do cat \"$f\"; echo; done";
    let output = std::process::Command::new("ssh")
        // ssh joins its trailing arguments into one remote command line:
        // hand it the script alone and let the remote shell read it.
        .args([
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=6",
            host,
            script,
        ])
        .output();
    match output {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}


/// The task lists of the named sessions, by session id.
fn tasks_for(
    host: &str,
    ids: &[String],
) -> std::collections::HashMap<String, Vec<thinkterm_proto::agent::AgentTask>> {
    use thinkterm_proto::agent::AgentTask;
    let mut result = std::collections::HashMap::new();
    if ids.is_empty() {
        return result;
    }
    let script = format!(
        "for d in {}; do echo \"D $d\"; for f in \"$HOME\"/.claude/tasks/$d/*.json; do cat \"$f\" 2>/dev/null; echo; done; done",
        ids.iter()
            .map(|id| format!("{}", id))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let output = if host.is_empty() {
        std::process::Command::new("sh").arg("-c").arg(&script).output()
    } else {
        std::process::Command::new("ssh")
            .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", host, &script])
            .output()
    };
    let Ok(output) = output else {
        return result;
    };
    if !output.status.success() {
        return result;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut current = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(id) = line.strip_prefix("D ") {
            current = id.to_string();
            continue;
        }
        if line.is_empty() || current.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        result.entry(current.clone()).or_insert_with(Vec::new).push(AgentTask {
            subject: value["subject"].as_str().unwrap_or_default().to_string(),
            status: value["status"].as_str().unwrap_or_default().to_string(),
        });
    }
    result
}
