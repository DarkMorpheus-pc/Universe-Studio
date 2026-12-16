#!/usr/bin/env python3
"""Sprint 3B final gate: Checkpoint UI in the REAL Tauri desktop window (tauri-driver + WebKitWebDriver).

Everything below that says "UI" is done by clicking / typing in the real DOM of the running desktop app.
Disk state is always verified independently with the real `git` CLI and plain file reads.
Every check is recorded as: name | real action | expected | actual | PASS/FAIL  (see artifacts/checkpoint-ui-report.md).
"""
import json
import os
import shutil
import signal
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import desktop_e2e as H  # noqa: E402  (reuses the Session / driver helpers; main() is NOT run)

ART = os.path.join(H.ROOT, "tests", "desktop", "artifacts")
os.makedirs(ART, exist_ok=True)
ROWS = []
UI_URL = "http://localhost:3000/"


def T(name, action, expected, actual, ok):
    ok = bool(ok)
    ROWS.append({"name": name, "action": action, "expected": expected, "actual": str(actual)[:400], "ok": ok})
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + ("" if ok else f"\n        expected: {expected}\n        actual:   {str(actual)[:400]}"))


def sel(tid):
    return f"[data-testid='{tid}']"


def js_click(s, tid, nth=0):
    return s.js("const e=document.querySelectorAll(arguments[0])[arguments[1]]; if(!e) return false; e.click(); return true;", sel(tid), nth)


def exists(s, tid):
    return bool(s.js("return !!document.querySelector(arguments[0])", sel(tid)))


def text_of(s, tid):
    return s.js("const e=document.querySelector(arguments[0]); return e? e.innerText : null", sel(tid))


def is_disabled(s, tid):
    return s.js("const e=document.querySelector(arguments[0]); return e? e.disabled : null", sel(tid))


def rows(s):
    return s.js(
        "return [...document.querySelectorAll(\"[data-testid='checkpoint-row']\")]"
        ".map(r=>({id:r.dataset.checkpointId, kind:r.dataset.kind, text:r.innerText}))"
    ) or []


def click_restore_for(s, label):
    return s.js(
        "const r=[...document.querySelectorAll(\"[data-testid='checkpoint-row']\")].find(x=>x.innerText.includes(arguments[0]));"
        "if(!r) return false; r.querySelector(\"[data-testid='checkpoint-restore']\").click(); return true;", label)


def git(root, *a):
    return subprocess.run(["git", "-C", root, *a], capture_output=True, text=True, check=True).stdout


def refs(root):
    return [l for l in git(root, "for-each-ref", "--format=%(refname)", "refs/blaze/checkpoints").splitlines() if l]


def rd(root, rel):
    with open(os.path.join(root, rel), encoding="utf-8") as f:
        return f.read()


def wr(root, rel, content):
    p = os.path.join(root, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="utf-8") as f:
        f.write(content)


def shot(s, name):
    s.screenshot(os.path.join(ART, f"checkpoint-ui-{name}.png"))


def open_project_in_ui(s, root):
    s.navigate(UI_URL)
    H.wait_until(lambda: s.js(
        "const b=[...document.querySelectorAll('button')].find(x=>x.innerText.trim()==='Hoş Geldiniz'); if(!b) return false; b.click(); return true;"), 20)
    ok = H.wait_until(lambda: s.js(
        "const b=[...document.querySelectorAll('button')].find(x=>x.innerText.includes(arguments[0])); if(!b) return false; b.click(); return true;",
        root), 25)
    if not ok:
        print("DEBUG: recent project button not found; buttons:", s.js("return [...document.querySelectorAll('button')].map(b=>b.innerText.slice(0,40))")[:15])
        shot(s, "debug-open-failed")
        return False
    if not H.wait_until(lambda: s.find(".monaco-editor"), 30):
        print("DEBUG: monaco not mounted")
        shot(s, "debug-open-failed")
        return False
    H.wait_until(lambda: s.js(
        "const b=document.querySelector(\"button[aria-label='Git Checkpoint Geçmişi']\"); if(!b) return false; b.click(); return true;"), 15)
    r = bool(H.wait_until(lambda: exists(s, "git-panel"), 15))
    if not r:
        print("DEBUG: git-panel missing; aria buttons:", s.js("return [...document.querySelectorAll('button[aria-label]')].map(b=>b.getAttribute('aria-label'))"))
        shot(s, "debug-open-failed")
    return r


def editor_text(s):
    raw = s.js("const e=document.querySelector('.monaco-editor .view-lines'); return e? e.innerText : null") or ""
    return raw.replace("\u00a0", " ")  # Monaco renders spaces as NBSP


def main():
    driver = subprocess.Popen([H.DRIVER], env=H.ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    try:
        if not H.wait_until(lambda: H.http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = H.Session()
        kind, snap = s.invoke("project_create", {"request": {
            "name": "CpUiProject", "parentDir": H.PROJECTS, "packageId": "com.e2e.cpui",
            "framework": "react-tsx", "stage": "stage1-web",
            "files": [{"path": "src/App.tsx", "content": "export default function App() { return null; }\n"},
                      {"path": "src/util.ts", "content": "export const u = 1;\n"}]}})
        assert kind == "ok", snap
        root = snap["rootPath"]
        ok = open_project_in_ui(s, root)
        T("UI: open the project from the recent list and show the checkpoint sidebar",
          "navigate to app, click project in recents, click 'Git Checkpoint Geçmişi'",
          "git-panel rendered, Monaco mounted", f"panel={exists(s, 'git-panel')}", ok)
        if not ok:
            raise RuntimeError("cannot continue without the UI")
        T("UI: panel shows the real git state (not a fake list)", "read panel status text",
          "no checkpoints yet, branch shown", text_of(s, "git-panel")[:120],
          len(rows(s)) == 0 and "Henüz checkpoint yok" in text_of(s, "git-panel"))

        # ---------------- create ----------------------------------------------------------------
        wr(root, "src/util.ts", "export const u = 2;\n")
        wr(root, "notes.txt", "notes v1\n")
        idx_before = open(os.path.join(root, ".git", "index"), "rb").read()
        head_before = git(root, "rev-parse", "HEAD")
        lab = s.find(sel("checkpoint-label"))
        s.send_keys(lab, "ui-cp-1")
        js_click(s, "checkpoint-create")
        got = H.wait_until(lambda: len(rows(s)) == 1, 15)
        notice = text_of(s, "git-notice") or ""
        T("UI: create checkpoint", "type label 'ui-cp-1', click 'Al'",
          "one row 'ui-cp-1', success notice, ref under refs/blaze/checkpoints, index/HEAD untouched",
          f"rows={[r['text'][:30] for r in rows(s)]} notice={notice[:60]!r} refs={refs(root)}",
          got and "ui-cp-1" in rows(s)[0]["text"] and "oluşturuldu" in notice and len(refs(root)) == 1
          and open(os.path.join(root, ".git", "index"), "rb").read() == idx_before
          and git(root, "rev-parse", "HEAD") == head_before)
        cp1_id = rows(s)[0]["id"]
        s.send_keys(s.find(sel("checkpoint-label")), "ui-cp-2")
        js_click(s, "checkpoint-create")
        H.wait_until(lambda: len(rows(s)) == 2, 15)
        rs = rows(s)
        T("UI: list checkpoints (newest first, kinds, count matches git)", "create a second checkpoint",
          "2 rows, 'ui-cp-2' first, 2 refs in git",
          f"{[r['text'][:25] for r in rs]} refs={len(refs(root))}",
          len(rs) == 2 and "ui-cp-2" in rs[0]["text"] and "ui-cp-1" in rs[1]["text"] and len(refs(root)) == 2
          and all(r["kind"] == "manual" for r in rs))
        # ---------------- detail ----------------------------------------------------------------
        js_click(s, "checkpoint-detail-toggle", 1)
        H.wait_until(lambda: exists(s, "checkpoint-detail"), 5)
        det = text_of(s, "checkpoint-detail") or ""
        T("UI: show checkpoint detail", "click 'Detay' on ui-cp-1",
          "detail shows the id, refs/blaze/checkpoints/<id>, branch/HEAD and file count",
          det.replace("\n", " | ")[:200],
          cp1_id in det and f"refs/blaze/checkpoints/{cp1_id}" in det and "Dosya:" in det)
        js_click(s, "checkpoint-detail-toggle", 1)

        # ---------------- plan / cancel ----------------------------------------------------------
        wr(root, "src/util.ts", "export const u = 3;\n")
        os.remove(os.path.join(root, "notes.txt"))
        with open(os.path.join(root, "src/App.tsx"), "a") as f:
            f.write("// external edit\n")
        snapshot_disk = (rd(root, "src/util.ts"), rd(root, "src/App.tsx"), os.path.exists(os.path.join(root, "notes.txt")))
        refs_before = refs(root)
        click_restore_for(s, "ui-cp-1")
        H.wait_until(lambda: exists(s, "restore-modal"), 10)
        mt = text_of(s, "restore-modal") or ""
        shot(s, "plan-modal")
        T("UI: create restore plan (read-only preview)", "click 'Önizle ve geri yükle…' on ui-cp-1",
          "modal lists util.ts (write), notes.txt (write), src/App.tsx (write); confirm enabled; disk untouched; no new ref",
          mt.replace("\n", " | ")[:250],
          "util.ts" in mt and "notes.txt" in mt and "src/App.tsx" in mt and is_disabled(s, "restore-confirm") is False
          and (rd(root, "src/util.ts"), rd(root, "src/App.tsx"), os.path.exists(os.path.join(root, "notes.txt"))) == snapshot_disk
          and refs(root) == refs_before)
        js_click(s, "restore-cancel")
        gone = H.wait_until(lambda: not exists(s, "restore-modal"), 5)
        T("UI: cancel the plan ('Vazgeç')", "click Vazgeç",
          "modal closed, disk unchanged, no pre-restore checkpoint created",
          f"modal_gone={gone} refs_same={refs(root) == refs_before}",
          gone and refs(root) == refs_before
          and (rd(root, "src/util.ts"), rd(root, "src/App.tsx"), os.path.exists(os.path.join(root, "notes.txt"))) == snapshot_disk)
        click_restore_for(s, "ui-cp-1")
        H.wait_until(lambda: exists(s, "restore-modal"), 10)
        js_click(s, "restore-close")
        gone = H.wait_until(lambda: not exists(s, "restore-modal"), 5)
        T("UI: close the plan with the X button", "open plan, click X",
          "modal closed, nothing changed", f"modal_gone={gone}", gone and refs(root) == refs_before)

        # ---------------- stale plan ---------------------------------------------------------------
        click_restore_for(s, "ui-cp-1")
        H.wait_until(lambda: exists(s, "restore-modal"), 10)
        wr(root, "src/util.ts", "export const u = 999; // edited after the plan was shown\n")
        js_click(s, "restore-confirm")
        H.wait_until(lambda: exists(s, "restore-error"), 10)
        err_txt = text_of(s, "restore-error") or ""
        notice_after = text_of(s, "git-notice")
        shot(s, "stale-plan-error")
        T("UI: stale plan is rejected with the real backend error",
          "show plan, edit util.ts on disk, click 'Onayla ve geri yükle'",
          "error alert with backend text, util.ts keeps the external edit, no pre-restore checkpoint, confirm disabled, 'Planı yenile' offered, no success notice",
          f"error={err_txt[:110]!r} refs_same={refs(root) == refs_before} confirm_disabled={is_disabled(s, 'restore-confirm')} replan={exists(s, 'restore-replan')}",
          "değişti" in err_txt and "hiçbir şey geri yüklenmedi" in err_txt
          and rd(root, "src/util.ts").startswith("export const u = 999")
          and refs(root) == refs_before and is_disabled(s, "restore-confirm") is True and exists(s, "restore-replan")
          and not (notice_after and "Geri yüklendi" in notice_after))
        js_click(s, "restore-replan")
        H.wait_until(lambda: not exists(s, "restore-error") and exists(s, "restore-modal") and is_disabled(s, "restore-confirm") is False, 10)
        T("UI: 'Planı yenile' produces a fresh valid plan", "click Planı yenile",
          "error gone, confirm enabled again", f"error_present={exists(s, 'restore-error')} confirm_disabled={is_disabled(s, 'restore-confirm')}",
          not exists(s, "restore-error") and is_disabled(s, "restore-confirm") is False)
        js_click(s, "restore-cancel")
        H.wait_until(lambda: not exists(s, "restore-modal"), 5)

        # wrong token: the UI never lets the user type a token, so this is checked at the IPC layer of the same window
        before = (rd(root, "src/util.ts"), len(refs(root)))
        kind, errv = s.invoke("git_restore_checkpoint", {"repoRoot": root, "checkpointId": cp1_id, "planToken": "wrong-token", "confirm": True})
        T("IPC (same window): wrong plan token is rejected", "invoke git_restore_checkpoint with a bogus token, confirm=true",
          "error, disk and refs unchanged", f"{kind} {str(errv)[:100]}",
          kind == "err" and (rd(root, "src/util.ts"), len(refs(root))) == before)

        # ---------------- unsaved Monaco draft -----------------------------------------------------
        T("UI: editor shows the disk file that was loaded when the project opened", "read Monaco text",
          "contains the original App component", editor_text(s)[:80], "export default function App" in editor_text(s))
        H.wait_until(lambda: s.find(".monaco-editor textarea"), 5)
        s.click(s.find(".monaco-editor .view-lines"))
        ta = s.find(".monaco-editor textarea")
        s.send_keys(ta, "UNSAVEDDRAFT42")
        typed = H.wait_until(lambda: "UNSAVEDDRAFT42" in editor_text(s), 10)
        T("UI: typing in Monaco creates an unsaved draft", "type 'UNSAVEDDRAFT42' into the editor",
          "editor shows it; disk is untouched", f"in_editor={bool(typed)} disk_has={'UNSAVEDDRAFT42' in rd(root, 'src/App.tsx')}",
          typed and "UNSAVEDDRAFT42" not in rd(root, "src/App.tsx"))
        refs_before = refs(root)
        disk_before = (rd(root, "src/util.ts"), rd(root, "src/App.tsx"), os.path.exists(os.path.join(root, "notes.txt")))
        click_restore_for(s, "ui-cp-1")
        H.wait_until(lambda: exists(s, "restore-modal"), 10)
        warn = H.wait_until(lambda: exists(s, "restore-drafts-warning"), 5)
        shot(s, "drafts-warning")
        T("UI: restore plan detects the unsaved draft and blocks confirm until the user agrees",
          "open plan while src/App.tsx has an unsaved draft",
          "warning lists src/App.tsx, discard checkbox unchecked, confirm disabled",
          f"warning={bool(warn)} confirm_disabled={is_disabled(s, 'restore-confirm')} text={(text_of(s, 'restore-drafts-warning') or '')[:80]!r}",
          warn and "src/App.tsx" in (text_of(s, "restore-drafts-warning") or "") and is_disabled(s, "restore-confirm") is True)
        js_click(s, "restore-confirm")  # a click on a disabled button must do nothing
        time.sleep(0.8)
        T("UI: clicking disabled confirm does nothing", "click confirm without consent",
          "no restore, no checkpoint, disk unchanged", f"refs_same={refs(root) == refs_before}",
          refs(root) == refs_before and rd(root, "src/util.ts") == disk_before[0])
        js_click(s, "restore-cancel")
        H.wait_until(lambda: not exists(s, "restore-modal"), 5)
        T("UI: cancelling keeps the draft (never deleted without consent)", "click Vazgeç",
          "draft still in editor, disk unchanged", f"draft_in_editor={'UNSAVEDDRAFT42' in editor_text(s)}",
          "UNSAVEDDRAFT42" in editor_text(s)
          and (rd(root, "src/util.ts"), rd(root, "src/App.tsx"), os.path.exists(os.path.join(root, "notes.txt"))) == disk_before)

        # ---------------- confirmed restore (+ double click guard) ------------------------------------
        click_restore_for(s, "ui-cp-1")
        H.wait_until(lambda: exists(s, "restore-modal"), 10)
        js_click(s, "restore-discard-drafts")
        H.wait_until(lambda: is_disabled(s, "restore-confirm") is False, 5)
        # fire two clicks in the same tick: the second must be swallowed by the busy guard
        s.js("const b=document.querySelector(arguments[0]); b.click(); b.click();", sel("restore-confirm"))
        done_ = H.wait_until(lambda: not exists(s, "restore-modal"), 20)
        H.wait_until(lambda: "Geri yüklendi" in (text_of(s, "git-notice") or ""), 10)
        pre = [r for r in rows(s) if r["kind"] == "preRestore"]
        shot(s, "after-restore")
        T("UI: confirmed restore applies exactly once (double click guarded)", "tick discard-drafts, click confirm twice in the same tick",
          "modal closes, success notice AFTER completion, exactly one pre-restore checkpoint",
          f"closed={bool(done_)} notice={(text_of(s, 'git-notice') or '')[:60]!r} pre_restore_rows={len(pre)} refs={len(refs(root))}",
          done_ and "Geri yüklendi" in (text_of(s, "git-notice") or "") and len(pre) == 1 and len(refs(root)) == len(refs_before) + 1)
        T("UI: restored files on disk equal the checkpoint state", "inspect files after restore",
          "util.ts = 2, notes.txt back, App.tsx without the external edit",
          f"util={rd(root, 'src/util.ts')!r} notes={os.path.exists(os.path.join(root, 'notes.txt'))} app_has_ext={'external edit' in rd(root, 'src/App.tsx')}",
          rd(root, "src/util.ts") == "export const u = 2;\n" and rd(root, "notes.txt") == "notes v1\n"
          and "external edit" not in rd(root, "src/App.tsx"))
        reloaded = H.wait_until(lambda: "UNSAVEDDRAFT42" not in editor_text(s) and "export default function App" in editor_text(s), 15)
        T("UI: editor is consistent with disk after restore (draft discarded only because the user agreed)",
          "read Monaco text after restore", "no draft token; shows restored disk content",
          editor_text(s)[:100], reloaded)
        T("UI: pre-restore checkpoint is listed so the restore can be undone", "read list",
          "a 'Geri yükleme öncesi' row exists", f"{[r['kind'] for r in rows(s)]}", len(pre) == 1)

        # ---------------- blockers shown and enforced ---------------------------------------------------
        os.symlink("somewhere", os.path.join(root, "dd"))
        wr(root, ".gitignore", rd(root, ".gitignore") + "\n*.log\n" if os.path.exists(os.path.join(root, ".gitignore")) else "*.log\n")
        s.send_keys(s.find(sel("checkpoint-label")), "ui-cp-3")
        js_click(s, "checkpoint-create")
        H.wait_until(lambda: any("ui-cp-3" in r["text"] for r in rows(s)), 15)
        os.remove(os.path.join(root, "dd"))
        os.makedirs(os.path.join(root, "dd"))
        wr(root, "dd/precious.log", "ignored, never snapshotted\n")
        refs_before = refs(root)
        click_restore_for(s, "ui-cp-3")
        H.wait_until(lambda: exists(s, "restore-modal"), 10)
        mt = text_of(s, "restore-modal") or ""
        shot(s, "blockers")
        T("UI: blockers are shown and confirm is disabled (ignored file inside a directory to be replaced)",
          "open plan for ui-cp-3 where dd/ now holds an ignored file",
          "red 'engellendi' box naming dd, confirm disabled, no side effects",
          mt.replace("\n", " | ")[:220],
          "engellendi" in mt and "dd" in mt and is_disabled(s, "restore-confirm") is True)
        js_click(s, "restore-confirm")
        time.sleep(0.6)
        T("UI: blocked restore leaves the ignored file alone", "click disabled confirm",
          "precious.log intact, no new checkpoint", f"{rd(root, 'dd/precious.log')!r}",
          rd(root, "dd/precious.log") == "ignored, never snapshotted\n" and refs(root) == refs_before)
        js_click(s, "restore-cancel")
        H.wait_until(lambda: not exists(s, "restore-modal"), 5)

        # ---------------- restart -----------------------------------------------------------------------
        ids_before = sorted(r.rsplit("/", 1)[1] for r in refs(root))
        s.close()
        s = None
        time.sleep(1.0)
        s = H.Session()
        ok = open_project_in_ui(s, root)
        H.wait_until(lambda: len(rows(s)) == len(ids_before), 15)
        ui_ids = sorted(r["id"] for r in rows(s))
        kind, listed = s.invoke("git_list_checkpoints", {"repoRoot": root})
        shot(s, "after-restart")
        T("UI: checkpoint history survives an application restart", "close the app, start it again, open the project from recents, open the sidebar",
          "same checkpoint ids in UI, IPC and git refs", f"ui={len(ui_ids)} git={len(ids_before)} ipc={len(listed) if kind == 'ok' else kind}",
          ok and ui_ids == ids_before and kind == "ok" and sorted(c["id"] for c in listed) == ids_before)
    finally:
        if s:
            s.close()
        driver.send_signal(signal.SIGTERM)
        try:
            driver.wait(timeout=10)
        except Exception:
            driver.kill()
        shutil.rmtree(H.TMP, ignore_errors=True)

    failed = [r for r in ROWS if not r["ok"]]
    with open(os.path.join(ART, "checkpoint-ui-report.json"), "w") as f:
        json.dump(ROWS, f, indent=1, ensure_ascii=False)
    with open(os.path.join(ART, "checkpoint-ui-report.md"), "w") as f:
        f.write("| # | Test | Real action | Expected | Actual | Result |\n|---|---|---|---|---|---|\n")
        for i, r in enumerate(ROWS, 1):
            esc = lambda x: str(x).replace("|", "\\|").replace("\n", " ")
            f.write(f"| {i} | {esc(r['name'])} | {esc(r['action'])} | {esc(r['expected'])} | {esc(r['actual'])} | {'PASS' if r['ok'] else 'FAIL'} |\n")
    print(f"\nCHECKPOINT UI E2E: {len(ROWS) - len(failed)} passed, {len(failed)} failed, {len(ROWS)} total")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
