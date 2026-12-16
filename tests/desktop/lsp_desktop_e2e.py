#!/usr/bin/env python3
"""Sprint 4A: Real Tauri desktop window E2E verification for LSP Core Foundation."""
import os
import shutil
import signal
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import desktop_e2e as H  # noqa: E402

TEST_LSP = os.path.join(H.ROOT, "crates", "universe-lsp", "tests", "fixtures", "test_lsp_server.py")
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


def editor_text(s):
    raw = s.js("const e=document.querySelector('.monaco-editor .view-lines'); return e? e.innerText : null") or ""
    return raw.replace("\u00a0", " ")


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


def main():
    assert os.path.isfile(TEST_LSP), f"Missing {TEST_LSP}"
    driver = subprocess.Popen([H.DRIVER], env=H.ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()

        # 1. Create Project A
        kind, snap_a = s.invoke(
            "project_create",
            {
                "request": {
                    "name": "LspProjA",
                    "parentDir": H.PROJECTS,
                    "packageId": "com.e2e.lspa",
                    "framework": "rust-slint",
                    "stage": "stage2-native",
                    "files": [{"path": "src/main.rs", "content": "fn main() {}\n"}],
                }
            },
        )
        assert kind == "ok", snap_a
        root_a = snap_a["rootPath"]

        # 2. Unapproved LSP start must be rejected
        kind, err = s.invoke(
            "lsp_start_session",
            {
                "request": {
                    "workspaceRoot": root_a,
                    "languageId": "typescript",
                    "binary": TEST_LSP,
                    "args": [],
                    "userApproved": False,
                }
            },
        )
        R("LSP launch without userApproved=true is rejected", kind == "err", str(err))

        # 3. Start approved real test LSP session in Project A
        kind, sess1 = s.invoke(
            "lsp_start_session",
            {
                "request": {
                    "workspaceRoot": root_a,
                    "languageId": "typescript",
                    "binary": TEST_LSP,
                    "args": [],
                    "userApproved": True,
                }
            },
        )
        pid1 = sess1.get("pid") if kind == "ok" else None
        R(
            "LSP session starts real child process in Ready state",
            kind == "ok" and sess1.get("state") == "ready" and pid1 and not H.proc_dead(pid1),
            str(sess1),
        )

        # 4. Open Project A in real UI, verify LSP badge & real diagnostics via Monaco typing
        ui_ok = open_project_ui(s, root_a)
        R("UI mounts Monaco for active project", ui_ok)
        got_ready = H.wait_until(
            lambda: (badge_state(s) or {}).get("state") == "ready", 15
        )
        R("UI displays real LSP ready badge", bool(got_ready), str(badge_state(s)))

        H.wait_until(lambda: s.find(".monaco-editor textarea"), 10)
        H.wait_until(lambda: (s.click(s.find(".monaco-editor .view-lines")), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, " /* ERROR_HERE */")
        got_diag = H.wait_until(
            lambda: "(1)" in ((badge_state(s) or {}).get("text") or ""), 10
        )
        R("Typing in Monaco triggers didChange and renders real LSP diagnostic count", bool(got_diag),
          f"badge={badge_state(s)} editor={editor_text(s)!r}")
        s.screenshot(os.path.join(ART, "lsp-desktop-ready-diag.png"))

        # 5. Trigger real LSP process crash via CRASH_NOW; editor must keep working!
        s.send_keys(ta, " CRASH_NOW")
        got_crash = H.wait_until(
            lambda: (badge_state(s) or {}).get("state") == "crashed", 15
        )
        R("Unexpected LSP crash updates UI badge to crashed", bool(got_crash), str(badge_state(s)))
        R("Crashed LSP process is reaped", H.wait_until(lambda: H.proc_dead(pid1), 5), f"pid={pid1}")

        s.send_keys(ta, " AFTER_CRASH_OK")
        still_typing = H.wait_until(lambda: "AFTER_CRASH_OK" in editor_text(s), 10)
        R("Editor remains responsive and editable after LSP crash", bool(still_typing), editor_text(s)[:120])

        # 6. Start a fresh session in Project A, then switch workspace to Project B -> A's LSP must close
        kind, sess2 = s.invoke(
            "lsp_start_session",
            {
                "request": {
                    "workspaceRoot": root_a,
                    "languageId": "typescript",
                    "binary": TEST_LSP,
                    "args": [],
                    "userApproved": True,
                }
            },
        )
        pid2 = sess2.get("pid") if kind == "ok" else None
        assert pid2 and not H.proc_dead(pid2), sess2

        kind, snap_b = s.invoke(
            "project_create",
            {
                "request": {
                    "name": "LspProjB",
                    "parentDir": H.PROJECTS,
                    "packageId": "com.e2e.lspb",
                    "framework": "rust-slint",
                    "stage": "stage2-native",
                    "files": [{"path": "src/main.rs", "content": "fn main() {}\n"}],
                }
            },
        )
        assert kind == "ok", snap_b
        root_b = snap_b["rootPath"]
        R(
            "Switching workspace cleans up and terminates previous project's LSP process",
            H.wait_until(lambda: H.proc_dead(pid2), 10),
            f"pid2={pid2}",
        )

        # 7. Start an LSP session in Project B, then close the desktop app -> zero leaked LSP processes
        kind, sess3 = s.invoke(
            "lsp_start_session",
            {
                "request": {
                    "workspaceRoot": root_b,
                    "languageId": "rust",
                    "binary": TEST_LSP,
                    "args": ["--ignore-exit"],
                    "userApproved": True,
                }
            },
        )
        pid3 = sess3.get("pid") if kind == "ok" else None
        assert pid3 and not H.proc_dead(pid3), sess3

        s.close()
        s = None
        R(
            "Closing the desktop app terminates remaining (even stubborn) LSP child processes",
            H.wait_until(lambda: H.proc_dead(pid3), 10),
            f"pid3={pid3}",
        )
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
    print(f"\nLSP DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
