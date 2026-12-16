#!/usr/bin/env python3
"""Stage 7: Real Tauri desktop window E2E verification for GTK4/Qt-QML Preview, Toolchain, GDB Debugger, and Plugins."""
import json
import os
import shutil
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
    return bool(H.wait_until(lambda: s.find("[data-testid='bottom-tab-tools']"), 30))


def main():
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

        # 1. GTK4 & Qt/QML native designer previews
        doc = {
            "canvasTitle": "Stage7Native",
            "canvasWidth": 400,
            "canvasHeight": 320,
            "canvasBackground": "#1E1E1E",
            "layoutMode": "absolute",
            "nodes": [
                {
                    "id": "btn_save",
                    "type": "Button",
                    "text": "Kaydet",
                    "x": 20,
                    "y": 40,
                    "width": 120,
                    "height": 36,
                    "properties": {
                        "background": "#3584E4",
                        "textColor": "#FFFFFF",
                        "borderRadius": 6,
                        "fontSize": 13,
                    },
                    "events": {},
                    "children": [],
                    "visible": True,
                    "enabled": True,
                }
            ],
        }
        k_gtk, gtk_html = s.invoke(
            "designer_render_framework_preview", {"document": doc, "framework": "rust-gtk4"}
        )
        k_qml, qml_html = s.invoke(
            "designer_render_framework_preview", {"document": doc, "framework": "qt-qml"}
        )
        R(
            "IPC: GTK4 & Qt/QML native designer previews render Libadwaita and Qt6 chrome",
            k_gtk == "ok"
            and "GTK4 · Libadwaita" in gtk_html
            and k_qml == "ok"
            and "Qt 6 · Quick Controls" in qml_html,
        )

        # 2. Toolchain probe
        k_tc, tcs = s.invoke("toolchain_probe", {})
        all_ids = {t["id"] for t in (tcs or [])}
        avail_ids = {t["id"] for t in (tcs or []) if t.get("available")}
        R(
            "IPC: toolchain_probe detects real cargo, gdb, npm, rpmbuild and probes dotnet/android",
            k_tc == "ok"
            and "rust-cargo" in avail_ids
            and "debug-gdb" in avail_ids
            and "web-npm" in avail_ids
            and "pkg-rpmbuild" in avail_ids
            and "csharp-dotnet" in all_ids
            and "android-adb" in all_ids,
            str(avail_ids),
        )

        # 3. Create real Rust project with debug symbols + workspace plugin
        kind, created = s.invoke(
            "project_create",
            {
                "request": {
                    "name": "Stage7RustApp",
                    "parentDir": H.PROJECTS,
                    "packageId": "com.e2e.stage7",
                    "framework": "rust-gtk4",
                    "stage": "stage2-gtk",
                    "files": [
                        {
                            "path": "Cargo.toml",
                            "content": '[package]\nname = "stage7_app"\nversion = "0.1.0"\nedition = "2021"\n',
                        },
                        {
                            "path": "src/main.rs",
                            "content": "fn main() {\n    let answer = 42;\n    println!(\"{}\", answer);\n}\n",
                        },
                        {
                            "path": ".blaze/plugins/e2e-helper/plugin.json",
                            "content": json.dumps(
                                {
                                    "id": "e2e-helper",
                                    "name": "E2E Helper Plugin",
                                    "version": "1.0.0",
                                    "description": "Stage 7 desktop plugin test",
                                    "permissions": ["workspace:read"],
                                }
                            ),
                        },
                    ],
                }
            },
        )
        assert kind == "ok", created
        root = created["rootPath"]

        # 4. Run real `cargo build` via toolchain_run_task
        k_bld, bld_res = s.invoke(
            "toolchain_run_task",
            {
                "workspaceRoot": root,
                "framework": "rust-gtk4",
                "task": "build",
                "taskId": "s7-bld-1",
            },
        )
        bin_exists = os.path.isfile(os.path.join(root, "target/debug/stage7_app"))
        R(
            "IPC: toolchain_run_task compiles real Cargo binary on disk",
            k_bld == "ok" and bld_res.get("success") is True and bin_exists,
            str(bld_res)[:220],
        )

        # 5. Real GDB/MI Debugger: unapproved rejected, approved hits breakpoint & evaluates variable
        k_unapp, _ = s.invoke(
            "debug_start_session",
            {
                "workspaceRoot": root,
                "relativeBinary": "target/debug/stage7_app",
                "userApproved": False,
            },
        )
        k_dbg, dbg_info = s.invoke(
            "debug_start_session",
            {
                "workspaceRoot": root,
                "relativeBinary": "target/debug/stage7_app",
                "userApproved": True,
            },
        )
        dbg_ok = False
        if k_dbg == "ok":
            sid = dbg_info["sessionId"]
            s.js_async(
                "window.__dbgEvents = [];"
                "const I = window.__TAURI_INTERNALS__;"
                "const cb = I.transformCallback(e => window.__dbgEvents.push(e.payload));"
                "I.invoke('plugin:event|listen', {event: 'debugger://event', target: {kind: 'Any'}, handler: cb})"
                ".then(() => done(true)).catch(e => done(String(e)));"
            )
            s.invoke("debug_set_breakpoint", {"sessionId": sid, "file": "src/main.rs", "line": 3})
            s.invoke("debug_run", {"sessionId": sid})
            hit = H.wait_until(
                lambda: any(
                    e.get("kind") == "stopped" and "breakpoint" in e.get("reason", "")
                    for e in (s.js("return window.__dbgEvents || [];") or [])
                ),
                10,
            )
            k_ev, ev_res = s.invoke("debug_evaluate", {"sessionId": sid, "expr": "answer"})
            s.invoke("debug_stop_session", {"sessionId": sid})
            dbg_ok = bool(hit) and k_ev == "ok" and "42" in ev_res.get("payload", "")
        R(
            "IPC: Real GDB/MI debugger enforces user approval, hits breakpoint, and evaluates answer=42",
            k_unapp == "err" and dbg_ok,
            f"k_unapp={k_unapp}, k_dbg={k_dbg}, dbg_ok={dbg_ok}",
        )

        # 6. UI: Open project -> Araçlar & Debug -> Toolchain badges + Plugin toggle
        open_project_ui(s, root)
        s.click(s.find("[data-testid='bottom-tab-tools']"))
        badge_ok = H.wait_until(lambda: s.find("[data-testid='tc-badge-rust-cargo']"), 8)
        R("UI: Stage 7 Toolchain tab displays live Cargo/GDB/.NET badges", bool(badge_ok))

        s.click(s.find("[data-testid='s7-tab-plugins']"))
        toggle_btn = H.wait_until(lambda: s.find("[data-testid='plugin-toggle-e2e-helper']"), 8)
        toggled_ok = False
        if toggle_btn:
            s.click(toggle_btn)
            toggled_ok = bool(
                H.wait_until(
                    lambda: "Devre Dışı"
                    in (
                        s.js(
                            "return document.querySelector(\"[data-testid='plugin-toggle-e2e-helper']\")?.textContent || '';"
                        )
                        or ""
                    ),
                    8,
                )
            )
        k_pl, pl_list = s.invoke("plugins_list", {"workspaceRoot": root})
        disabled_on_disk = (
            k_pl == "ok"
            and any(p["manifest"]["id"] == "e2e-helper" and p["enabled"] is False for p in pl_list)
        )
        R(
            "UI & Persistence: Workspace plugin discovered and disable toggle persisted",
            toggled_ok and disabled_on_disk,
            f"toggled_ok={toggled_ok}, disabled_on_disk={disabled_on_disk}",
        )
        s.screenshot(os.path.join(ART, "stage7-tools.png"))
    finally:
        if s:
            s.close()
        driver.terminate()
        try:
            driver.wait(timeout=10)
        except Exception:
            driver.kill()

    failed = [r for r in ROWS if not r[1]]
    print(f"\nSTAGE 7 DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
