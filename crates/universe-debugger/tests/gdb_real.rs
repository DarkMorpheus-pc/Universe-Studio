use std::process::Command;
use std::sync::Arc;
use tokio::sync::Mutex;
use universe_debugger::{DebugManager, DebuggerEvent};

#[tokio::test]
async fn real_gdb_mi_breakpoint_hit_stack_evaluate_and_exit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = dir.path().join("main.rs");
    let bin = dir.path().join("demo_bin");
    std::fs::write(
        &src,
        "fn compute(x: i32) -> i32 { x + 7 }\nfn main() {\n    let val = compute(35);\n    println!(\"{}\", val);\n}\n",
    )
    .expect("write main.rs");

    let compile = Command::new("rustc")
        .args(["-g", "-C", "opt-level=0", "-o"])
        .arg(&bin)
        .arg(&src)
        .output()
        .expect("rustc");
    assert!(
        compile.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let events: Arc<Mutex<Vec<DebuggerEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_clone = events.clone();
    let mgr = DebugManager::new(Arc::new(move |ev| {
        if let Ok(mut guard) = ev_clone.try_lock() {
            guard.push(ev);
        }
    }));

    // Must reject unapproved launch
    let err = mgr
        .start_session(dir.path(), "demo_bin", false)
        .await
        .expect_err("unapproved gdb launch must fail");
    assert!(err.to_string().contains("userApproved=true"));

    let info = mgr
        .start_session(dir.path(), "demo_bin", true)
        .await
        .expect("start gdb");

    let bp = mgr
        .set_breakpoint(&info.session_id, "main.rs", 4)
        .await
        .expect("set breakpoint");
    assert_eq!(bp.class_name, "done");

    let run_res = mgr.run(&info.session_id).await.expect("run");
    assert_eq!(run_res.class_name, "running");

    // Wait for *stopped breakpoint-hit
    let mut hit = false;
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let guard = events.lock().await;
        if guard.iter().any(|e| matches!(e, DebuggerEvent::Stopped { reason, .. } if reason.contains("breakpoint"))) {
            hit = true;
            break;
        }
    }
    assert!(hit, "GDB did not hit breakpoint on main.rs:4");

    let frames = mgr.stack_frames(&info.session_id).await.expect("stack frames");
    assert_eq!(frames.class_name, "done");
    assert!(frames.payload.contains("main"));

    let eval_res = mgr.evaluate(&info.session_id, "val").await.expect("evaluate val");
    assert_eq!(eval_res.class_name, "done");
    assert!(eval_res.payload.contains("42"), "expected val=42, got {}", eval_res.payload);

    let cont = mgr.continue_exec(&info.session_id).await.expect("continue");
    assert_eq!(cont.class_name, "running");

    mgr.stop_session(&info.session_id).await.expect("stop");
}
