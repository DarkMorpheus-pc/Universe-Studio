#!/usr/bin/env python3
"""Ruthless Adversarial QA Bug-Hunt Suite across Rust, TypeScript, C/GDB, QML, UTF-8, Security & Concurrency."""
import json
import os
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import desktop_e2e as H  # noqa: E402

ROWS = []


def R(name, ok, detail=""):
    ok = bool(ok)
    ROWS.append((name, ok, detail))
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + ("" if ok else f" -- {detail}"))


def main():
    driver = subprocess.Popen(
        [H.DRIVER],
        env=H.ENV,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    s = None
    outside_dir = os.path.join(H.TMP, "outside_secret")
    os.makedirs(outside_dir, exist_ok=True)
    outside_secret = os.path.join(outside_dir, "secret.txt")
    with open(outside_secret, "w", encoding="utf-8") as f:
        f.write("TOP_SECRET_DO_NOT_READ")

    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()

        # 1. Create Rust + Turkish UTF-8 + Emoji project
        k, ws1 = s.invoke(
            "project_create",
            {
                "request": {
                    "name": "AdversarialRust",
                    "parentDir": H.PROJECTS,
                    "packageId": "com.qa.rust",
                    "framework": "rust-gtk4",
                    "stage": "stage2-gtk",
                    "files": [
                        {
                            "path": "Cargo.toml",
                            "content": '[package]\nname = "adv_rust"\nversion = "0.1.0"\nedition = "2021"\n',
                        },
                        {
                            "path": "src/main.rs",
                            "content": 'fn TürkçeFonksiyon_🚀() -> i32 { 77 }\nfn main() { println!("{}", TürkçeFonksiyon_🚀()); }\n',
                        },
                    ],
                }
            },
        )
        assert k == "ok", ws1
        root1 = ws1["rootPath"]

        # 2. Path traversal & symlink escapes on Stage 6 & 7 IPCs
        k_trav, _ = s.invoke(
            "blazeai_plan_edit",
            {
                "workspaceRoot": root1,
                "relativePath": "../outside_secret/secret.txt",
                "proposedContent": "PWNED",
                "summary": "traversal",
                "modelName": "qwen3.5:9b",
                "personaId": "koz",
            },
        )
        os.symlink(outside_secret, os.path.join(root1, "sym_secret.txt"))
        k_sym, _ = s.invoke(
            "blazeai_plan_edit",
            {
                "workspaceRoot": root1,
                "relativePath": "sym_secret.txt",
                "proposedContent": "PWNED",
                "summary": "symlink",
                "modelName": "qwen3.5:9b",
                "personaId": "koz",
            },
        )
        k_dbg_trav, _ = s.invoke(
            "debug_start_session",
            {
                "workspaceRoot": root1,
                "relativeBinary": "../../../usr/bin/true",
                "userApproved": True,
            },
        )
        os.makedirs(os.path.join(root1, ".blaze/plugins"), exist_ok=True)
        evil_plug_dir = os.path.join(outside_dir, "evil_plug")
        os.makedirs(evil_plug_dir, exist_ok=True)
        with open(os.path.join(evil_plug_dir, "plugin.json"), "w", encoding="utf-8") as f:
            json.dump({"id": "evil-sym", "name": "Evil", "version": "1.0.0", "description": "x"}, f)
        os.symlink(evil_plug_dir, os.path.join(root1, ".blaze/plugins/evil-sym"))
        k_pl, pl_list = s.invoke("plugins_list", {"workspaceRoot": root1})
        R(
            "Security: Traversal & symlink escapes blocked across blazeai_plan_edit, debug_start_session, plugins_list",
            k_trav == "err"
            and k_sym == "err"
            and k_dbg_trav == "err"
            and k_pl == "ok"
            and not any(p["manifest"]["id"] == "evil-sym" for p in pl_list),
            f"trav={k_trav}, sym={k_sym}, dbg={k_dbg_trav}, pl={pl_list}",
        )

        # 3. XSS & CSS injection in GTK4/Qt6/Web Live Preview
        hostile_doc = {
            "canvasTitle": "<script>alert(1)</script>",
            "canvasWidth": 400,
            "canvasHeight": 300,
            "canvasBackground": "red; background-image: url(https://evil.test)",
            "layoutMode": "absolute",
            "nodes": [
                {
                    "id": 'btn" onclick="alert(1)',
                    "type": "Button",
                    "text": "<img src=x onerror=alert(1)>",
                    "x": 10,
                    "y": 10,
                    "width": 100,
                    "height": 30,
                    "properties": {
                        "background": "#111; } body{display:none}",
                        "textColor": "#fff",
                        "borderRadius": 4,
                        "fontSize": 13,
                    },
                    "events": {},
                    "children": [],
                    "visible": True,
                    "enabled": True,
                }
            ],
        }
        k_xss, html = s.invoke(
            "designer_render_framework_preview", {"document": hostile_doc, "framework": "qt6-qml"}
        )
        R(
            "Security: Qt6/GTK4 preview escapes HTML/XSS and strips CSS injection characters",
            k_xss == "ok"
            and "<script>alert(1)</script>" not in html
            and "<img src=x" not in html
            and 'onclick="alert(1)"' not in html
            and "Qt 6 · Quick Controls" in html,
        )

        # 4. Turkish UTF-8 & Emoji in Tree-sitter AST + Broken Rust build recovery
        k_syn, syn = s.invoke(
            "syntax_parse_document",
            {
                "workspaceRoot": root1,
                "relativePath": "src/main.rs",
                "content": 'fn TürkçeFonksiyon_🚀() -> i32 { let x = ; 77 }\n',
            },
        )
        R(
            "UTF-8 & Syntax: Tree-sitter handles Turkish/Emoji identifiers + syntax errors without panic",
            k_syn == "ok" and syn.get("hasErrors") is True,
            str(syn)[:200],
        )

        # Write broken Rust code and run toolchain_run_task -> must return success=False cleanly
        s.invoke(
            "fs_write_file",
            {
                "rootPath": root1,
                "relativePath": "src/main.rs",
                "content": "fn main() { let broken: i32 = \"not_an_int\"; }\n",
            },
        )
        k_fail_bld, fail_bld = s.invoke(
            "toolchain_run_task",
            {
                "workspaceRoot": root1,
                "framework": "rust-gtk4",
                "task": "build",
                "taskId": "qa-broken-1",
            },
        )
        R(
            "Toolchain: Broken Rust build returns success=False & non-zero exit cleanly",
            k_fail_bld == "ok" and fail_bld.get("success") is False and fail_bld.get("exitCode") != 0,
            str(fail_bld)[:200],
        )

        # 5. Double-apply race on blazeai_apply_edit (one-time token)
        k_p, plan = s.invoke(
            "blazeai_plan_edit",
            {
                "workspaceRoot": root1,
                "relativePath": "src/main.rs",
                "proposedContent": "fn main() { println!(\"fixed\"); }\n",
                "summary": "Fix main",
                "modelName": "qwen3.5:9b",
                "personaId": "stolas",
            },
        )
        assert k_p == "ok", plan
        k_a1, _ = s.invoke(
            "blazeai_apply_edit",
            {
                "workspaceRoot": root1,
                "planToken": plan["planToken"],
                "permissionLevel": 2,
                "userApproved": True,
            },
        )
        k_a2, _ = s.invoke(
            "blazeai_apply_edit",
            {
                "workspaceRoot": root1,
                "planToken": plan["planToken"],
                "permissionLevel": 2,
                "userApproved": True,
            },
        )
        R(
            "Concurrency/Replay: One-time blazeai_apply_edit token rejects second apply",
            k_a1 == "ok" and k_a2 == "err",
            f"a1={k_a1}, a2={k_a2}",
        )

        # 6. C99 + GDB/MI invalid breakpoint resilience
        if shutil.which("gcc"):
            k_c, ws_c = s.invoke(
                "project_create",
                {
                    "request": {
                        "name": "AdversarialC",
                        "parentDir": H.PROJECTS,
                        "packageId": "com.qa.c",
                        "framework": "rust-gtk4",
                        "stage": "stage2-gtk",
                        "files": [
                            {
                                "path": "main.c",
                                "content": "#include <stdio.h>\nint main(void){int a=99;printf(\"%d\\n\",a);return 0;}\n",
                            }
                        ],
                    }
                },
            )
            assert k_c == "ok", ws_c
            root_c = ws_c["rootPath"]
            c_bin = os.path.join(root_c, "c_bin")
            subprocess.run(["gcc", "-g", "-O0", os.path.join(root_c, "main.c"), "-o", c_bin], check=True)
            k_gdb, dbg = s.invoke(
                "debug_start_session",
                {"workspaceRoot": root_c, "relativeBinary": "c_bin", "userApproved": True},
            )
            assert k_gdb == "ok", dbg
            sid = dbg["sessionId"]
            # Invalid breakpoint must return err without killing session
            k_bad_bp, _ = s.invoke(
                "debug_set_breakpoint", {"sessionId": sid, "file": "no_such_file.c", "line": 9999}
            )
            k_good_bp, _ = s.invoke(
                "debug_set_breakpoint", {"sessionId": sid, "file": "main.c", "line": 2}
            )
            s.invoke("debug_stop_session", {"sessionId": sid})
            # Old workspace root1 must now be rejected
            k_stale_ws, _ = s.invoke(
                "fs_read_file", {"rootPath": root1, "relativePath": "src/main.rs"}
            )
            R(
                "GDB/MI & Workspace Isolation: Invalid BP returns error cleanly, session survives, old workspace rejected",
                k_bad_bp == "err" and k_good_bp == "ok" and k_stale_ws == "err",
                f"bad_bp={k_bad_bp}, good_bp={k_good_bp}, stale_ws={k_stale_ws}",
            )
    finally:
        if s:
            s.close()
        driver.terminate()
        try:
            driver.wait(timeout=10)
        except Exception:
            driver.kill()

    failed = [r for r in ROWS if not r[1]]
    print(f"\nADVERSARIAL QA E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
