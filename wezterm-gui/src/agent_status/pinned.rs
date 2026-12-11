//! Claude conversations the agents panel keeps in view even when no pane
//! shows them.
//!
//! The catalogue comes from the host's own files: `~/.claude/projects/*/*.jsonl`
//! (title and session id) plus `~/.claude/sessions/*.json` (the live status of a
//! running conversation). Pins are stored by session id in
//! `~/.local/share/thinkterm/pinned_claude.json`; a small thread refreshes the
//! list every few seconds and the panel reads the last snapshot.

use std::sync::Mutex;
use std::time::Duration;

/// One conversation the panel can show.
#[derive(Clone, Debug)]
pub(crate) struct CatalogEntry {
    pub id: String,
    pub name: String,
    /// `idle`, `working`, `blocked` for a running conversation; empty for one
    /// that has ended.
    pub status: String,
    pub cwd: String,
    /// Milliseconds since the epoch.
    pub updated_ms: u64,
    pub tasks: usize,
    /// What the conversation says it is doing right now.
    pub detail: String,
}

/// One pinned conversation with its task list loaded.
#[derive(Clone, Debug)]
pub(crate) struct PinnedSession {
    pub name: String,
    pub status: String,
    pub updated_ms: u64,
    pub session_id: String,
    pub cwd: String,
    pub tasks: Vec<thinkterm_proto::agent::AgentTask>,
    /// What the conversation says it is doing right now.
    pub detail: String,
}

lazy_static::lazy_static! {
    static ref CACHE: Mutex<Vec<PinnedSession>> = Mutex::new(Vec::new());
    static ref ALL: Mutex<Vec<CatalogEntry>> = Mutex::new(Vec::new());
    static ref STARTED: Mutex<bool> = Mutex::new(false);
}

/// The pinned conversations, their tasks loaded.
pub(crate) fn sessions() -> Vec<PinnedSession> {
    start();
    CACHE.lock().map(|cache| cache.clone()).unwrap_or_default()
}

/// Every conversation on the pinned host, newest first: what the picker
/// offers.
pub(crate) fn all_sessions() -> Vec<CatalogEntry> {
    start();
    ALL.lock().map(|all| all.clone()).unwrap_or_default()
}

/// The pinned session ids, for the picker's ticks.
pub(crate) fn pinned_ids() -> Vec<String> {
    stored().into_iter().map(|(id, _)| id).collect()
}

/// Add or remove a conversation from the pinned list. Takes effect on the
/// next snapshot.
pub(crate) fn toggle(id: &str, name: &str) {
    let mut pins = stored();
    if let Some(index) = pins.iter().position(|(pinned, _)| pinned == id) {
        pins.remove(index);
    } else {
        pins.push((id.to_string(), name.to_string()));
    }
    save(&pins);
    crate::agent_status::invalidate_agent_pane_cache();
    let fetched = fetch();
    if let Ok(mut cache) = CACHE.lock() {
        *cache = fetched;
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
            let catalog = scan();
            if let Ok(mut all) = ALL.lock() {
                *all = catalog;
            }
            let fetched = fetch();
            if let Ok(mut cache) = CACHE.lock() {
                *cache = fetched;
            }
            std::thread::sleep(Duration::from_secs(3));
        })
        .ok();
}

fn host() -> String {
    config::configuration()
        .pinned_claude_sessions
        .host
        .clone()
        .unwrap_or_default()
        .trim()
        .to_string()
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

/// The pinned (session id, name) pairs: the panel's own file when it exists,
/// else the configuration's names resolved against the catalogue.
fn stored() -> Vec<(String, String)> {
    if let Some(path) = store_path() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(items) = value["sessions"].as_array() {
                    return items
                        .iter()
                        .filter_map(|item| {
                            Some((
                                item["id"].as_str()?.to_string(),
                                item["name"].as_str().unwrap_or("").to_string(),
                            ))
                        })
                        .collect();
                }
                if let Some(names) = value["names"].as_array() {
                    let catalog = ALL.lock().map(|all| all.clone()).unwrap_or_default();
                    return names
                        .iter()
                        .filter_map(|name| name.as_str())
                        .filter_map(|name| {
                            catalog
                                .iter()
                                .find(|entry| entry.name == name)
                                .map(|entry| (entry.id.clone(), entry.name.clone()))
                        })
                        .collect();
                }
            }
        }
    }
    // Configured names reach the catalogue by name: a name is not an id.
    let catalog = ALL.lock().map(|all| all.clone()).unwrap_or_default();
    config::configuration()
        .pinned_claude_sessions
        .names
        .iter()
        .filter_map(|name| {
            catalog
                .iter()
                .find(|entry| &entry.name == name)
                .map(|entry| (entry.id.clone(), entry.name.clone()))
        })
        .collect()
}

fn save(pins: &[(String, String)]) {
    let Some(path) = store_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let sessions: Vec<serde_json::Value> = pins
        .iter()
        .map(|(id, name)| serde_json::json!({ "id": id, "name": name }))
        .collect();
    let value = serde_json::json!({ "host": host(), "sessions": sessions });
    if let Ok(text) = serde_json::to_string_pretty(&value) {
        let _ = std::fs::write(path, text);
    }
}

fn fetch() -> Vec<PinnedSession> {
    let pins = stored();
    if pins.is_empty() {
        return Vec::new();
    }
    let catalog = ALL.lock().map(|all| all.clone()).unwrap_or_default();
    let ids: Vec<String> = pins
        .iter()
        .map(|(id, _)| id.clone())
        .filter(|id| !id.is_empty())
        .collect();
    let mut tasks = tasks_for(&host(), &ids);
    pins.iter()
        .filter(|(id, _)| !id.is_empty())
        .map(|(id, name)| {
            let entry = catalog.iter().find(|entry| &entry.id == id);
            PinnedSession {
                name: entry
                    .map(|entry| entry.name.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| name.clone()),
                status: entry.map(|entry| entry.status.clone()).unwrap_or_default(),
                updated_ms: entry.map(|entry| entry.updated_ms).unwrap_or(0),
                session_id: id.clone(),
                cwd: entry.map(|entry| entry.cwd.clone()).unwrap_or_default(),
                tasks: tasks.remove(id).unwrap_or_default(),
                detail: entry.map(|entry| entry.detail.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

/// One scan of the host's conversation files: transcripts for the catalogue
/// (title, id, task count) and session files for the live status.
fn scan() -> Vec<CatalogEntry> {
    let host = host();
    let Some(text) = run_python(if host.is_empty() { None } else { Some(&host) }) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut entries: Vec<CatalogEntry> = Vec::new();
    for item in items {
        let Some(id) = item["id"].as_str() else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let entry = CatalogEntry {
            id: id.to_string(),
            name: item["name"].as_str().unwrap_or_default().to_string(),
            status: item["status"].as_str().unwrap_or_default().to_string(),
            cwd: item["cwd"].as_str().unwrap_or_default().to_string(),
            detail: item["detail"].as_str().unwrap_or_default().to_string(),
            updated_ms: item["mtime"].as_u64().unwrap_or(0) * 1000,
            tasks: item["tasks"].as_u64().unwrap_or(0) as usize,
        };
        match entries.iter_mut().find(|existing| existing.id == entry.id) {
            Some(existing) => {
                if !entry.status.is_empty() {
                    existing.status = entry.status;
                }
                if existing.name.is_empty() {
                    existing.name = entry.name;
                }
            }
            None => entries.push(entry),
        }
    }
    entries.retain(|entry| !entry.name.is_empty() || entry.tasks > 0);
    for entry in entries.iter_mut() {
        if entry.name.is_empty() {
            let short = &entry.id[..8.min(entry.id.len())];
            entry.name = format!("未命名 · {short}");
        }
    }
    entries.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
    entries
}

const SCAN: &str = r#"
import glob, json, os, re
home = os.path.expanduser('~')
found = {}
for path in glob.glob(home + '/.claude/projects/*/*.jsonl'):
    sid = os.path.basename(path)[:-6]
    name = ''
    # The session's own directory keeps the title the user gave it.
    try:
        with open(os.path.join(os.path.dirname(path), sid, 'custom-title.json')) as handle:
            name = json.load(handle).get('customTitle') or ''
    except Exception:
        pass
    try:
        with open(path) as handle:
            for _ in range(4):
                line = handle.readline()
                if not line:
                    break
                try:
                    record = json.loads(line)
                except Exception:
                    continue
                if record.get('customTitle') and not name:
                    name = record['customTitle']
                elif record.get('aiTitle') and not name:
                    name = record['aiTitle']
    except Exception:
        pass
    # The title may carry the branch glyph; the picker lists plain names.
    name = re.sub(r"\s*[^\w\s]+$", "", name).strip()
    tasks = len(glob.glob(home + '/.claude/tasks/' + sid + '/*.json'))
    found[sid] = {'id': sid, 'name': name, 'status': '', 'cwd': '',
                  'tasks': tasks, 'mtime': int(os.path.getmtime(path)), 'detail': ''}
for path in glob.glob(home + '/.claude/sessions/*.json'):
    try:
        record = json.load(open(path))
    except Exception:
        continue
    sid = record.get('sessionId') or ''
    if not sid:
        continue
    entry = found.setdefault(sid, {'id': sid, 'name': '', 'status': '', 'cwd': '',
                                   'tasks': 0, 'mtime': 0, 'detail': ''})
    if record.get('kind') != 'shell':
        entry['status'] = record.get('status') or entry['status']
    entry['name'] = record.get('name') or entry['name']
    entry['cwd'] = record.get('cwd') or entry['cwd']
    entry['mtime'] = max(entry['mtime'], int(os.path.getmtime(path)))
for path in glob.glob(home + '/.claude/jobs/*/state.json'):
    try:
        record = json.load(open(path))
    except Exception:
        continue
    sid = record.get('sessionId') or ''
    if not sid or sid not in found:
        continue
    state = record.get('state') or ''
    if state:
        found[sid]['status'] = state
    found[sid]['detail'] = record.get('detail') or found[sid].get('detail') or ''
    found[sid]['name'] = record.get('name') or found[sid]['name']
    found[sid]['mtime'] = max(found[sid]['mtime'], int(os.path.getmtime(path)))
print(json.dumps(list(found.values())))
"#;

fn run_python(host: Option<&str>) -> Option<String> {
    let output = match host {
        Some(host) => {
            // ssh joins its trailing arguments into one remote command
            // line, so the script must arrive as a single quoted word.
            let quoted = format!("'{}'", SCAN.replace('\'', "'\\''"));
            std::process::Command::new("ssh")
                .args([
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ConnectTimeout=6",
                    host,
                    &format!("python3 -c {quoted}"),
                ])
                .output()
                .ok()?
        }
        None => std::process::Command::new("python3")
            .args(["-c", SCAN])
            .output()
            .ok()?,
    };
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

/// The task lists of the named sessions, by session id.
///
/// The task files are pretty-printed JSON, so the host compacts each one
/// before it reaches us: one line per task, preceded by `D <session>`.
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
        r#"
import glob, json, os
home = os.path.expanduser('~')
for sid in {}:
    print('D', sid)
    for path in sorted(glob.glob(home + '/.claude/tasks/' + sid + '/*.json')):
        try:
            with open(path) as handle:
                print(json.dumps(json.load(handle)))
        except Exception:
            pass
"#,
        serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_string())
    );
    let output = if host.is_empty() {
        std::process::Command::new("python3")
            .args(["-c", &script])
            .output()
    } else {
        let quoted = format!("'{}'", script.replace('\'', "'\\''"));
        std::process::Command::new("ssh")
            .args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=6",
                host,
                &format!("python3 -c {quoted}"),
            ])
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
        result
            .entry(current.clone())
            .or_insert_with(Vec::new)
            .push(AgentTask {
                subject: value["subject"].as_str().unwrap_or_default().to_string(),
                status: value["status"].as_str().unwrap_or_default().to_string(),
            });
    }
    result
}
