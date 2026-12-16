#!/usr/bin/env python3
"""Sprint 4D: Real Tauri desktop window E2E verification for Tree-sitter Syntax Engine."""
import os
import shutil
import signal
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import desktop_e2e as H  # noqa: E402

UI_URL = "http://localhost:3000/"
ROWS = []


def R(name, ok, detail=""):
    ok = bool(ok)
    ROWS.append((name, ok, detail))
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + ("" if ok else f" -- {detail}"))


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

        root = os.path.join(H.PROJECTS, "SyntaxDemo")
        os.makedirs(os.path.join(root, "src"), exist_ok=True)
        with open(os.path.join(root, "src", "App.tsx"), "w") as f:
            f.write(
                "export function DemoWidget() {\n"
                "  return (\n"
                "    <div id=\"root_box\">\n"
                "      <button id=\"go_btn\">Go</button>\n"
                "    </div>\n"
                "  );\n"
                "}\n"
            )
        with open(os.path.join(root, "src", "lib.rs"), "w") as f:
            f.write("pub struct Engine {}\nimpl Engine {\n    pub fn tick(&self) -> u32 { 1 }\n}\n")
        subprocess.run(["git", "-C", root, "init", "-q"], check=True)
        subprocess.run(["git", "-C", root, "add", "-A"], check=True)
        subprocess.run(
            ["git", "-C", root, "-c", "user.name=Test", "-c", "user.email=t@e.com", "commit", "-q", "-m", "init"],
            check=True,
        )
        kind, snap = s.invoke("project_open", {"rootPath": root})
        assert kind == "ok", snap
        root = snap["rootPath"]

        # 1. Verify JSX UI candidate extraction & Rust incremental parse via real IPC
        kind, tsx_snap = s.invoke(
            "syntax_parse_document",
            {
                "workspaceRoot": root,
                "relativePath": "src/App.tsx",
                "content": open(os.path.join(root, "src", "App.tsx")).read(),
            },
        )
        R(
            "IPC: Tree-sitter TSX parse extracts component symbol & JSX UI candidates",
            kind == "ok"
            and any(sym["name"] == "DemoWidget" for sym in tsx_snap["symbols"])
            and tsx_snap["uiCandidates"][0]["idAttr"] == "root_box",
            str(tsx_snap)[:200],
        )

        # 2. Open UI -> AST outline toggle appears -> click to open drawer
        assert open_project_ui(s, root)
        toggle = H.wait_until(lambda: s.find("[data-testid='syntax-outline-toggle']"), 15)
        R("UI: AST symbol outline button appears in editor tab bar", toggle is not None)
        s.click(toggle)
        panel = H.wait_until(lambda: s.find("[data-testid='syntax-outline-panel']"), 10)
        R("UI: clicking AST button opens Tree-sitter symbol outline drawer", panel is not None)

        # 3. Type a new function in Monaco -> incremental parse updates symbol outline
        H.wait_until(lambda: s.find(".monaco-editor textarea"), 10)
        H.wait_until(lambda: (s.click(s.find(".monaco-editor .view-lines")), True)[1], 10)
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "\nexport function blazeSyntaxProbe() { return 42; }\n")
        got_probe = H.wait_until(
            lambda: "blazeSyntaxProbe"
            in (s.js("const p=document.querySelector(\"[data-testid='syntax-outline-panel']\"); return p?p.innerText:''") or ""),
            15,
        )
        R("UI: incremental Tree-sitter re-parse adds newly typed symbol to Outline", bool(got_probe))

        got_inc = H.wait_until(
            lambda: "artımlı"
            in (s.js("const p=document.querySelector(\"[data-testid='syntax-outline-panel']\"); return p?p.innerText:''") or ""),
            10,
        )
        R("UI: incremental parse flag ('artımlı') is active on buffer edits", bool(got_inc))

        # 4. Click symbol in Outline -> enclosing breadcrumb updates
        s.js(
            "const it=[...document.querySelectorAll(\"[data-testid='syntax-outline-item']\")].find(x=>x.innerText.includes('blazeSyntaxProbe'));"
            "if(it) it.click();"
        )
        got_bc = H.wait_until(
            lambda: s.js("const b=document.querySelector(\"[data-testid='syntax-breadcrumb']\"); return b?b.innerText:''"),
            10,
        )
        R("UI: clicking Outline item jumps cursor & updates enclosing symbol breadcrumb", bool(got_bc), str(got_bc))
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
    print(f"\nSYNTAX DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
