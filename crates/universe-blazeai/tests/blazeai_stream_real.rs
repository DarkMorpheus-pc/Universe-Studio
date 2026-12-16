use std::sync::{
    Arc,
    atomic::AtomicBool,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use universe_blazeai::{
    BlazeEditPlanStore, ChatMessage, LlmBackendKind, WorkspaceContextInput,
    build_context_system_prompt, discover_personas, extract_edit_proposals, probe_llm_runtimes,
    read_non_secret_memory_context, select_persona, stream_chat_completion,
};

async fn spawn_fake_llm_server(body_chunks: Vec<String>, content_type: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let chunks = body_chunks.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("GET /api/tags") {
                    let body = r#"{"models":[{"name":"qwen3.5:9b"}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    return;
                }
                if req.starts_with("GET /v1/models") {
                    let body = r#"{"data":[{"id":"local-llamacpp"}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    return;
                }

                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(header.as_bytes()).await;
                for c in chunks {
                    let frame = format!("{:x}\r\n{}\r\n", c.len(), c);
                    let _ = sock.write_all(frame.as_bytes()).await;
                    let _ = sock.flush().await;
                }
                let _ = sock.write_all(b"0\r\n\r\n").await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn streams_ollama_ndjson_with_persona_context_and_applies_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).expect("mkdir");
    std::fs::write(root.join("src/App.tsx"), "export const v = 1;\n").expect("write");
    universe_git::init_repository(root).expect("git init");
    universe_git::create_initial_commit(root, "init").expect("commit");

    let ollama_url = spawn_fake_llm_server(
        vec![
            "{\"message\":{\"content\":\"Merhaba, \"},\"done\":false}\n".into(),
            "{\"message\":{\"content\":\"<<<BLAZE_EDIT path=\\\"src/App.tsx\\\">>>\\nexport const v = 42;\\n<<<END_BLAZE_EDIT>>>\"},\"done\":true}\n".into(),
        ],
        "application/x-ndjson",
    )
    .await;

    let status = probe_llm_runtimes(Some(&ollama_url), Some("http://127.0.0.1:1")).await;
    assert!(status.ollama_online);
    assert_eq!(status.ollama_models, vec!["qwen3.5:9b"]);
    assert!(!status.llamacpp_online);

    let personas = discover_personas(root);
    let persephone = select_persona(&personas, Some("persephone")).expect("persephone");
    let mem = read_non_secret_memory_context(root);
    let sys_prompt = build_context_system_prompt(
        Some(persephone),
        &mem,
        &WorkspaceContextInput {
            project_name: "Demo".into(),
            framework: "react-tsx".into(),
            active_file_path: Some("src/App.tsx".into()),
            active_file_content: Some("export const v = 1;\n".into()),
            open_files: vec!["src/App.tsx".into()],
            selected_node_summary: None,
            diagnostics_summary: None,
        },
        2,
    );
    assert!(sys_prompt.contains("Persephone"));

    let (tx, mut rx) = mpsc::channel(16);
    let full = stream_chat_completion(
        LlmBackendKind::Ollama,
        &ollama_url,
        "qwen3.5:9b",
        vec![
            ChatMessage {
                role: "system".into(),
                content: sys_prompt,
            },
            ChatMessage {
                role: "user".into(),
                content: "v'yi 42 yap".into(),
            },
        ],
        "req-1".into(),
        "persephone".into(),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await
    .expect("stream");

    let mut events = Vec::new();
    while let Some(ev) = rx.recv().await {
        let done = ev.done;
        events.push(ev);
        if done {
            break;
        }
    }
    assert!(events.len() >= 2);
    let proposals = extract_edit_proposals(&full);
    assert_eq!(proposals.len(), 1);

    let store = BlazeEditPlanStore::default();
    let plan = store
        .plan_edit(
            root,
            &proposals[0].0,
            proposals[0].1.clone(),
            "Stream proposal".into(),
            "qwen3.5:9b".into(),
            "persephone".into(),
        )
        .expect("plan");
    let applied = store
        .apply_edit(root, &plan.plan_token, 2, true, None)
        .expect("apply");
    assert!(applied.checkpoint_short_oid.is_some());
    assert_eq!(
        std::fs::read_to_string(root.join("src/App.tsx")).unwrap(),
        "export const v = 42;\n"
    );
}

#[tokio::test]
async fn streams_llamacpp_sse_tokens() {
    let llamacpp_url = spawn_fake_llm_server(
        vec![
            "data: {\"choices\":[{\"delta\":{\"content\":\"Köz \"},\"finish_reason\":null}]}\n\n".into(),
            "data: {\"choices\":[{\"delta\":{\"content\":\"hazır!\"},\"finish_reason\":\"stop\"}]}\n\n".into(),
            "data: [DONE]\n\n".into(),
        ],
        "text/event-stream",
    )
    .await;

    let (tx, mut rx) = mpsc::channel(8);
    let full = stream_chat_completion(
        LlmBackendKind::LlamaCpp,
        &llamacpp_url,
        "local-llamacpp",
        vec![ChatMessage {
            role: "user".into(),
            content: "selam".into(),
        }],
        "req-2".into(),
        "koz".into(),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await
    .expect("stream llamacpp");

    assert_eq!(full, "Köz hazır!");
    let mut saw_done = false;
    while let Some(ev) = rx.recv().await {
        if ev.done {
            saw_done = true;
            break;
        }
    }
    assert!(saw_done);
}
