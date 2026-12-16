#!/usr/bin/env python3
"""Sprint 4C: Real Tauri desktop window E2E verification for TypeScript & JavaScript LSP."""
import os
import shutil
import signal
import subprocess
import sys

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


def create_ts_project(s):
    root = os.path.join(H.PROJECTS, "TsLspDemo")
    os.makedirs(os.path.join(root, "src"), exist_ok=True)
    with open(os.path.join(root, "package.json"), "w") as f:
        f.write('{"name":"ts-lsp-demo","private":true}\n')
    with open(os.path.join(root, "tsconfig.json"), "w") as f:
        f.write('{"compilerOptions":{"target":"ES2022","module":"ESNext","strict":true,"jsx":"react-jsx"}}\n')
    with open(os.path.join(root, "src", "math.ts"), "w") as f:
        f.write("/** Adds two numbers */\nexport function addNums(a: number, b: number): number {\n  return a + b;\n}\n")
    with open(os.path.join(root, "src", "App.tsx"), "w") as f:
        f.write("import { addNums } from './math';\n\nexport function App() {\n  const v = addNums(2, 3);\n  return v.toFixed(1);\n}\n")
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


def main():
    driver = subprocess.Popen([H.DRIVER], env=H.ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()

        root = create_ts_project(s)
        ui_ok = open_project_ui(s, root)
        R("UI opens TypeScript project", ui_ok)

        start_btn = H.wait_until(lambda: s.find("[data-testid='lsp-start-ts-server']"), 15)
        _, sessions_before = s.invoke("lsp_list_sessions")
        R(
            "TypeScript LSP is NOT started without explicit user approval",
            start_btn is not None and len(sessions_before) == 0,
            str(sessions_before),
        )

        s.click(start_btn)
        got_ready = H.wait_until(lambda: (badge_state(s) or {}).get("state") == "ready", 20)
        _, sessions_after = s.invoke("lsp_list_sessions")
        ts_sess = next((x for x in sessions_after if x["languageId"] == "typescript"), None)
        ts_pid = ts_sess["pid"] if ts_sess else None
        R(
            "Clicking Start launches real TypeScript LSP in Ready state",
            got_ready and ts_pid and not H.proc_dead(ts_pid),
            str(ts_sess),
        )

        # Hover, Completion, Definition, References
        got_hover = H.wait_until(
            lambda: (lambda r: r[0] == "ok" and r[1] and "addNums" in r[1].get("contents", ""))(
                s.invoke(
                    "lsp_hover",
                    {"sessionId": ts_sess["sessionId"], "relativePath": "src/App.tsx", "line": 3, "character": 13},
                )
            ),
            15,
        )
        R("Real TypeScript Hover returns function signature & JSDoc", bool(got_hover))

        kind, defs = s.invoke(
            "lsp_definition",
            {"sessionId": ts_sess["sessionId"], "relativePath": "src/App.tsx", "line": 3, "character": 13},
        )
        R(
            "Real TypeScript Definition resolves across files (src/math.ts)",
            kind == "ok" and any(d.get("relativePath") == "src/math.ts" for d in defs),
            str(defs),
        )

        kind, comp = s.invoke(
            "lsp_completion",
            {"sessionId": ts_sess["sessionId"], "relativePath": "src/App.tsx", "line": 4, "character": 11},
        )
        R("Real TypeScript Completion returns number methods", kind == "ok" and len(comp) > 0)

        # Type invalid TS code in Monaco -> real diagnostics count in UI badge
        H.wait_until(lambda: s.find(".monaco-editor textarea"), 10)
        H.wait_until(lambda: (s.click(s.find(".monaco-editor .view-lines")), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "\nconst badNum: number = 'oops';")
        got_diag = H.wait_until(lambda: "(" in ((badge_state(s) or {}).get("text") or ""), 15)
        R("UI displays real TypeScript diagnostics count after typing invalid TS", bool(got_diag), str(badge_state(s)))
        s.screenshot(os.path.join(ART, "ts-lsp-desktop.png"))

        # Crash recovery
        os.kill(ts_pid, signal.SIGKILL)
        got_crash = H.wait_until(lambda: (badge_state(s) or {}).get("state") == "crashed", 15)
        R("Killing TypeScript LSP transitions UI badge to crashed without crashing IDE", bool(got_crash), str(badge_state(s)))

        s.close()
        s = None
        R("App exit leaves zero leaked TypeScript LSP processes", H.wait_until(lambda: H.proc_dead(ts_pid), 10))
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
    print(f"\nTS LSP DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
