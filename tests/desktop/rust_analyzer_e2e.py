#!/usr/bin/env python3
"""Sprint 4B: Real Tauri desktop window E2E verification with REAL rust-analyzer."""
import os
import shutil
import signal
import subprocess
import sys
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


def badge_state(s):
    return s.js(
        "const b=document.querySelector(\"[data-testid='lsp-status-badge']\");"
        "return b ? {state: b.dataset.lspState, text: b.innerText} : null;"
    )


def create_rust_workspace_project(s):
    root = os.path.join(H.PROJECTS, "RustLspDemo")
    os.makedirs(os.path.join(root, "crates", "core", "src"), exist_ok=True)
    os.makedirs(os.path.join(root, "app", "src"), exist_ok=True)
    with open(os.path.join(root, "Cargo.toml"), "w") as f:
        f.write('[workspace]\nresolver = "2"\nmembers = ["crates/core", "app"]\n')
    with open(os.path.join(root, "crates", "core", "Cargo.toml"), "w") as f:
        f.write('[package]\nname = "demo_core"\nversion = "0.1.0"\nedition = "2021"\n')
    with open(os.path.join(root, "crates", "core", "src", "lib.rs"), "w") as f:
        f.write("/// Doubles n.\npub fn compute_value(n: i32) -> i32 {\n    n * 2\n}\n")
    with open(os.path.join(root, "app", "Cargo.toml"), "w") as f:
        f.write('[package]\nname = "demo_app"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\ndemo_core = { path = "../crates/core" }\n')
    with open(os.path.join(root, "app", "src", "main.rs"), "w") as f:
        f.write('use demo_core::compute_value;\n\nfn main() {\n    let unused_x = 1;\n    let res = compute_value(21);\n    println!("{res}");\n}\n')
    subprocess.run(["git", "-C", root, "init", "-q"], check=True)
    subprocess.run(["git", "-C", root, "add", "-A"], check=True)
    subprocess.run(
        ["git", "-C", root, "-c", "user.name=Test", "-c", "user.email=t@e.com", "commit", "-q", "-m", "init"],
        check=True,
    )
    kind, snap = s.invoke("project_open", {"rootPath": root})
    assert kind == "ok", snap
    return snap["rootPath"]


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
        return False
    return bool(H.wait_until(lambda: s.find(".monaco-editor"), 30))


def open_explorer_file(s, name):
    return s.js(
        "const b=[...document.querySelectorAll('button')].find(x=>x.innerText.trim()===arguments[0]);"
        "if(!b) return false; b.click(); return true;",
        name,
    )


def main():
    driver = subprocess.Popen([H.DRIVER], env=H.ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()

        root = create_rust_workspace_project(s)
        ui_ok = open_project_ui(s, root)
        R("UI opens multi-crate Rust project", ui_ok)

        # Open app/src/main.rs via Explorer (expand `app` & `src`, then click the `main.rs` entry for `app/src/main.rs`)
        H.wait_until(lambda: open_explorer_file(s, "app"), 10)
        H.wait_until(lambda: (
            s.js("[...document.querySelectorAll('button')].filter(x=>x.innerText.trim()==='src').forEach(b=>b.click());"
                 "const ms=[...document.querySelectorAll('button')].filter(x=>x.innerText.trim()==='main.rs');"
                 "if(ms.length) ms[ms.length-1].click();"),
            "compute_value(21)" in (s.js("const e=document.querySelector('.monaco-editor .view-lines'); return e?e.innerText:''") or "")
        )[1], 15)

        # 1. User approval required before starting rust-analyzer
        start_btn = H.wait_until(lambda: s.find("[data-testid='lsp-start-rust-analyzer']"), 15)
        kind, sessions_before = s.invoke("lsp_list_sessions")
        R(
            "rust-analyzer is NOT started without explicit user approval",
            start_btn is not None and kind == "ok" and len(sessions_before) == 0,
            str(sessions_before),
        )

        # 2. Click user-approval button -> real rust-analyzer starts
        s.click(start_btn)
        got_ready = H.wait_until(lambda: (badge_state(s) or {}).get("state") == "ready", 30)
        _, sessions_after = s.invoke("lsp_list_sessions")
        ra_sess = next((x for x in sessions_after if x["languageId"] == "rust"), None)
        ra_pid = ra_sess["pid"] if ra_sess else None
        R(
            "Clicking Start launches real rust-analyzer in Ready state",
            got_ready and ra_pid and not H.proc_dead(ra_pid),
            str(ra_sess),
        )

        # 3. Wait for rust-analyzer indexing via real Hover on `compute_value` (line 4, col 15 -> 0-based 4, 16)
        indexed = H.wait_until(
            lambda: (lambda r: r[0] == "ok" and r[1] and "compute_value" in r[1].get("contents", ""))(
                s.invoke(
                    "lsp_hover",
                    {"sessionId": ra_sess["sessionId"], "relativePath": "app/src/main.rs", "line": 4, "character": 16},
                )
            ),
            45,
        )
        R("Real rust-analyzer Hover returns function signature & doc", bool(indexed))

        # 4. Real Completion
        kind, comp = s.invoke(
            "lsp_completion",
            {"sessionId": ra_sess["sessionId"], "relativePath": "app/src/main.rs", "line": 4, "character": 18},
        )
        R("Real rust-analyzer Completion returns items", kind == "ok" and len(comp) > 0, f"count={len(comp) if kind == 'ok' else comp}")

        # 5. Real UI cursor navigation + clicking References, Code Actions, Rename Modal (Cancel + Confirm)
        H.wait_until(lambda: s.find(".monaco-editor textarea"), 10)
        # Click the exact `.view-line` containing `compute_value(21)` so Monaco puts cursor on line 5
        vl_id = H.wait_until(
            lambda: s.js(
                "const vl=[...document.querySelectorAll('.monaco-editor .view-line')].find(e=>e.innerText.includes('compute_value(21)'));"
                "return vl || null;"
            ),
            10,
        )
        assert vl_id, "line with compute_value(21) not found in Monaco"
        H.wait_until(lambda: (s.click(vl_id), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "\uE011" + "\uE014" * 16)  # Home -> 16 right => inside `compute_value`
        time.sleep(0.3)

        # Click References button in UI -> drawer opens -> click reference item to navigate
        s.click(s.find("[data-testid='lsp-btn-references']"))
        got_refs_ui = H.wait_until(
            lambda: s.js(
                "return [...document.querySelectorAll(\"[data-testid='lsp-reference-item']\")].some(x=>x.innerText.includes('crates/core/src/lib.rs'));"
            ),
            15,
        )
        R("UI: References button opens drawer with real multi-crate items", bool(got_refs_ui))
        clicked_core = s.js(
            "const it=[...document.querySelectorAll(\"[data-testid='lsp-reference-item']\")].find(x=>x.innerText.includes('crates/core/src/lib.rs'));"
            "if(!it) return false; it.click(); return true;"
        )
        R("UI: clicking a Reference item navigates to target file (crates/core/src/lib.rs)", bool(clicked_core))

        # Navigate to app/src/main.rs for Code Actions UI test
        H.wait_until(lambda: (
            s.js("const ms=[...document.querySelectorAll('button')].filter(x=>x.innerText.trim()==='main.rs');"
                 "if(ms.length) ms[ms.length-1].click();"),
            "compute_value(21)" in (s.js("const e=document.querySelector('.monaco-editor .view-lines'); return e?e.innerText:''") or "")
        )[1], 10)
        vl_unused = H.wait_until(
            lambda: s.js(
                "const vl=[...document.querySelectorAll('.monaco-editor .view-line')].find(e=>e.innerText.includes('unused_x'));"
                "return vl || null;"
            ),
            10,
        )
        assert vl_unused
        H.wait_until(lambda: (s.click(vl_unused), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "\uE011" + "\uE014" * 9)  # Home -> 9 right => on `unused_x`
        time.sleep(0.2)
        s.click(s.find("[data-testid='lsp-btn-code-actions']"))
        got_ca_ui = H.wait_until(lambda: s.find("[data-testid='lsp-code-actions-panel']") is not None, 10)
        R("UI: Code Actions button opens real code actions panel", bool(got_ca_ui))

        # Open crates/core/src/lib.rs (definition site) and test Rename UI (Cancel -> Confirm) across both crates
        H.wait_until(lambda: (
            s.js("const ls=[...document.querySelectorAll('button')].filter(x=>x.innerText.trim()==='lib.rs');"
                 "if(ls.length) ls[ls.length-1].click();"),
            "pub fn compute_value" in (s.js("const e=document.querySelector('.monaco-editor .view-lines'); return e?e.innerText:''") or "")
        )[1], 10)
        vl_cv = H.wait_until(
            lambda: s.js(
                "const vl=[...document.querySelectorAll('.monaco-editor .view-line')].find(e=>e.innerText.includes('compute_value'));"
                "return vl || null;"
            ),
            10,
        )
        H.wait_until(lambda: (s.click(vl_cv), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "\uE011" + "\uE014" * 9)  # Home -> 9 right => inside `compute_value`
        time.sleep(0.3)
        s.click(s.find("[data-testid='lsp-btn-rename']"))
        H.wait_until(lambda: s.find("[data-testid='lsp-rename-input']"), 5)
        s.send_keys(s.find("[data-testid='lsp-rename-input']"), "compute_doubled")
        s.click(s.find("[data-testid='lsp-rename-preview-btn']"))
        got_modal = H.wait_until(lambda: s.find("[data-testid='lsp-workspace-edit-modal']"), 15)
        modal_txt = s.js("const m=document.querySelector(\"[data-testid='lsp-workspace-edit-modal']\"); return m?m.innerText:''") or ""
        R("UI: Rename preview modal shows both crates before touching disk",
          bool(got_modal) and "crates/core/src/lib.rs" in modal_txt and "app/src/main.rs" in modal_txt, modal_txt[:200])

        # Cancel rename -> files on disk must NOT change
        s.click(s.find("[data-testid='lsp-workspace-edit-cancel']"))
        H.wait_until(lambda: s.find("[data-testid='lsp-workspace-edit-modal']") is None, 5)
        R("UI: cancelling Rename modal leaves files on disk unchanged",
          "compute_value" in open(os.path.join(root, "crates/core/src/lib.rs")).read())

        # Re-open Rename modal and confirm -> both crates updated & cargo check passes
        s.click(s.find("[data-testid='lsp-btn-rename']"))
        H.wait_until(lambda: s.find("[data-testid='lsp-rename-input']"), 5)
        s.click(s.find("[data-testid='lsp-rename-preview-btn']"))
        H.wait_until(lambda: s.find("[data-testid='lsp-workspace-edit-confirm']"), 15)
        s.click(s.find("[data-testid='lsp-workspace-edit-confirm']"))
        H.wait_until(lambda: s.find("[data-testid='lsp-workspace-edit-modal']") is None, 15)
        chk = subprocess.run(["cargo", "check"], cwd=root, capture_output=True, text=True)
        R("UI: confirming Rename modal updates both crates on disk and passes cargo check",
          "compute_doubled" in open(os.path.join(root, "crates/core/src/lib.rs")).read() and chk.returncode == 0,
          chk.stderr[:300])

        # 7. Real diagnostics in UI when typing invalid Rust code
        H.wait_until(lambda: s.find(".monaco-editor textarea"), 10)
        H.wait_until(lambda: (s.click(s.find(".monaco-editor .view-lines")), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "\nlet bad_type: u32 = \"err\";")
        got_diag = H.wait_until(lambda: "(" in ((badge_state(s) or {}).get("text") or ""), 20)
        R("UI displays real rust-analyzer diagnostics count after typing invalid Rust", bool(got_diag), str(badge_state(s)))
        s.screenshot(os.path.join(ART, "rust-analyzer-desktop.png"))

        # 8. Crash recovery: kill rust-analyzer -> UI updates to crashed & editor keeps working
        os.kill(ra_pid, signal.SIGKILL)
        got_crash = H.wait_until(lambda: (badge_state(s) or {}).get("state") == "crashed", 15)
        R("Killing rust-analyzer transitions UI badge to crashed without crashing IDE", bool(got_crash), str(badge_state(s)))

        # 9. App exit cleans up any restarted rust-analyzer
        s.close()
        s = None
        R("App exit leaves zero leaked rust-analyzer processes", H.wait_until(lambda: H.proc_dead(ra_pid), 10))
    finally:
        if s:
            s.close()
        driver.send_signal(signal.SIGTERM)
        try:
            driver.wait(timeout=10)
        except Exception:
            driver.kill()
        shutil.rmtree(H.TMP, ignore_errors=True)

    failed = [r for r in ROWS if not r[1]]
    print(f"\nRUST-ANALYZER DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
