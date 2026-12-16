#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use universe_lsp::{
    LspEvent, LspManager, LspSessionState, LspStartRequest, discover_ts_workspace,
    discover_typescript_server,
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

fn create_ts_monorepo(root: &Path) {
    std::fs::write(
        root.join("package.json"),
        r#"{"name":"ts-mono","private":true,"workspaces":["packages/*"]}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("tsconfig.base.json"),
        r#"{"compilerOptions":{"target":"ES2022","module":"ESNext","moduleResolution":"Bundler","strict":true,"jsx":"react-jsx"}}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("tsconfig.json"),
        r#"{"extends":"./tsconfig.base.json","files":[],"references":[{"path":"./packages/shared"},{"path":"./packages/app"}]}"#,
    )
    .unwrap();

    std::fs::create_dir_all(root.join("packages/shared/src")).unwrap();
    std::fs::write(
        root.join("packages/shared/tsconfig.json"),
        r#"{"extends":"../../tsconfig.base.json","compilerOptions":{"composite":true},"include":["src"]}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("packages/shared/src/math.ts"),
        "/** Adds two numbers. */\nexport function addNumbers(a: number, b: number): number {\n  return a + b;\n}\n",
    )
    .unwrap();

    std::fs::create_dir_all(root.join("packages/app/src")).unwrap();
    std::fs::write(
        root.join("packages/app/tsconfig.json"),
        r#"{"extends":"../../tsconfig.base.json","include":["src"],"references":[{"path":"../shared"}]}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("packages/app/src/index.ts"),
        "import { addNumbers } from '../../shared/src/math';\n\nexport function runCalc(): number {\n  const total = addNumbers(10, 20);\n  return total;\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("packages/app/src/Widget.tsx"),
        "export function Widget(props: { label: string }) {\n  return props.label.toUpperCase();\n}\n",
    )
    .unwrap();
}

#[tokio::test]
async fn real_typescript_language_server_monorepo_diagnostics_features_and_js() {
    let ts = discover_typescript_server(None);
    assert!(
        ts.available,
        "typescript-language-server must be available for Sprint 4C tests: {:?}",
        ts.error
    );
    let ts_bin = ts.binary_path.expect("ts lsp binary path");
    let ts_init_opts = ts
        .project_tsserver_lib
        .clone()
        .map(|lib| serde_json::json!({ "tsserver": { "path": lib } }));

    let ws = tempfile::tempdir().unwrap();
    create_ts_monorepo(ws.path());
    let ws_info = discover_ts_workspace(ws.path()).unwrap();
    assert_eq!(ws_info.extends_target.as_deref(), Some("./tsconfig.base.json"));
    assert_eq!(ws_info.references.len(), 2);
    assert_eq!(ws_info.package_manager_workspace.as_deref(), Some("npm"));

    let events: Arc<Mutex<Vec<LspEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let mgr = LspManager::new(Arc::new(move |ev| sink.lock().unwrap().push(ev)));

    let info = mgr
        .ensure_ready_session(LspStartRequest {
            workspace_root: ws.path().display().to_string(),
            language_id: "typescript".into(),
            binary: ts_bin.clone(),
            args: ts.args.clone(),
            initialization_options: ts_init_opts.clone(),
            user_approved: true,
        })
        .await
        .expect("start typescript-language-server");
    assert_eq!(info.state, LspSessionState::Ready);
    let pid = info.pid.expect("tsserver pid");

    let app_path = "packages/app/src/index.ts";
    let app_src = std::fs::read_to_string(ws.path().join(app_path)).unwrap();
    mgr.did_open(&info.session_id, app_path, "typescript", &app_src)
        .await
        .unwrap();

    // Also open TSX file with `typescriptreact`
    let tsx_path = "packages/app/src/Widget.tsx";
    let tsx_src = std::fs::read_to_string(ws.path().join(tsx_path)).unwrap();
    mgr.did_open(&info.session_id, tsx_path, "typescriptreact", &tsx_src)
        .await
        .unwrap();

    // 1. Hover on `addNumbers` (line 3, col 17)
    let start = tokio::time::Instant::now();
    let mut got_hover = false;
    while start.elapsed() < Duration::from_secs(20) {
        if mgr
            .hover(&info.session_id, app_path, 3, 17)
            .await
            .ok()
            .flatten()
            .is_some_and(|h| h.contents.contains("addNumbers"))
        {
            got_hover = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    assert!(got_hover, "expected real TS hover for addNumbers");

    // 2. Definition across monorepo packages (index.ts -> shared/src/math.ts)
    let defs = mgr.definition(&info.session_id, app_path, 3, 17).await.unwrap();
    assert!(
        defs.iter()
            .any(|d| d.inside_workspace && d.relative_path.as_deref() == Some("packages/shared/src/math.ts")),
        "expected cross-package definition, got: {defs:?}"
    );

    // 3. References
    let refs = mgr
        .references(&info.session_id, app_path, 3, 17, true)
        .await
        .unwrap();
    assert!(refs.len() >= 2, "expected >=2 references, got: {refs:?}");

    // 4. Completion
    let comp = mgr.completion(&info.session_id, tsx_path, 1, 21).await.unwrap();
    assert!(
        comp.iter().any(|i| i.label == "toUpperCase" || i.label == "trim"),
        "expected string completions in TSX, got: {:?}",
        comp.iter().take(10).map(|i| &i.label).collect::<Vec<_>>()
    );

    // 5. Rename across monorepo files via WorkspaceEditPlanStore (one-time token)
    let math_path = "packages/shared/src/math.ts";
    let math_src = std::fs::read_to_string(ws.path().join(math_path)).unwrap();
    mgr.did_open(&info.session_id, math_path, "typescript", &math_src)
        .await
        .unwrap();
    let plan = mgr
        .rename_plan(&info.session_id, math_path, 1, 16, "sumTwoNumbers")
        .await
        .unwrap();
    assert!(plan.files.len() >= 2, "rename should span both packages: {:?}", plan.files);
    assert!(
        mgr.apply_registered_workspace_edit(ws.path(), &plan, false)
            .await
            .is_err()
    );
    let applied = mgr
        .apply_registered_workspace_edit(ws.path(), &plan, true)
        .await
        .unwrap();
    assert!(applied.applied_files.len() >= 2);
    // One-time token cannot be reused
    assert!(
        mgr.apply_registered_workspace_edit(ws.path(), &plan, true)
            .await
            .is_err()
    );

    // 6. Intentional TypeScript error diagnostics + rapid edits
    let updated_app = std::fs::read_to_string(ws.path().join(app_path)).unwrap();
    let v2 = mgr
        .did_change(&info.session_id, app_path, &updated_app, Some(1))
        .await
        .unwrap();
    let err_ts = format!("{updated_app}\nconst broken: number = \"not_a_number\";\n");
    let _v3 = mgr
        .did_change(&info.session_id, app_path, &err_ts, Some(v2))
        .await
        .unwrap();

    let got_diag = wait_until(
        || {
            events.lock().unwrap().iter().any(|ev| {
                matches!(
                    ev,
                    LspEvent::Diagnostics {
                        relative_path,
                        diagnostics,
                        ..
                    } if relative_path == app_path && diagnostics.iter().any(|d| d.severity == "error")
                )
            })
        },
        Duration::from_secs(15),
    )
    .await;
    assert!(got_diag, "expected real TypeScript error diagnostics");

    // 7. Code Actions
    let _actions = mgr
        .code_actions(&info.session_id, app_path, 4, 0, 4, 15)
        .await
        .unwrap();

    // 8. JavaScript project with jsconfig.json
    let js_ws = tempfile::tempdir().unwrap();
    std::fs::write(
        js_ws.path().join("jsconfig.json"),
        r#"{"compilerOptions":{"checkJs":true}}"#,
    )
    .unwrap();
    std::fs::write(
        js_ws.path().join("app.js"),
        "/** @param {number} x */\nfunction twice(x) { return x * 2; }\ntwice('bad');\n",
    )
    .unwrap();

    // Switching workspace closes old TS server cleanly
    let closed = mgr.close_workspace(ws.path()).await;
    assert_eq!(closed, 1);
    assert!(wait_until(|| proc_dead(pid), Duration::from_secs(10)).await);

    let js_info = mgr
        .ensure_ready_session(LspStartRequest {
            workspace_root: js_ws.path().display().to_string(),
            language_id: "typescript".into(),
            binary: ts_bin,
            args: ts.args,
            initialization_options: ts_init_opts,
            user_approved: true,
        })
        .await
        .unwrap();
    let js_src = std::fs::read_to_string(js_ws.path().join("app.js")).unwrap();
    mgr.did_open(&js_info.session_id, "app.js", "javascript", &js_src)
        .await
        .unwrap();
    let got_js_diag = wait_until(
        || {
            events.lock().unwrap().iter().any(|ev| {
                matches!(
                    ev,
                    LspEvent::Diagnostics {
                        relative_path,
                        diagnostics,
                        ..
                    } if relative_path == "app.js" && !diagnostics.is_empty()
                )
            })
        },
        Duration::from_secs(15),
    )
    .await;
    assert!(got_js_diag, "expected real JS checkJs diagnostics");

    mgr.shutdown_all().await;
}
