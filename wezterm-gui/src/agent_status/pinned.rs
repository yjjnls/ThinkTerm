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
}

lazy_static::lazy_static! {
    static ref CACHE: Mutex<Vec<PinnedSession>> = Mutex::new(Vec::new());
    static ref STARTED: Mutex<bool> = Mutex::new(false);
}

/// The pinned conversations, newest snapshot first.
pub(crate) fn sessions() -> Vec<PinnedSession> {
    start();
    CACHE.lock().map(|cache| cache.clone()).unwrap_or_default()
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
    let pinned = &config.pinned_claude_sessions;
    if pinned.names.is_empty() {
        return Vec::new();
    }
    let host = pinned.host.as_deref().unwrap_or("").trim();
    let objects = if host.is_empty() {
        local_objects()
    } else {
        remote_objects(host)
    };

    let mut by_name = std::collections::HashMap::new();
    for text in objects {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(name) = value["name"].as_str() else {
            continue;
        };
        by_name.insert(
            name.to_string(),
            PinnedSession {
                name: name.to_string(),
                status: value["status"].as_str().unwrap_or_default().to_string(),
                updated_ms: value["updatedAt"].as_u64().unwrap_or(0),
                session_id: value["sessionId"].as_str().unwrap_or_default().to_string(),
                cwd: value["cwd"].as_str().unwrap_or_default().to_string(),
            },
        );
    }

    pinned
        .names
        .iter()
        .filter_map(|name| by_name.remove(name))
        .collect()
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
