use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use universe_core::{StudioError, StudioResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FsWatchEvent {
    pub kind: String,
    pub paths: Vec<String>,
}

/// Holds an active `notify` recursive watcher for the open project workspace.
pub struct WorkspaceWatcher {
    _watcher: RecommendedWatcher,
    pub root: PathBuf,
}

fn should_ignore_path(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    rel.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        matches!(s.as_ref(), ".git" | "node_modules" | "target" | "dist")
    })
}

fn map_event_kind(kind: &EventKind) -> Option<&'static str> {
    match kind {
        EventKind::Create(_) => Some("create"),
        EventKind::Modify(_) => Some("modify"),
        EventKind::Remove(_) => Some("remove"),
        _ => None,
    }
}

impl WorkspaceWatcher {
    /// Starts watching `root` recursively and invokes `on_change` for non-ignored file changes.
    pub fn start<F>(root: &Path, mut on_change: F) -> StudioResult<Self>
    where
        F: FnMut(FsWatchEvent) + Send + 'static,
    {
        let canon_root = std::fs::canonicalize(root)?;
        let root_clone = canon_root.clone();

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            let Some(kind) = map_event_kind(&event.kind) else {
                return;
            };
            let paths: Vec<String> = event
                .paths
                .iter()
                .filter(|p| !should_ignore_path(&root_clone, p))
                .filter_map(|p| p.strip_prefix(&root_clone).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty())
                .collect();

            if !paths.is_empty() {
                on_change(FsWatchEvent {
                    kind: kind.to_string(),
                    paths,
                });
            }
        })
        .map_err(|e| StudioError::Io(std::io::Error::other(e.to_string())))?;

        watcher
            .watch(&canon_root, RecursiveMode::Recursive)
            .map_err(|e| StudioError::Io(std::io::Error::other(e.to_string())))?;

        Ok(Self {
            _watcher: watcher,
            root: canon_root,
        })
    }
}
