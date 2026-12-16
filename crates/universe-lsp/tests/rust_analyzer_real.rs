#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use universe_lsp::{
    LspEvent, LspManager, LspSessionState, LspStartRequest, apply_workspace_edit,
    discover_cargo_workspace, discover_rust_analyzer,
};

fn proc_dead(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(content) => content
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .is_some_and(|st| matches!(st, "Z" | "X")),
    }
}

async fn wait_until<F>(mut pred: F, timeout: Duration) -> bool
where
    F: FnMut() -> bool,
{
    let start = tokio::time::Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    pred()
}

fn create_multi_crate_workspace(root: &Path) {
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/core\", \"app\"]\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("crates/core/src")).unwrap();
    std::fs::write(
        root.join("crates/core/Cargo.toml"),
        "[package]\nname = \"demo_core\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/core/src/lib.rs"),
        "/// Computes double of input.\npub fn compute_value(n: i32) -> i32 {\n    n * 2\n}\n",
    )
    .unwrap();

    std::fs::create_dir_all(root.join("app/src")).unwrap();
    std::fs::write(
        root.join("app/Cargo.toml"),
        "[package]\nname = \"demo_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ndemo_core = { path = \"../crates/core\" }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("app/src/main.rs"),
        "use demo_core::compute_value;\n\nfn main() {\n    let res = compute_value(21);\n    println!(\"{res}\");\n}\n",
    )
    .unwrap();
}

#[tokio::test]
async fn real_rust_analyzer_multi_crate_diagnostics_completion_hover_def_refs_rename_and_code_actions() {
    let ra = discover_rust_analyzer();
    assert!(ra.available, "rust-analyzer must be installed for Sprint 4B real tests: {:?}", ra.error);
    let ra_bin = ra.binary_path.expect("binary path");

    let ws = tempfile::tempdir().unwrap();
    create_multi_crate_workspace(ws.path());

    let cargo_info = discover_cargo_workspace(ws.path()).unwrap();
    assert!(cargo_info.has_cargo_toml && cargo_info.is_workspace);
    assert_eq!(cargo_info.members, vec!["app", "crates/core"]);

    let events: Arc<Mutex<Vec<LspEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let mgr = LspManager::new(Arc::new(move |ev| sink.lock().unwrap().push(ev)));

    let info = mgr
        .ensure_ready_session(LspStartRequest {
            workspace_root: cargo_info.workspace_root.clone(),
            language_id: "rust".into(),
            binary: ra_bin.clone(),
            args: vec![],
            initialization_options: None,
            user_approved: true,
        })
        .await
        .expect("start rust-analyzer");
    assert_eq!(info.state, LspSessionState::Ready);
    let pid = info.pid.expect("rust-analyzer pid");

    // ensure_ready_session must reuse the existing Ready session (no duplicate spawn)
    let info_reused = mgr
        .ensure_ready_session(LspStartRequest {
            workspace_root: cargo_info.workspace_root.clone(),
            language_id: "rust".into(),
            binary: ra_bin.clone(),
            args: vec![],
            initialization_options: None,
            user_approved: true,
        })
        .await
        .unwrap();
    assert_eq!(info_reused.session_id, info.session_id);

    let main_path = "app/src/main.rs";
    let main_src = std::fs::read_to_string(ws.path().join(main_path)).unwrap();
    mgr.did_open(&info.session_id, main_path, "rust", &main_src).await.unwrap();

    // Wait for rust-analyzer to index the workspace by polling hover on `compute_value` (line 3, col 16)
    let start_wait = tokio::time::Instant::now();
    let mut hover_ok = false;
    while start_wait.elapsed() < Duration::from_secs(45) {
        if mgr
            .hover(&info.session_id, main_path, 3, 16)
            .await
            .ok()
            .flatten()
            .is_some_and(|h| h.contents.contains("compute_value"))
        {
            hover_ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(hover_ok, "expected real hover info from rust-analyzer");

    // 1. Go to Definition: `compute_value` in app/src/main.rs -> crates/core/src/lib.rs
    let defs = mgr.definition(&info.session_id, main_path, 3, 16).await.unwrap();
    assert!(
        defs.iter().any(|d| d.inside_workspace && d.relative_path.as_deref() == Some("crates/core/src/lib.rs")),
        "expected cross-crate definition in crates/core/src/lib.rs, got: {defs:?}"
    );

    // 2. Find References: `compute_value`
    let refs = mgr.references(&info.session_id, main_path, 3, 16, true).await.unwrap();
    assert!(refs.len() >= 2, "expected >=2 references across crates, got: {refs:?}");

    // 3. Completion: type `let s = String::new(); s.`
    let comp_src = "use demo_core::compute_value;\n\nfn main() {\n    let s = String::new();\n    s.\n    let res = compute_value(21);\n    println!(\"{res}\");\n}\n";
    let v2 = mgr.did_change(&info.session_id, main_path, comp_src, Some(1)).await.unwrap();
    assert_eq!(v2, 2);
    let comp_items = mgr.completion(&info.session_id, main_path, 4, 6).await.unwrap();
    assert!(
        comp_items.iter().any(|i| i.label == "len" || i.label == "push_str"),
        "expected String method completions from rust-analyzer, got: {:?}",
        comp_items.iter().take(10).map(|i| &i.label).collect::<Vec<_>>()
    );

    // 4. Intentional error -> real diagnostics + Code Actions (e.g. missing semicolon / unused / mut)
    let err_src = "use demo_core::compute_value;\n\nfn main() {\n    let bad: u32 = \"not_a_number\";\n    let res = compute_value(21);\n    println!(\"{res}\");\n}\n";
    let v3 = mgr.did_change(&info.session_id, main_path, err_src, Some(2)).await.unwrap();
    assert_eq!(v3, 3);
    let got_error_diag = wait_until(
        || {
            events.lock().unwrap().iter().any(|ev| {
                matches!(
                    ev,
                    LspEvent::Diagnostics {
                        relative_path,
                        diagnostics,
                        ..
                    } if relative_path == main_path
                        && diagnostics.iter().any(|d| d.severity == "error")
                )
            })
        },
        Duration::from_secs(20),
    )
    .await;
    assert!(got_error_diag, "expected real error diagnostics from rust-analyzer");

    // 5. Restore valid code and test Code Actions (`remove unused` / `prefix with _`) + Rename across crates
    let clean_src = "use demo_core::compute_value;\n\nfn main() {\n    let unused_val = 10;\n    let res = compute_value(21);\n    println!(\"{res}\");\n}\n";
    let _v4 = mgr.did_change(&info.session_id, main_path, clean_src, Some(3)).await.unwrap();
    // Write clean_src to disk as well so WorkspaceEdit reads matching file contents
    std::fs::write(ws.path().join(main_path), clean_src).unwrap();

    let actions = mgr.code_actions(&info.session_id, main_path, 3, 8, 3, 18).await.unwrap();
    assert!(
        !actions.is_empty(),
        "expected at least one code action on unused_val or statement"
    );

    let prep = mgr.prepare_rename(&info.session_id, main_path, 4, 16).await.unwrap();
    assert!(prep.can_rename, "compute_value must be renameable");

    let rename_plan = mgr
        .rename_plan(&info.session_id, main_path, 4, 16, "compute_doubled")
        .await
        .unwrap();
    assert!(rename_plan.blocked_reasons.is_empty(), "{:?}", rename_plan.blocked_reasons);
    assert!(rename_plan.files.len() >= 2, "rename must span both crates: {:?}", rename_plan.files);

    // Must refuse without confirm=true
    assert!(apply_workspace_edit(ws.path(), &rename_plan, false).is_err());
    // Apply with confirm=true
    let applied = apply_workspace_edit(ws.path(), &rename_plan, true).unwrap();
    assert!(applied.applied_files.len() >= 2);

    // Verify renamed project actually compiles with `cargo check`!
    let check_out = Command::new("cargo")
        .arg("check")
        .current_dir(ws.path())
        .output()
        .unwrap();
    assert!(
        check_out.status.success(),
        "cargo check failed after rust-analyzer rename: {}",
        String::from_utf8_lossy(&check_out.stderr)
    );

    // 6. Workspace cleanup terminates rust-analyzer cleanly
    let closed = mgr.close_workspace(ws.path()).await;
    assert_eq!(closed, 1);
    assert!(
        wait_until(|| proc_dead(pid), Duration::from_secs(10)).await,
        "rust-analyzer pid {pid} must exit on close_workspace"
    );
}
