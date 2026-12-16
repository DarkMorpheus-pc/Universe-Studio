#![cfg(unix)]

use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use universe_lsp::{LspEvent, LspManager, LspSessionState, LspStartRequest, path_to_file_uri};

fn test_server_path() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("test_lsp_server.py");
    assert!(p.is_file(), "test_lsp_server.py missing at {}", p.display());
    p.display().to_string()
}

fn proc_dead(pid: u32) -> bool {
    let stat_path = format!("/proc/{pid}/stat");
    match std::fs::read_to_string(&stat_path) {
        Err(_) => true,
        Ok(content) => {
            if let Some((_, rest)) = content.rsplit_once(')') {
                let state = rest.split_whitespace().next().unwrap_or("");
                matches!(state, "Z" | "X")
            } else {
                false
            }
        }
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
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    pred()
}

fn start_req(ws: &Path, args: Vec<String>, user_approved: bool) -> LspStartRequest {
    LspStartRequest {
        workspace_root: ws.display().to_string(),
        language_id: "rust".into(),
        binary: test_server_path(),
        args,
        initialization_options: None,
        user_approved,
    }
}

#[tokio::test]
async fn real_lsp_end_to_end_lifecycle_diagnostics_stderr_and_shutdown() {
    let ws = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(ws.path().join("src")).unwrap();
    std::fs::write(ws.path().join("src/main.rs"), "fn main() {}\n").unwrap();

    let events: Arc<Mutex<Vec<LspEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_sink = Arc::clone(&events);
    let mgr = LspManager::new(Arc::new(move |ev| {
        events_sink.lock().unwrap().push(ev);
    }));

    let info = mgr
        .start_session(start_req(ws.path(), vec![], true))
        .await
        .expect("start real test LSP");
    assert_eq!(info.state, LspSessionState::Ready);
    let pid = info.pid.expect("real child pid");
    assert!(!proc_dead(pid));

    // didOpen with clean content -> empty diagnostics
    let v1 = mgr
        .did_open(&info.session_id, "src/main.rs", "rust", "fn main() {}\n")
        .await
        .unwrap();
    assert_eq!(v1, 1);

    // didChange with ERROR_HERE -> triggers publishDiagnostics for v2
    let v2 = mgr
        .did_change(
            &info.session_id,
            "src/main.rs",
            "fn main() { /* ERROR_HERE */ }\n",
            Some(1),
        )
        .await
        .unwrap();
    assert_eq!(v2, 2);

    let got_diag = wait_until(
        || {
            events.lock().unwrap().iter().any(|ev| {
                matches!(
                    ev,
                    LspEvent::Diagnostics {
                        version: Some(2),
                        diagnostics,
                        relative_path,
                        ..
                    } if relative_path == "src/main.rs"
                        && diagnostics.len() == 1
                        && diagnostics[0].severity == "error"
                        && diagnostics[0].message.contains("ERROR_HERE")
                )
            })
        },
        Duration::from_secs(5),
    )
    .await;
    assert!(got_diag, "expected real diagnostics event for v2");

    // didSave + completion request
    mgr.did_save(&info.session_id, "src/main.rs", None)
        .await
        .unwrap();
    let abs = std::fs::canonicalize(ws.path().join("src/main.rs")).unwrap();
    let uri = path_to_file_uri(&abs).unwrap();
    let comp = mgr
        .send_request(
            &info.session_id,
            "textDocument/completion",
            Some(json!({ "textDocument": { "uri": uri }, "position": { "line": 0, "character": 0 } })),
            None,
        )
        .await
        .unwrap();
    let label = comp["items"][0]["label"].as_str().unwrap();
    assert!(label.starts_with("complete_v2_"), "unexpected completion: {comp}");

    // stderr log must be captured separately from stdout protocol
    let has_stderr = events
        .lock()
        .unwrap()
        .iter()
        .any(|ev| matches!(ev, LspEvent::Log { stream, message, .. } if stream == "stderr" && message.contains("initialize")));
    assert!(has_stderr, "stderr logs should be captured separately");

    // didClose + graceful shutdown
    assert!(mgr.did_close(&info.session_id, "src/main.rs").await.unwrap());
    mgr.stop_session(&info.session_id).await.unwrap();

    assert!(
        wait_until(|| proc_dead(pid), Duration::from_secs(5)).await,
        "child process {pid} must exit after graceful shutdown"
    );
}

#[tokio::test]
async fn drops_stale_version_diagnostics_and_rejects_stale_changes() {
    let ws = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(ws.path().join("src")).unwrap();
    std::fs::write(ws.path().join("src/lib.rs"), "").unwrap();

    let events: Arc<Mutex<Vec<LspEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let mgr = LspManager::new(Arc::new(move |ev| sink.lock().unwrap().push(ev)));

    let info = mgr.start_session(start_req(ws.path(), vec![], true)).await.unwrap();
    mgr.did_open(&info.session_id, "src/lib.rs", "rust", "init").await.unwrap();
    let v2 = mgr
        .did_change(&info.session_id, "src/lib.rs", "STALE_DIAG_TEST", Some(1))
        .await
        .unwrap();
    assert_eq!(v2, 2);

    // Wait for v2 diagnostic
    let got_v2 = wait_until(
        || {
            events.lock().unwrap().iter().any(|ev| {
                matches!(ev, LspEvent::Diagnostics { version: Some(2), .. })
            })
        },
        Duration::from_secs(5),
    )
    .await;
    assert!(got_v2);

    // The server deliberately sent a version=1 diagnostic with STALE_DIAG_SHOULD_BE_DROPPED; ensure it was dropped
    let has_stale = events.lock().unwrap().iter().any(|ev| {
        matches!(
            ev,
            LspEvent::Diagnostics { diagnostics, .. }
            if diagnostics.iter().any(|d| d.message.contains("STALE_DIAG_SHOULD_BE_DROPPED"))
        )
    });
    assert!(!has_stale, "stale v1 diagnostics must never overwrite/reach subscribers");

    // Stale client change with expected_version=1 when doc is at 2 must be rejected
    assert!(
        mgr.did_change(&info.session_id, "src/lib.rs", "old", Some(1))
            .await
            .is_err()
    );

    mgr.shutdown_all().await;
}

#[tokio::test]
async fn matches_concurrent_request_ids_and_enforces_timeouts() {
    let ws = tempfile::tempdir().unwrap();
    let mgr = LspManager::new(universe_lsp::noop_emitter());
    let info = mgr.start_session(start_req(ws.path(), vec![], true)).await.unwrap();

    // Concurrent out-of-order responses
    let (r1, r2, r3) = tokio::join!(
        mgr.send_request(&info.session_id, "custom/echo", Some(json!({"tag": "slow", "delayMs": 120})), Some(5000)),
        mgr.send_request(&info.session_id, "custom/echo", Some(json!({"tag": "fast", "delayMs": 10})), Some(5000)),
        mgr.send_request(&info.session_id, "custom/echo", Some(json!({"tag": "mid", "delayMs": 50})), Some(5000)),
    );
    assert_eq!(r1.unwrap()["tag"], "slow");
    assert_eq!(r2.unwrap()["tag"], "fast");
    assert_eq!(r3.unwrap()["tag"], "mid");

    // Timeout
    let err = mgr
        .send_request(&info.session_id, "custom/hang", None, Some(150))
        .await
        .expect_err("hang request must time out");
    assert!(err.to_string().contains("timed out"), "{err}");

    mgr.shutdown_all().await;
}

#[tokio::test]
async fn handles_process_crash_gracefully_and_cleans_up_on_workspace_switch() {
    let ws1 = tempfile::tempdir().unwrap();
    let ws2 = tempfile::tempdir().unwrap();
    std::fs::write(ws1.path().join("a.rs"), "").unwrap();
    std::fs::write(ws2.path().join("b.rs"), "").unwrap();

    let events: Arc<Mutex<Vec<LspEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let mgr = LspManager::new(Arc::new(move |ev| sink.lock().unwrap().push(ev)));

    // 1. Crash test
    let s1 = mgr.start_session(start_req(ws1.path(), vec![], true)).await.unwrap();
    let pid1 = s1.pid.unwrap();
    mgr.did_open(&s1.session_id, "a.rs", "rust", "CRASH_NOW").await.unwrap();

    let crashed = wait_until(
        || {
            events.lock().unwrap().iter().any(|ev| {
                matches!(
                    ev,
                    LspEvent::Status { session }
                    if session.session_id == s1.session_id && session.state == LspSessionState::Crashed
                )
            })
        },
        Duration::from_secs(5),
    )
    .await;
    assert!(crashed, "session must transition to Crashed");
    assert!(wait_until(|| proc_dead(pid1), Duration::from_secs(5)).await);

    // Requests after crash fail cleanly without panic
    assert!(
        mgr.send_request(&s1.session_id, "custom/echo", None, Some(1000))
            .await
            .is_err()
    );

    // 2. Stubborn server ignoring `exit` + workspace switch cleanup
    let s2 = mgr
        .start_session(start_req(ws2.path(), vec!["--ignore-exit".into()], true))
        .await
        .unwrap();
    let pid2 = s2.pid.unwrap();
    assert!(!proc_dead(pid2));

    let closed = mgr.close_workspace(ws2.path()).await;
    assert_eq!(closed, 1);
    assert!(
        wait_until(|| proc_dead(pid2), Duration::from_secs(5)).await,
        "workspace switch must kill and reap stubborn LSP process {pid2}"
    );

    mgr.shutdown_all().await;
}

#[tokio::test]
async fn notification_backpressure_does_not_deadlock_docs_state() {
    let ws = tempfile::tempdir().unwrap();
    std::fs::write(ws.path().join("big.rs"), "").unwrap();

    let mgr = LspManager::new(universe_lsp::noop_emitter());
    let info = mgr
        .start_session(start_req(ws.path(), vec!["--stall-after-init".into()], true))
        .await
        .unwrap();

    mgr.did_open(&info.session_id, "big.rs", "rust", "initial")
        .await
        .unwrap();

    // Flood large changes (~128KB each) against a stalled server until pipe + bounded channel fill
    let big_payload = "x".repeat(128 * 1024);
    let mut hit_backpressure = false;
    for i in 0..80 {
        let res = mgr
            .did_change(&info.session_id, "big.rs", &format!("{big_payload}_{i}"), None)
            .await;
        if let Err(err) = res {
            assert!(err.to_string().contains("backpressure"), "{err}");
            hit_backpressure = true;
            break;
        }
    }
    assert!(hit_backpressure, "expected backpressure error when server stalls");

    // `docs` lock must NOT be deadlocked or blocked; reading document_version succeeds immediately
    let ver = tokio::time::timeout(
        Duration::from_millis(200),
        mgr.document_version(&info.session_id, "big.rs"),
    )
    .await
    .expect("document_version must not deadlock under backpressure")
    .unwrap();
    assert!(ver.is_some());

    mgr.shutdown_all().await;
}
