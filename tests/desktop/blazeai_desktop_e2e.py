#!/usr/bin/env python3
"""Stage 6: Real Tauri desktop window E2E verification for BlazeAI (Personas, Streaming, Safe Diff & Checkpoint)."""
import http.server
import json
import os
import shutil
import signal
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import desktop_e2e as H  # noqa: E402

ART = os.path.join(H.ROOT, "tests", "desktop", "artifacts")
os.makedirs(ART, exist_ok=True)
UI_URL = "http://localhost:3000/"
ROWS = []


def R(name, ok, detail=""):
    ok = bool(ok)
    ROWS.append((name, ok, detail))
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + ("" if ok else f" -- {detail}"))


def start_mock_ollama_server():
    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):
            pass

        def do_GET(self):
            if self.path == "/api/tags":
                body = json.dumps({"models": [{"name": "qwen3.5:9b"}]}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
            else:
                self.send_response(404)
                self.end_headers()

        def do_POST(self):
            length = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(length).decode("utf-8", errors="replace")
            req_json = json.loads(raw) if raw else {}
            sys_content = ""
            for m in req_json.get("messages", []):
                if m.get("role") == "system":
                    sys_content = m.get("content", "")
                    break
            has_stolas = "Stolas" in sys_content
            chunk1 = json.dumps({
                "message": {"content": f"Stolas analiz etti (persona_ctx={has_stolas}): "},
                "done": False,
            }).encode() + b"\n"
            chunk2 = json.dumps({
                "message": {
                    "content": '<<<BLAZE_EDIT path="src/App.tsx">>>\n// Stolas stream edit\nexport default function App() { return <div>Stolas</div>; }\n<<<END_BLAZE_EDIT>>>'
                },
                "done": True,
            }).encode() + b"\n"
            self.send_response(200)
            self.send_header("Content-Type", "application/x-ndjson")
            self.send_header("Content-Length", str(len(chunk1) + len(chunk2)))
            self.end_headers()
            self.wfile.write(chunk1)
            self.wfile.flush()
            time.sleep(0.05)
            self.wfile.write(chunk2)
            self.wfile.flush()

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    port = srv.server_address[1]
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    return srv, f"http://127.0.0.1:{port}"


def open_project_ui(s, root):
    s.navigate(UI_URL)
    H.wait_until(
        lambda: s.js(
            "const b=[...document.querySelectorAll('button')].find(x=>x.innerText.trim()==='Hoş Geldiniz');"
            "if(!b) return false; b.click(); return true;"
        ),
        20,
    )
    ok = H.wait_until(
        lambda: s.js(
            "const b=[...document.querySelectorAll('button')].find(x=>x.innerText.includes(arguments[0]));"
            "if(!b) return false; b.click(); return true;",
            root,
        ),
        20,
    )
    if not ok:
        raise RuntimeError(f"Recent project button not found for {root}")
    return bool(H.wait_until(lambda: s.find("[data-testid='blazeai-persona-select']"), 30))


def main():
    os.makedirs(H.TMP, exist_ok=True)
    proj_parent = os.path.join(H.TMP, "projects")
    os.makedirs(proj_parent, exist_ok=True)

    mock_srv, mock_ollama_url = start_mock_ollama_server()

    driver = subprocess.Popen(
        [H.DRIVER],
        env=H.ENV,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    s = None
    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()

        # 1. Discover Blaze AI Motion personas (Persephone, Stolas, Köz)
        kind, caps = s.invoke("blaze_motion_discover", {})
        persona_ids = [p.get("id") for p in (caps or {}).get("personas", [])] if kind == "ok" else []
        R(
            "IPC: blaze_motion_discover returns Persephone, Stolas, and Köz",
            kind == "ok" and all(x in persona_ids for x in ("persephone", "stolas", "koz")),
            str(persona_ids),
        )

        # 2. Create project & open IDE UI
        kind, created = s.invoke(
            "project_create",
            {
                "request": {
                    "name": "BlazeAiDemo",
                    "parentDir": proj_parent,
                    "packageId": "com.blaze.aidemo",
                    "framework": "react-tsx",
                    "stage": "stage1-web",
                    "files": [
                        {
                            "path": "src/App.tsx",
                            "content": "export default function App() { return <div>Init</div>; }\n",
                        }
                    ],
                }
            },
        )
        assert kind == "ok", created
        root = created["rootPath"]
        open_project_ui(s, root)

        # 3. UI renders persona selector with Persephone, Stolas, Köz
        persona_opts = s.js(
            "const sel=document.querySelector(\"[data-testid='blazeai-persona-select']\");"
            "return sel ? [...sel.options].map(o=>({v:o.value, t:o.text})) : null;"
        )
        R(
            "UI: BlazeAI Persona selector lists Persephone, Stolas, Köz",
            bool(persona_opts)
            and any(o["v"] == "persephone" for o in persona_opts)
            and any(o["v"] == "stolas" for o in persona_opts)
            and any(o["v"] == "koz" for o in persona_opts),
            str(persona_opts),
        )

        # 4. Probe local mock Ollama runtime via IPC
        kind, rt = s.invoke("blazeai_probe_runtimes", {"ollamaUrl": mock_ollama_url})
        R(
            "IPC: blazeai_probe_runtimes detects live Ollama endpoint & models",
            kind == "ok" and rt.get("ollamaOnline") is True and "qwen3.5:9b" in rt.get("ollamaModels", []),
            str(rt),
        )

        # 5. Stream chat with Stolas persona + receive blazeai://token events + edit plan
        s.js_async(
            "window.__blazeTokens = [];"
            "const I = window.__TAURI_INTERNALS__;"
            "const cb = I.transformCallback(e => window.__blazeTokens.push(e.payload));"
            "I.invoke('plugin:event|listen', {event: 'blazeai://token', target: {kind: 'Any'}, handler: cb})"
            ".then(() => done(true)).catch(e => done(String(e)));"
        )
        kind, stream_res = s.invoke(
            "blazeai_stream_chat",
            {
                "requestId": "e2e-stream-1",
                "backend": "ollama",
                "endpointUrl": mock_ollama_url,
                "model": "qwen3.5:9b",
                "personaId": "stolas",
                "permissionLevel": 2,
                "history": [],
                "prompt": "App.tsx dosyasını güncelle",
                "workspaceRoot": root,
                "workspaceContext": {
                    "projectName": "BlazeAiDemo",
                    "framework": "react-tsx",
                    "activeFilePath": "src/App.tsx",
                    "activeFileContent": "export default function App() { return <div>Init</div>; }\n",
                    "openFiles": ["src/App.tsx"],
                },
            },
        )
        toks = s.js("return window.__blazeTokens || [];")
        plan_token = (
            stream_res["proposedEdits"][0]["planToken"]
            if kind == "ok" and stream_res.get("proposedEdits")
            else None
        )
        R(
            "IPC: blazeai_stream_chat streams tokens with Stolas soul context & extracts diff plan",
            kind == "ok"
            and stream_res.get("personaId") == "stolas"
            and "persona_ctx=True" in stream_res.get("fullText", "")
            and len(toks) >= 2
            and bool(plan_token),
            f"kind={kind}, toks={len(toks)}, res={str(stream_res)[:220]}",
        )

        # 6. Security gate: permissionLevel=1 & unapproved level=2 rejected; approved level=2 writes + checkpoints
        k1, _ = s.invoke(
            "blazeai_apply_edit",
            {
                "workspaceRoot": root,
                "planToken": plan_token,
                "permissionLevel": 1,
                "userApproved": True,
            },
        )
        k2, _ = s.invoke(
            "blazeai_apply_edit",
            {
                "workspaceRoot": root,
                "planToken": plan_token,
                "permissionLevel": 2,
                "userApproved": False,
            },
        )
        k3, applied = s.invoke(
            "blazeai_apply_edit",
            {
                "workspaceRoot": root,
                "planToken": plan_token,
                "permissionLevel": 2,
                "userApproved": True,
                "checkpointLabel": "E2E Stolas Diff Onayı",
            },
        )
        disk_after = open(os.path.join(root, "src", "App.tsx"), encoding="utf-8").read()
        R(
            "Security & Persistence: Rust enforces permission/approval, creates Git checkpoint, and writes disk",
            k1 == "err"
            and k2 == "err"
            and k3 == "ok"
            and bool(applied.get("checkpointShortOid"))
            and "Stolas stream edit" in disk_after,
            f"k1={k1}, k2={k2}, k3={k3}, oid={applied.get('checkpointShortOid') if k3=='ok' else None}",
        )

        # 7. UI Flow: select Köz, trigger quick action -> Pending Diff card -> Diff modal -> Onayla -> disk + checkpoint
        koz_opt = s.find("[data-testid='blazeai-persona-select'] option[value='koz']")
        if koz_opt:
            s.click(koz_opt)
        quick_btn = H.wait_until(
            lambda: s.js(
                "return [...document.querySelectorAll('button')].find(x => (x.textContent||'').includes('Şifre giriş alanı ekle')) || null;"
            ),
            8,
        )
        if quick_btn:
            btn_id = list(quick_btn.values())[0] if isinstance(quick_btn, dict) else quick_btn
            s.click(btn_id)
        diff_btn = H.wait_until(
            lambda: s.js(
                "return [...document.querySelectorAll('button')].find(x => (x.textContent||'').includes('Diff Göster')) || null;"
            ),
            10,
        )
        approved_ui = False
        if diff_btn:
            s.click(list(diff_btn.values())[0] if isinstance(diff_btn, dict) else diff_btn)
            modal_ok = H.wait_until(lambda: s.find("#diff-modal-title"), 5)
            if modal_ok:
                approve_btn = H.wait_until(
                    lambda: s.js(
                        "const m=document.querySelector(\"[role='dialog']\");"
                        "return m ? [...m.querySelectorAll('button')].find(x => (x.textContent||'').includes('Git Checkpoint Al')) || null : null;"
                    ),
                    5,
                )
                if approve_btn:
                    s.click(list(approve_btn.values())[0] if isinstance(approve_btn, dict) else approve_btn)
                    approved_ui = True
        disk_pwd = H.wait_until(
            lambda: "password_input" in open(os.path.join(root, "src", "App.tsx"), encoding="utf-8").read(),
            10,
        )
        R(
            "UI: Köz persona quick prompt -> Diff modal -> Onayla persists password_input to disk",
            bool(approved_ui) and bool(disk_pwd),
            f"diff_btn={bool(diff_btn)}, approved_ui={approved_ui}, disk_pwd={disk_pwd}",
        )
        s.screenshot(os.path.join(ART, "blazeai-stage6.png"))
    finally:
        mock_srv.shutdown()
        if s:
            s.close()
        driver.send_signal(signal.SIGTERM)
        try:
            driver.wait(timeout=10)
        except Exception:
            driver.kill()
        shutil.rmtree(H.TMP, ignore_errors=True)

    failed = [r for r in ROWS if not r[1]]
    print(f"\nBLAZEAI DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
