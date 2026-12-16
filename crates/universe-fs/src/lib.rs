pub mod fs_ops;
pub mod project;
pub mod watcher;

pub use fs_ops::{
    FileContentResponse, FileTreeNode, WorkspaceReplaceResult, WorkspaceSearchMatch,
    create_workspace_entry, delete_workspace_entry, read_workspace_file, read_workspace_tree,
    rename_workspace_entry, replace_in_workspace_files, resolve_workspace_path,
    search_workspace_files, write_workspace_file,
};
pub use project::{
    CreateProjectFile, CreateProjectRequest, OpenedProjectSnapshot, RecentProjectEntry,
    create_project_on_disk, expand_tilde_path, load_recent_projects, open_project_from_disk,
    record_recent_project,
};
pub use watcher::{FsWatchEvent, WorkspaceWatcher};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    #[test]
    fn blocks_path_traversal() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = resolve_workspace_path(dir.path(), Path::new("../etc/passwd"))
            .expect_err("traversal must fail");
        assert_eq!(err.code(), "E_INVALID_PATH");
    }

    #[test]
    fn writes_reads_creates_renames_and_deletes_entries() {
        let dir = tempfile::tempdir().expect("tempdir");
        create_workspace_entry(dir.path(), Path::new("components"), true).expect("mkdir");
        write_workspace_file(dir.path(), Path::new("components/Button.tsx"), "export {};\n")
            .expect("write file");
        let read_back =
            read_workspace_file(dir.path(), Path::new("components/Button.tsx")).expect("read");
        assert_eq!(read_back.content, "export {};\n");

        rename_workspace_entry(
            dir.path(),
            Path::new("components/Button.tsx"),
            Path::new("components/ActionBtn.tsx"),
        )
        .expect("rename");

        let tree = read_workspace_tree(dir.path(), 4).expect("tree");
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].children[0].path, "components/ActionBtn.tsx");

        delete_workspace_entry(dir.path(), Path::new("components/ActionBtn.tsx")).expect("delete");
        let tree_after = read_workspace_tree(dir.path(), 4).expect("tree after");
        assert!(tree_after[0].children.is_empty());
    }

    #[test]
    fn creates_and_opens_project_with_git_and_recent_list() {
        let base = tempfile::tempdir().expect("base");
        let recent_file = base.path().join("recent_projects.json");
        let projects_dir = base.path().join("Projects");

        let req = CreateProjectRequest {
            name: "DemoPortal".into(),
            parent_dir: projects_dir.display().to_string(),
            package_id: "com.blaze.demoportal".into(),
            framework: "react-tsx".into(),
            stage: "stage1-web".into(),
            files: vec![CreateProjectFile {
                path: "src/App.tsx".into(),
                content: "export default function App() { return null; }\n".into(),
            }],
        };

        let created = create_project_on_disk(&req, &recent_file).expect("create project");
        assert_eq!(created.name, "DemoPortal");
        assert!(Path::new(&created.root_path).join(".git").is_dir());
        assert!(Path::new(&created.root_path).join("src/App.tsx").is_file());

        let recents = load_recent_projects(&recent_file).expect("recents");
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].name, "DemoPortal");

        let status = universe_git::get_status(Path::new(&created.root_path)).expect("git status");
        assert!(status.is_repo && !status.unborn, "project must start with a real initial commit");
        assert!(status.head_oid.is_some());
        assert!(status.entries.is_empty(), "initial commit must include every file: {:?}", status.entries);
    }

    #[test]
    fn watcher_detects_file_changes() {
        let dir = tempfile::tempdir().expect("dir");
        let events: Arc<Mutex<Vec<FsWatchEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let events_cb = Arc::clone(&events);

        let _watcher = WorkspaceWatcher::start(dir.path(), move |ev| {
            if let Ok(mut guard) = events_cb.lock() {
                guard.push(ev);
            }
        })
        .expect("start watcher");

        std::fs::write(dir.path().join("hello.txt"), "world").expect("write");
        std::thread::sleep(std::time::Duration::from_millis(250));
        let recorded = events.lock().expect("lock");
        assert!(
            recorded
                .iter()
                .any(|e| e.paths.iter().any(|p| p == "hello.txt")),
            "expected watcher to capture hello.txt event, got {recorded:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn blocks_symlink_escape() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = tempfile::tempdir().expect("outside");
        let outside_file = outside.path().join("secret.txt");
        std::fs::write(&outside_file, "outside").expect("write");

        let link_dir = workspace.path().join("escape");
        std::os::unix::fs::symlink(outside.path(), &link_dir).expect("symlink dir");
        let link_file = workspace.path().join("direct.txt");
        std::os::unix::fs::symlink(&outside_file, &link_file).expect("symlink file");

        let err_dir = read_workspace_file(workspace.path(), Path::new("escape/secret.txt"))
            .expect_err("symlink dir read must fail");
        assert_eq!(err_dir.code(), "E_INVALID_PATH");

        let err_file = read_workspace_file(workspace.path(), Path::new("direct.txt"))
            .expect_err("symlink file read must fail");
        assert_eq!(err_file.code(), "E_INVALID_PATH");

        let err_write = write_workspace_file(workspace.path(), Path::new("direct.txt"), "overwrite")
            .expect_err("symlink file write must fail");
        assert_eq!(err_write.code(), "E_INVALID_PATH");
        assert_eq!(std::fs::read_to_string(&outside_file).expect("read"), "outside");

        let tree = read_workspace_tree(workspace.path(), 4).expect("tree");
        assert!(tree.is_empty(), "symlinks must not be traversed or listed");
    }

    #[test]
    fn searches_and_replaces_across_workspace_files_safely() {
        let dir = tempfile::tempdir().expect("tempdir");
        create_workspace_entry(dir.path(), Path::new("src"), true).expect("mkdir");
        write_workspace_file(dir.path(), Path::new("src/a.ts"), "const title = 'OldTitle';\n").expect("w1");
        write_workspace_file(dir.path(), Path::new("src/b.html"), "<h1>OldTitle</h1>\n").expect("w2");

        let hits = search_workspace_files(dir.path(), "oldtitle", false, 50).expect("search");
        assert_eq!(hits.len(), 2);

        let rep = replace_in_workspace_files(dir.path(), "OldTitle", "NewBlaze", true).expect("replace");
        assert_eq!(rep.files_modified, 2);
        assert_eq!(rep.replacements_count, 2);
        assert!(read_workspace_file(dir.path(), Path::new("src/b.html")).unwrap().content.contains("NewBlaze"));

        // Turkish multi-byte Unicode case-folding ('İ' 2 bytes -> lowercase 3 bytes)
        write_workspace_file(dir.path(), Path::new("src/tr.txt"), "Selam İSTANBUL ve İstanbul!\n").expect("w_tr");
        let tr_hits = search_workspace_files(dir.path(), "istanbul", false, 50).expect("tr_search");
        assert_eq!(tr_hits.len(), 1);
        let tr_rep = replace_in_workspace_files(dir.path(), "istanbul", "BlazeOS", false).expect("tr_replace");
        assert_eq!(tr_rep.files_modified, 1);
        assert_eq!(tr_rep.replacements_count, 2);
        assert_eq!(
            read_workspace_file(dir.path(), Path::new("src/tr.txt")).unwrap().content,
            "Selam BlazeOS ve BlazeOS!\n"
        );
    }
}
