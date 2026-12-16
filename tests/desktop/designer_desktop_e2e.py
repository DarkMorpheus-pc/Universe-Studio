#!/usr/bin/env python3
"""Stage 5: Real Tauri desktop window E2E verification for Visual Designer."""
import json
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
    return bool(H.wait_until(lambda: s.find("[data-testid='visual-designer-canvas']"), 30))


def main():
    driver = subprocess.Popen([H.DRIVER], env=H.ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()

        # 1. Create a real stage1-web React/TSX disk project
        kind, snap = s.invoke(
            "project_create",
            {
                "request": {
                    "name": "DesignerPortal",
                    "parentDir": H.PROJECTS,
                    "packageId": "com.e2e.designer",
                    "framework": "react-tsx",
                    "stage": "stage1-web",
                    "files": [{"path": "src/App.tsx", "content": "// placeholder\n"}],
                }
            },
        )
        assert kind == "ok", snap
        root = snap["rootPath"]

        # Open in real UI
        ui_ok = open_project_ui(s, root)
        R("UI mounts Visual Designer canvas for stage1-web project", ui_ok)

        # 2. Toolbox click-to-place -> adds widget to canvas AND updates disk files
        count_before = s.js("return document.querySelectorAll('[data-widget-id]').length")
        tool_clicked = s.js(
            "const b=[...document.querySelectorAll('button')].find(x=>x.innerText.includes('Slider'));"
            "if(!b) return false; b.click(); return true;"
        )
        assert tool_clicked, "Slider toolbox item not found"
        s.click(s.find("[data-testid='visual-designer-canvas']"))
        added = H.wait_until(
            lambda: (s.js("return document.querySelectorAll('[data-widget-id]').length") or 0) > count_before,
            10,
        )
        R("Toolbox: placing Slider adds widget to canvas", bool(added), f"before={count_before}")

        # Verify disk persistence (src/App.tsx updated on disk)
        disk_updated = H.wait_until(
            lambda: os.path.isfile(os.path.join(root, "src/App.tsx"))
            and "slider" in open(os.path.join(root, "src/App.tsx"), encoding="utf-8").read().lower(),
            10,
        )
        R("Toolbox: placed widget persists to src/App.tsx on disk", bool(disk_updated))

        # 3. Properties panel edit -> updates widget text on canvas & disk
        s.js("const w=document.querySelector(\"[data-widget-id='login_button']\"); if(w) w.click();")
        text_input = H.wait_until(lambda: s.find("#prop-text"), 10)
        if text_input:
            s.click(text_input)
            s.send_keys(text_input, "\uE009a\uE009\uE003" + "Giriş Yap Şimdi")
            prop_ok = H.wait_until(
                lambda: "Giriş Yap Şimdi"
                in (s.js("const w=document.querySelector(\"[data-widget-id='login_button']\"); return w?w.innerText:''") or ""),
                10,
            )
            R("Properties: editing Text updates widget on canvas", bool(prop_ok))
        else:
            R("Properties: editing Text updates widget on canvas", False, "Text property input not found")

        # 4. Double-click code navigation -> highlights target line in LeftCodePane
        s.js(
            "const w=document.querySelector(\"[data-widget-id='login_button']\");"
            "if(w) w.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}));"
        )
        nav_ok = H.wait_until(
            lambda: "Satır " in (s.js("return document.body.innerText") or "") and "login_button" in (s.js("return document.body.innerText") or ""),
            10,
        )
        R("Double-click widget jumps to handler/declaration line in code editor", bool(nav_ok))

        # 5. Code -> Design sync via Tree-sitter IPC (preserves @blaze-user-code & updates VisualDocument)
        sample_doc = {
            "canvasTitle": "DesignerPortal",
            "canvasWidth": 408,
            "canvasHeight": 396,
            "canvasBackground": "#14161B",
            "layoutMode": "absolute",
            "nodes": [
                {
                    "id": "login_button",
                    "type": "Button",
                    "text": "Old",
                    "x": 40,
                    "y": 200,
                    "width": 160,
                    "height": 44,
                    "visible": True,
                    "enabled": True,
                    "properties": {"background": "#3B4252", "textColor": "#FFFFFF", "borderRadius": 8, "fontSize": 14},
                    "events": {"click": "handleLogin"},
                }
            ],
        }
        tsx_code = (
            "// @blaze-user-code:start\nconst userKeep = 99;\n// @blaze-user-code:end\n"
            "export default function App() {\n"
            "  function handleLogin() {}\n"
            "  return <button id=\"login_button\" style={{ left: 88, top: 220 }} onClick={handleLogin}>AST Synced</button>;\n"
            "}\n"
        )
        kind, sync_res = s.invoke(
            "designer_sync_code_to_document",
            {"relativePath": "src/App.tsx", "source": tsx_code, "currentDocument": sample_doc},
        )
        R(
            "IPC: Tree-sitter Code -> Design sync updates node geometry/text & preserves @blaze-user-code",
            kind == "ok"
            and sync_res["extractedCustomCode"] == "const userKeep = 99;"
            and sync_res["updatedDocument"]["nodes"][0]["text"] == "AST Synced"
            and sync_res["updatedDocument"]["nodes"][0]["x"] == 88
            and sync_res["lineMappings"]["login_button"]["handlerLine"] == 5,
            str(sync_res)[:250],
        )

        # 6. Live WebView DOM preview mode -> mounts sandboxed iframe with real HTML5 DOM
        s.click(s.find("[data-testid='designer-mode-live']"))
        iframe_ok = H.wait_until(
            lambda: s.js(
                "const f=document.querySelector(\"[data-testid='designer-live-dom-iframe']\");"
                "return f ? {sandbox: f.getAttribute('sandbox'), hasNode: (f.getAttribute('srcdoc')||'').includes('data-node-id=\"login_button\"')} : null;"
            ),
            10,
        )
        R(
            "Live Preview: mounts sandboxed WebView DOM iframe with rendered nodes",
            bool(iframe_ok) and iframe_ok.get("sandbox") == "allow-scripts" and iframe_ok.get("hasNode"),
            str(iframe_ok),
        )

        # 7. Real DOM click inside sandboxed live iframe -> postMessage -> IDE Output Console log
        iframe_el = s.find("[data-testid='designer-live-dom-iframe']")
        live_log_ok = False
        if iframe_el:
            H.http(
                "POST",
                f"/session/{s.sid}/frame",
                {"id": {"element-6066-11e4-a52e-4f735466cecf": iframe_el}},
            )
            try:
                btn_in_frame = H.wait_until(lambda: s.find("[data-node-id='login_button']"), 5)
                if btn_in_frame:
                    s.click(btn_in_frame)
            finally:
                H.http("POST", f"/session/{s.sid}/frame/parent", {})
            live_log_ok = bool(
                H.wait_until(
                    lambda: "[Canlı Çalıştırma] login_button (click)"
                    in (s.js("return document.body.innerText") or ""),
                    8,
                )
            )
        R(
            "Live Preview: real DOM click inside sandboxed iframe posts event to IDE log without error",
            live_log_ok,
        )

        # 8. Monaco -> Design via UI ("Kodu Uygula") updates canvas & ui.schema.json
        s.click(s.find("[data-testid='designer-mode-design']"))
        H.wait_until(lambda: s.find(".monaco-editor textarea"), 10)
        def find_e2e_span():
            el = s.js(
                "return [...document.querySelectorAll('.monaco-editor .view-line span')]"
                ".find(e => /E2E|Giriş|Hoş|Kullanıcı/.test(e.textContent||'')) || null;"
            )
            if el:
                return el
            s.js(
                "const lc=document.querySelector('.monaco-editor .lines-content');"
                "if(lc) lc.dispatchEvent(new WheelEvent('wheel', {deltaY: 180, bubbles: true, cancelable: true}));"
            )
            return None

        span_el = H.wait_until(find_e2e_span, 10, step=0.25)
        applied = False
        btn_found = False
        span_txt = ""
        if span_el:
            span_id = list(span_el.values())[0] if isinstance(span_el, dict) else span_el
            span_txt = s.js("return arguments[0]?.textContent || '';", span_el) or ""
            s.click(span_id)
            ta = s.find(".monaco-editor textarea")
            s.send_keys(ta, "SYNC99")
            apply_btn = H.wait_until(
                lambda: s.js(
                    "return [...document.querySelectorAll('button')].find(x => (x.textContent||'').includes('Kodu Uygula')) || null;"
                ),
                8,
            )
            btn_found = bool(apply_btn)
            if apply_btn:
                btn_id = list(apply_btn.values())[0] if isinstance(apply_btn, dict) else apply_btn
                s.click(btn_id)
                applied = True
        schema_synced = H.wait_until(
            lambda: (
                "SYNC99"
                in open(os.path.join(root, "ui.schema.json"), encoding="utf-8").read()
            )
            if os.path.exists(os.path.join(root, "ui.schema.json"))
            else False,
            10,
        )
        dbg = s.js(
            "const m=document.querySelector('.monaco-editor');"
            "const vl=document.querySelector('.monaco-editor .view-lines');"
            "return {w:m?.clientWidth, h:m?.clientHeight, bodyHasTree: document.body.innerText.includes('Tree-sitter AST')};"
        )
        app_txt = open(os.path.join(root, "src", "App.tsx"), encoding="utf-8").read()
        sch_txt = open(os.path.join(root, "ui.schema.json"), encoding="utf-8").read()
        R(
            "Monaco UI 'Kodu Uygula' syncs code edit to Designer & ui.schema.json on disk",
            bool(applied) and bool(schema_synced),
            f"span={span_txt!r}, btn={btn_found}, appHasSync={'SYNC99' in app_txt}, schHasSync={'SYNC99' in sch_txt}, dbg={dbg}",
        )
        s.screenshot(os.path.join(ART, "designer-live-dom.png"))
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
    print(f"\nDESIGNER DESKTOP E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
