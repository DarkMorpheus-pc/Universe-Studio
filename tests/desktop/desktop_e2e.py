#!/usr/bin/env python3
"""
Real desktop E2E for Universe Motion Studio.

Drives the REAL Tauri 2 window (WebKitGTK) through tauri-driver / WebKitWebDriver.
Nothing is mocked: IPC calls go through the webview's __TAURI_INTERNALS__, results are verified
on the real file system / process table, and the terminal test types into the real xterm.js.

Run:  python3 tests/desktop/desktop_e2e.py
"""
import base64
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
APP = os.path.join(ROOT, "target", "debug", "universe-studio-tauri")
DRIVER = os.path.expanduser("~/.cargo/bin/tauri-driver")
DRIVER_URL = "http://127.0.0.1:4444"
DEV_URL = "http://localhost:3000/?autostart=1"

TMP = tempfile.mkdtemp(prefix="blaze-e2e-")
PROJECTS = os.path.join(TMP, "Projects")
os.makedirs(PROJECTS)
ENV = dict(os.environ)
ENV["UNIVERSE_STUDIO_DATA_DIR"] = os.path.join(TMP, "data")
ENV["UNIVERSE_STUDIO_CONFIG_DIR"] = os.path.join(TMP, "config")

results = []


def record(name, ok, detail=""):
    results.append((name, ok, detail))
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" -- {detail}" if detail and not ok else ""))


def http(method, path, body=None, timeout=60):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(DRIVER_URL + path, data=data, method=method,
                                 headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode() or "{}")
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"{method} {path} -> {e.code}: {e.read().decode()[:400]}")


class Session:
    def __init__(self):
        caps = {"capabilities": {"alwaysMatch": {"tauri:options": {"application": APP}}}}
        out = http("POST", "/session", caps, timeout=120)
        self.sid = out["value"]["sessionId"]

    def js_async(self, body, *args):
        script = "const done = arguments[arguments.length-1];\n" + body
        out = http("POST", f"/session/{self.sid}/execute/async", {"script": script, "args": list(args)})
        return out["value"]

    def js(self, body, *args):
        out = http("POST", f"/session/{self.sid}/execute/sync", {"script": body, "args": list(args)})
        return out["value"]

    def invoke(self, cmd, args=None):
        """Returns ('ok', value) or ('err', error_object)."""
        res = self.js_async(
            "window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])"
            ".then(v => done({ok: v === undefined ? null : v})).catch(e => done({err: e}));",
            cmd, args or {})
        return ("ok", res["ok"]) if "ok" in res else ("err", res["err"])

    def navigate(self, url):
        http("POST", f"/session/{self.sid}/url", {"url": url})

    def find(self, css):
        try:
            out = http("POST", f"/session/{self.sid}/element", {"using": "css selector", "value": css})
            return list(out["value"].values())[0]
        except RuntimeError:
            return None

    def click(self, element_id):
        http("POST", f"/session/{self.sid}/element/{element_id}/click", {})

    def send_keys(self, element_id, text):
        http("POST", f"/session/{self.sid}/element/{element_id}/value", {"text": text})

    def screenshot(self, path):
        out = http("GET", f"/session/{self.sid}/screenshot")
        with open(path, "wb") as f:
            f.write(base64.b64decode(out["value"]))

    def close(self):
        try:
            http("DELETE", f"/session/{self.sid}", timeout=30)
        except Exception:
            pass


def wait_until(fn, secs=15, step=0.2):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(step)
    return None


LISTEN_JS = """
const I = window.__TAURI_INTERNALS__;
window.__evt = window.__evt || {fs: [], pty: {}, exits: {}, ptyEvents: {}};
const listen = (event, handler) => {
  const cb = I.transformCallback(handler);
  return I.invoke('plugin:event|listen', {event, target: {kind: 'Any'}, handler: cb});
};
Promise.all([
  listen('fs://changed', e => window.__evt.fs.push(e.payload)),
  listen('pty://output', e => {
    const p = e.payload;
    window.__evt.pty[p.sessionId] = (window.__evt.pty[p.sessionId] || '') + atob(p.dataBase64);
    window.__evt.ptyEvents[p.sessionId] = (window.__evt.ptyEvents[p.sessionId] || 0) + 1;
  }),
  listen('pty://exit', e => { window.__evt.exits[e.payload.sessionId] = e.payload; }),
]).then(() => done(true)).catch(e => done(String(e)));
"""


def pty_text(s, sid):
    return s.js("return (window.__evt.pty[arguments[0]] || '')", sid)


def proc_dead(pid):
    if pid is None:
        raise ValueError("proc_dead() needs a real pid; a session without a pid cannot be verified")
    try:
        with open(f"/proc/{pid}/stat") as f:
            state = f.read().rsplit(")", 1)[1].split()[0]
        return state in ("Z", "X")
    except FileNotFoundError:
        return True


def main():
    driver = subprocess.Popen([DRIVER], env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    try:
        if not wait_until(lambda: http("GET", "/status"), 20):
            raise RuntimeError("tauri-driver did not start")
        s = Session()
        record("desktop window starts via tauri-driver", True)

        # ---- 0. real IPC: health ------------------------------------------------------------
        kind, health = s.invoke("studio_health_check")
        record("IPC studio_health_check answers from the real Rust core",
               kind == "ok" and health.get("appName") == "Universe Motion Studio"
               and health["blazeaiMotionDir"].endswith("solarui/blazeai"), str(health))

        print("listen:", s.js_async(LISTEN_JS))

        # ---- 1. project create ---------------------------------------------------------------
        kind, snap = s.invoke("project_create", {"request": {
            "name": "E2EPortal", "parentDir": PROJECTS, "packageId": "com.e2e.portal",
            "framework": "react-tsx", "stage": "stage1-web",
            "files": [{"path": "src/App.tsx", "content": "export default function App() { return null; }\n"}]}})
        root = snap["rootPath"] if kind == "ok" else None
        record("project_create writes files + git repo to real disk",
               kind == "ok" and os.path.isfile(os.path.join(root, "src/App.tsx"))
               and os.path.isdir(os.path.join(root, ".git")), str(snap))
        if not root:
            raise RuntimeError("cannot continue without a project")

        # ---- 2. create / rename / save / delete ---------------------------------------------
        s.invoke("fs_create_entry", {"rootPath": root, "relativePath": "src/utils.ts", "isDir": False})
        record("fs_create_entry creates file on disk", os.path.isfile(os.path.join(root, "src/utils.ts")))
        s.invoke("fs_create_entry", {"rootPath": root, "relativePath": "components", "isDir": True})
        record("fs_create_entry creates directory on disk", os.path.isdir(os.path.join(root, "components")))

        s.invoke("fs_rename_entry", {"rootPath": root, "oldRelativePath": "src/utils.ts",
                                     "newRelativePath": "src/helpers.ts"})
        record("fs_rename_entry renames on disk", os.path.isfile(os.path.join(root, "src/helpers.ts"))
               and not os.path.exists(os.path.join(root, "src/utils.ts")))

        payload = "// saved by e2e ✔ türkçe: ığüşöç\nexport const n = 42;\n"
        s.invoke("fs_write_file", {"rootPath": root, "relativePath": "src/helpers.ts", "content": payload})
        with open(os.path.join(root, "src/helpers.ts"), encoding="utf-8") as f:
            record("fs_write_file (Ctrl+S path) persists exact UTF-8 bytes to disk", f.read() == payload)
        kind, back = s.invoke("fs_read_file", {"rootPath": root, "relativePath": "src/helpers.ts"})
        record("fs_read_file returns what is on disk", kind == "ok" and back["content"] == payload)

        s.invoke("fs_delete_entry", {"rootPath": root, "relativePath": "src/helpers.ts"})
        record("fs_delete_entry removes from disk", not os.path.exists(os.path.join(root, "src/helpers.ts")))

        # ---- 3. Explorer reflection: external change -> fs://changed -> tree --------------------
        with open(os.path.join(root, "external.txt"), "w") as f:
            f.write("written outside the IDE")
        got = wait_until(lambda: any("external.txt" in p for ev in s.js("return window.__evt.fs") for p in ev["paths"]), 10)
        record("external file change reaches the webview as fs://changed (watcher)", bool(got))
        kind, tree = s.invoke("fs_read_tree", {"rootPath": root, "maxDepth": 6})
        names = [n["name"] for n in tree] if kind == "ok" else []
        record("Explorer tree (fs_read_tree) lists the externally created file; empty dir has children[]",
               "external.txt" in names and all("children" in n for n in tree), str(names))

        # ---- 4. security --------------------------------------------------------------------
        outside = tempfile.mkdtemp(prefix="blaze-outside-")
        with open(os.path.join(outside, "secret.txt"), "w") as f:
            f.write("TOP SECRET")
        os.symlink(outside, os.path.join(root, "escape"))
        kind, err = s.invoke("fs_read_file", {"rootPath": root, "relativePath": "escape/secret.txt"})
        record("symlink escape read is blocked", kind == "err" and err.get("code") == "E_INVALID_PATH", str(err))
        kind, err = s.invoke("fs_write_file", {"rootPath": root, "relativePath": "escape/pwned.txt", "content": "x"})
        record("symlink escape write is blocked and nothing is created outside",
               kind == "err" and not os.path.exists(os.path.join(outside, "pwned.txt")), str(err))
        kind, err = s.invoke("fs_write_file", {"rootPath": root, "relativePath": "../traversal.txt", "content": "x"})
        record("../ traversal write is blocked", kind == "err" and not os.path.exists(os.path.join(os.path.dirname(root), "traversal.txt")), str(err))
        kind, err = s.invoke("fs_read_file", {"rootPath": root, "relativePath": "/etc/passwd"})
        record("absolute path read is blocked", kind == "err", str(err))
        kind, err = s.invoke("fs_read_file", {"rootPath": outside, "relativePath": "secret.txt"})
        record("a root other than the active workspace is rejected", kind == "err" and "active workspace" in json.dumps(err), str(err))

        # ---- 5. real terminal over IPC ----------------------------------------------------------
        kind, shells = s.invoke("pty_detect_shells")
        record("pty_detect_shells finds real shells", kind == "ok" and len(shells) > 0, str(shells))

        kind, a = s.invoke("pty_spawn", {"cols": 80, "rows": 24, "shell": None})
        record("pty_spawn opens a shell in the ACTIVE PROJECT folder",
               kind == "ok" and os.path.realpath(a["cwd"]) == os.path.realpath(root), str(a))
        sid_a = a["sessionId"]
        s.invoke("pty_write", {"sessionId": sid_a, "data": "echo DESK_$((6*7))\n"})
        record("typed command is executed by the real shell and output streams to the webview",
               bool(wait_until(lambda: "DESK_42" in pty_text(s, sid_a), 10)), pty_text(s, sid_a)[-200:])
        s.invoke("pty_write", {"sessionId": sid_a, "data": "echo CWD_$(pwd)_END\n"})
        # computed token: the typed command contains "$(pwd)", only the shell's output has the real path,
        # so a prompt that prints the cwd cannot satisfy this check.
        record("shell cwd == project root (computed by the shell)", bool(wait_until(
            lambda: any(os.path.realpath(p) == os.path.realpath(root)
                        for p in re.findall(r"CWD_(.*?)_END", pty_text(s, sid_a))), 10)),
               "tail=" + repr(pty_text(s, sid_a)[-300:]))

        s.invoke("pty_resize", {"sessionId": sid_a, "cols": 100, "rows": 30})
        s.invoke("pty_write", {"sessionId": sid_a, "data": "stty size\n"})
        record("pty_resize reaches the child (stty size = 30 100)", bool(wait_until(lambda: "30 100" in pty_text(s, sid_a), 10)))

        kind, b = s.invoke("pty_spawn", {"cols": 80, "rows": 24, "shell": None})
        sid_b = b["sessionId"]
        s.invoke("pty_write", {"sessionId": sid_b, "data": "echo ONLY_B_$((5+5))\n"})
        wait_until(lambda: "ONLY_B_10" in pty_text(s, sid_b), 10)
        record("second terminal is an independent session (no output leakage)",
               "ONLY_B_10" in pty_text(s, sid_b) and "ONLY_B_10" not in pty_text(s, sid_a)
               and "DESK_42" not in pty_text(s, sid_b))

        before_len = len(pty_text(s, sid_a))
        before_events = s.js("return window.__evt.ptyEvents[arguments[0]]", sid_a)
        s.invoke("pty_write", {"sessionId": sid_a, "data": "head -c 1000000 /dev/zero | tr '\\0' '\\121'; echo; echo HEAVY_$((1+1))\n"})
        wait_until(lambda: "HEAVY_2" in pty_text(s, sid_a)[before_len:], 30)
        # count only what this command produced (earlier output, e.g. a random temp dir name, may contain 'Q')
        txt = pty_text(s, sid_a)[before_len:]
        events = s.js("return window.__evt.ptyEvents[arguments[0]]", sid_a) - before_events
        record("1 MB of terminal output arrives complete and batched (not one event per char)",
               txt.count("Q") == 1_000_000 and events < 2000, f"Q={txt.count('Q')} events={events}")

        s.invoke("pty_write", {"sessionId": sid_a, "data": "sleep 300 & echo BG_$!_END\n"})
        wait_until(lambda: "_END" in pty_text(s, sid_a)[-400:], 10)
        m = re.findall(r"BG_(\d+)_END", pty_text(s, sid_a))
        bg_pid = int(m[-1]) if m else None
        kind, _ = s.invoke("pty_close", {"sessionId": sid_a})
        record("pty_close kills the shell AND its background job",
               bool(wait_until(lambda: proc_dead(a["pid"]) and bg_pid and proc_dead(bg_pid), 10)),
               f"shell={a['pid']} bg={bg_pid}")
        record("exit event reports closedByUser", bool(wait_until(
            lambda: (s.js("return window.__evt.exits[arguments[0]] || null", sid_a) or {}).get("closedByUser") is True, 10)))
        kind, err = s.invoke("pty_write", {"sessionId": sid_a, "data": "x"})
        record("writing to a closed session returns a clear error", kind == "err" and err.get("code") == "E_NOT_FOUND", str(err))

        kind, err = s.invoke("ai_terminal_evaluate", {"permissionLevel": 2, "command": "ls"})
        record("AI terminal policy: level 2 denied", kind == "ok" and err.get("decision") == "denied", str(err))
        kind, dec = s.invoke("ai_terminal_evaluate", {"permissionLevel": 4, "command": "cargo check"})
        record("AI terminal policy: even level 4 only 'requires user approval'",
               kind == "ok" and dec.get("decision") == "requiresUserApproval", str(dec))
        kind, dec = s.invoke("ai_terminal_evaluate", {"permissionLevel": 4, "command": "cat ~/.ssh/id_rsa"})
        record("AI terminal policy: secret access denied", kind == "ok" and dec.get("decision") == "denied", str(dec))

        # ---- 5b. Sprint 3B: real git status / checkpoint / restore through the real IPC ----------------
        def git(*a):
            return subprocess.run(["git", "-C", root, *a], capture_output=True, text=True, check=True).stdout

        def tree_state():
            out = {}
            for dp, dn, fn in os.walk(root):
                dn[:] = [d for d in dn if d != ".git"]
                for n in fn:
                    fp = os.path.join(dp, n)
                    rel = os.path.relpath(fp, root)
                    out[rel] = ("link", os.readlink(fp)) if os.path.islink(fp) else ("file", open(fp, "rb").read())
            return out

        def porcelain():
            return git("status", "--porcelain=v1", "-uall")

        with open(os.path.join(root, "src/App.tsx"), "a") as f:
            f.write("// dirty unstaged\n")
        with open(os.path.join(root, "staged.txt"), "w") as f:
            f.write("staged content\n")
        git("add", "staged.txt")
        with open(os.path.join(root, "untracked_new.txt"), "w") as f:
            f.write("untracked\n")
        kind, gs = s.invoke("git_status", {"repoRoot": root})
        pl = [l for l in porcelain().splitlines()]
        record("git_status classifies staged/unstaged/untracked like real `git status --porcelain`",
               kind == "ok" and gs["staged"] == sum(1 for l in pl if l[0] in "AMDR")
               and gs["unstaged"] == sum(1 for l in pl if l[1] in "MD") and gs["untracked"] == sum(1 for l in pl if l.startswith("??")), f"{gs} / {pl}")
        kind, diffs = s.invoke("git_diff", {"repoRoot": root, "scope": "unstaged", "path": "src/App.tsx"})
        flat = json.dumps(diffs)
        record("git_diff returns the real unstaged hunk", kind == "ok" and "dirty unstaged" in flat, flat[:200])

        idx_before = open(os.path.join(root, ".git", "index"), "rb").read()
        head_before = git("rev-parse", "HEAD")
        por_before = porcelain()
        state_before = tree_state()
        kind, cp = s.invoke("git_create_checkpoint", {"repoRoot": root, "label": "e2e checkpoint"})
        record("git_create_checkpoint succeeds", kind == "ok" and cp.get("id"), str(cp))
        record("checkpoint left user's index bytes, HEAD, worktree and status untouched",
               open(os.path.join(root, ".git", "index"), "rb").read() == idx_before
               and git("rev-parse", "HEAD") == head_before and porcelain() == por_before
               and tree_state() == state_before)
        refs = git("for-each-ref", "refs/blaze/checkpoints")
        record("checkpoint stored under refs/blaze/checkpoints (not a branch/stash)",
               cp["id"] in refs and git("stash", "list") == "" and "blaze" not in git("branch", "--list"), refs)

        # mutate heavily: edit, delete tracked, remove untracked, create new, unstage
        os.remove(os.path.join(root, "src/App.tsx"))
        os.remove(os.path.join(root, "untracked_new.txt"))
        git("reset", "-q", "staged.txt")
        with open(os.path.join(root, "after_checkpoint.txt"), "w") as f:
            f.write("created later\n")
        kind, plan = s.invoke("git_plan_restore", {"repoRoot": root, "checkpointId": cp["id"]})
        record("git_plan_restore is read-only preview with changes and no blockers",
               kind == "ok" and plan["changes"] and not plan["blockers"] and not os.path.exists(os.path.join(root, "src/App.tsx")), str(plan)[:300])
        kind, err = s.invoke("git_restore_checkpoint", {"repoRoot": root, "checkpointId": cp["id"],
                                                         "planToken": plan["planToken"], "confirm": False})
        record("restore without confirm=true is refused and changes nothing",
               kind == "err" and not os.path.exists(os.path.join(root, "src/App.tsx")), str(err))
        kind, err = s.invoke("git_restore_checkpoint", {"repoRoot": root, "checkpointId": cp["id"],
                                                         "planToken": "bogus", "confirm": True})
        record("restore with a wrong plan token is refused", kind == "err"
               and not os.path.exists(os.path.join(root, "src/App.tsx")), str(err))
        kind, res = s.invoke("git_restore_checkpoint", {"repoRoot": root, "checkpointId": cp["id"],
                                                         "planToken": plan["planToken"], "confirm": True})
        record("confirmed restore with valid token succeeds", kind == "ok" and res["applied"] > 0, str(res)[:300])
        st_after = tree_state()
        record("every file of the checkpoint state is back byte-for-byte (incl. deleted tracked + untracked)",
               st_after == state_before, "")
        record("restored `git status --porcelain` equals the original (index restored too)",
               porcelain() == por_before and git("rev-parse", "HEAD") == head_before, porcelain())
        _, cps = s.invoke("git_list_checkpoints", {"repoRoot": root})
        record("pre-restore safety checkpoint exists and lets the user undo",
               any(c["id"] == res["preRestoreCheckpoint"]["id"] for c in cps) and len(cps) >= 2, str(cps)[:200])
        kind, err = s.invoke("git_plan_restore", {"repoRoot": root, "checkpointId": "../../etc/passwd"})
        record("hostile checkpoint id is rejected", kind == "err", str(err))
        kind, err = s.invoke("git_status", {"repoRoot": outside})
        record("git_status for a non-active root is rejected", kind == "err", str(err))

        # ---- 6. real UI: click Terminal tab, type into real xterm.js --------------------------------
        s.navigate(DEV_URL)
        term_tab = wait_until(lambda: s.js(
            "const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='Terminal');"
            "if(!b) return null; b.click(); return true;"), 20)
        record("UI: 'Terminal' tab is present and clickable", bool(term_tab))
        xterm = wait_until(lambda: s.find(".xterm"), 20)
        record("UI: xterm.js terminal is mounted (real PTY panel, not the old fake input)", bool(xterm))
        ta = wait_until(lambda: s.find(".xterm-helper-textarea"), 10)
        if ta:
            time.sleep(1.0)
            s.send_keys(ta, "echo UI_$((8*8))\uE007")
            seen = wait_until(lambda: "UI_64" in s.js("return document.querySelector('.xterm-rows').innerText"), 15)
            record("UI: keys typed in xterm.js reach the shell and the computed result is rendered", bool(seen))
            s.send_keys(ta, "echo UICWD_$(pwd)_END\uE007")
            seen = wait_until(lambda: f"UICWD_{os.path.realpath(root)}_END" in
                              s.js("return document.querySelector('.xterm-rows').innerText").replace("\n", ""), 10)
            record("UI: terminal opened by the UI starts in the active project folder (computed token)", bool(seen))
            _, listed = s.invoke("pty_list")
            ui_sessions = [i for i in (listed or []) if i["sessionId"] != sid_b]
            record("UI created its own PTY session via IPC", len(ui_sessions) >= 1, str(listed))
        else:
            record("UI: keys typed in xterm.js reach the shell", False, "no xterm textarea")
        os.makedirs(os.path.join(ROOT, "tests", "desktop", "artifacts"), exist_ok=True)
        s.screenshot(os.path.join(ROOT, "tests", "desktop", "artifacts", "terminal-desktop.png"))

        # ---- 7. app exit leaves no shells behind ----------------------------------------------------
        _, listed = s.invoke("pty_list")
        live_pids = [i["pid"] for i in (listed or [])]
        record("before exit: the shells from this test are really alive (guards against a vacuous check)",
               len(live_pids) >= 2 and b["pid"] in live_pids and all(not proc_dead(p) for p in live_pids), str(live_pids))
        s.close()
        s = None
        record("closing the app terminates every remaining shell",
               bool(wait_until(lambda: all(proc_dead(p) for p in live_pids), 10)), f"pids={live_pids}")

        # ---- 8. recent projects survive an app restart -------------------------------------------------
        s = Session()
        kind, recents = s.invoke("project_list_recent")
        record("recent projects persist across an application restart",
               kind == "ok" and any(r["path"] == root for r in recents), str(recents))
    finally:
        if s:
            s.close()
        driver.send_signal(signal.SIGTERM)
        try:
            driver.wait(timeout=10)
        except Exception:
            driver.kill()
        shutil.rmtree(TMP, ignore_errors=True)

    failed = [r for r in results if not r[1]]
    print(f"\nDESKTOP E2E: {len(results) - len(failed)} passed, {len(failed)} failed, {len(results)} total")
    for name, _, detail in failed:
        print(f"  FAILED: {name}  {detail}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
