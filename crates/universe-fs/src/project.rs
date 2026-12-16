use crate::fs_ops::{
    FileTreeNode, read_workspace_file, read_workspace_tree, write_workspace_file,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use universe_core::{StudioError, StudioResult};
use universe_designer::parse_ui_schema;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectRequest {
    pub name: String,
    pub parent_dir: String,
    pub package_id: String,
    pub framework: String,
    pub stage: String,
    pub files: Vec<CreateProjectFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentProjectEntry {
    pub name: String,
    pub path: String,
    pub framework: String,
    pub stage: String,
    pub last_opened_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProjectSnapshot {
    pub name: String,
    pub root_path: String,
    pub package_id: Option<String>,
    pub framework: Option<String>,
    pub stage: Option<String>,
    pub tree: Vec<FileTreeNode>,
    pub schema_raw: Option<String>,
}

/// Validates a project folder name (single safe path segment).
fn validate_project_name(name: &str) -> StudioResult<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(StudioError::InvalidPath {
            path: name.to_string(),
            reason: "Project name must be a valid single directory name".into(),
        });
    }
    Ok(trimmed)
}

/// Expands leading `~/` to the current user's home directory at runtime.
pub fn expand_tilde_path(raw: &str) -> StudioResult<PathBuf> {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs_home();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return Ok(dirs_home()?.join(rest));
    }
    Ok(PathBuf::from(trimmed))
}

fn dirs_home() -> StudioResult<PathBuf> {
    universe_core::StudioPaths::resolve().map(|p| {
        p.default_projects_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(p.default_projects_dir)
    })
}

/// Creates a new project on disk with initial files, `.gitignore`, Git init + initial commit,
/// and updates `recent_projects.json`.
pub fn create_project_on_disk(
    req: &CreateProjectRequest,
    recent_file: &Path,
) -> StudioResult<OpenedProjectSnapshot> {
    let clean_name = validate_project_name(&req.name)?;
    let parent_dir = expand_tilde_path(&req.parent_dir)?;
    std::fs::create_dir_all(&parent_dir)?;
    let project_root = parent_dir.join(clean_name);

    if project_root.exists() {
        let has_entries = std::fs::read_dir(&project_root)?.next().is_some();
        if has_entries {
            return Err(StudioError::InvalidPath {
                path: project_root.display().to_string(),
                reason: "Target project directory already exists and is not empty".into(),
            });
        }
    } else {
        std::fs::create_dir_all(&project_root)?;
    }

    for file in &req.files {
        write_workspace_file(&project_root, Path::new(&file.path), &file.content)?;
    }

    if !project_root.join(".gitignore").exists() {
        write_workspace_file(
            &project_root,
            Path::new(".gitignore"),
            "node_modules/\ntarget/\ndist/\n.DS_Store\n",
        )?;
    }

    universe_git::init_repository(&project_root)?;
    universe_git::create_initial_commit(
        &project_root,
        &format!("Initial commit: {clean_name} ({})", req.framework),
    )?;

    let root_str = project_root.display().to_string();
    record_recent_project(
        recent_file,
        RecentProjectEntry {
            name: clean_name.to_string(),
            path: root_str.clone(),
            framework: req.framework.clone(),
            stage: req.stage.clone(),
            last_opened_utc: chrono::Utc::now().to_rfc3339(),
        },
    )?;

    open_project_from_disk(&project_root, recent_file)
}

/// Opens an existing project folder from disk, inspects `ui.schema.json` if present,
/// and updates `recent_projects.json`.
pub fn open_project_from_disk(
    root_path: &Path,
    recent_file: &Path,
) -> StudioResult<OpenedProjectSnapshot> {
    let expanded = expand_tilde_path(&root_path.display().to_string())?;
    if !expanded.is_dir() {
        return Err(StudioError::NotFound(format!(
            "Project directory not found: {}",
            expanded.display()
        )));
    }
    let canon_root = std::fs::canonicalize(&expanded)?;
    let tree = read_workspace_tree(&canon_root, 6)?;

    let schema_raw = read_workspace_file(&canon_root, Path::new("ui.schema.json"))
        .ok()
        .map(|f| f.content);

    let fallback_name = canon_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("UniverseProject")
        .to_string();

    let (name, package_id, framework, stage) = if let Some(ref raw) = schema_raw {
        if let Ok(env) = parse_ui_schema(raw) {
            let fw_str = serde_json::to_value(&env.framework)
                .ok()
                .and_then(|v| v.as_str().map(ToString::to_string));
            let inferred_stage = fw_str.as_deref().map(infer_stage_from_framework);
            (
                env.project_name,
                Some(env.package_id),
                fw_str,
                inferred_stage,
            )
        } else {
            (fallback_name, None, None, None)
        }
    } else {
        let inferred_fw = infer_framework_from_tree(&canon_root);
        let inferred_stage = inferred_fw.as_deref().map(infer_stage_from_framework);
        (fallback_name, None, inferred_fw, inferred_stage)
    };

    let root_str = canon_root.display().to_string();
    record_recent_project(
        recent_file,
        RecentProjectEntry {
            name: name.clone(),
            path: root_str.clone(),
            framework: framework.clone().unwrap_or_else(|| "custom".into()),
            stage: stage.clone().unwrap_or_else(|| "stage1-web".into()),
            last_opened_utc: chrono::Utc::now().to_rfc3339(),
        },
    )?;

    Ok(OpenedProjectSnapshot {
        name,
        root_path: root_str,
        package_id,
        framework,
        stage,
        tree,
        schema_raw,
    })
}

fn infer_framework_from_tree(root: &Path) -> Option<String> {
    if root.join("Cargo.toml").is_file() {
        Some("rust-gtk4".to_string())
    } else if root.join("package.json").is_file() {
        Some("react-tsx".to_string())
    } else if root.join("pubspec.yaml").is_file() {
        Some("flutter-dart".to_string())
    } else {
        None
    }
}

fn infer_stage_from_framework(fw: &str) -> String {
    match fw {
        "rust-gtk4" | "qt6-qml" | "rust-egui" | "rust-slint" | "csharp-winforms" | "csharp-wpf" => {
            "stage2-desktop".to_string()
        }
        "kotlin-compose" | "android-xml" | "flutter-dart" => "stage3-mobile".to_string(),
        _ => "stage1-web".to_string(),
    }
}

/// Loads recent projects from JSON storage, ignoring missing file.
pub fn load_recent_projects(recent_file: &Path) -> StudioResult<Vec<RecentProjectEntry>> {
    if !recent_file.is_file() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(recent_file)?;
    let list: Vec<RecentProjectEntry> = serde_json::from_str(&raw)
        .map_err(|e| StudioError::Serialization(format!("Invalid recent_projects.json: {e}")))?;
    Ok(list
        .into_iter()
        .filter(|entry| Path::new(&entry.path).is_dir())
        .collect())
}

/// Records or updates a project at the top of `recent_projects.json` atomically.
pub fn record_recent_project(recent_file: &Path, entry: RecentProjectEntry) -> StudioResult<()> {
    let parent = recent_file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let mut list = load_recent_projects(recent_file).unwrap_or_default();
    list.retain(|item| item.path != entry.path);
    list.insert(0, entry);
    list.truncate(12);

    let json = serde_json::to_string_pretty(&list)
        .map_err(|e| StudioError::Serialization(e.to_string()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut tmp, json.as_bytes())?;
    tmp.persist(recent_file).map_err(|e| StudioError::Io(e.error))?;
    Ok(())
}
