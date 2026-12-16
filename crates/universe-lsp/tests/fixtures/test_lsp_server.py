#!/usr/bin/env python3
import json
import os
import sys
import time

IGNORE_EXIT = "--ignore-exit" in sys.argv
STALL_AFTER_INIT = "--stall-after-init" in sys.argv
docs = {}


def log(msg: str) -> None:
    sys.stderr.write(f"[test-lsp pid={os.getpid()}] {msg}\n")
    sys.stderr.flush()


def send(obj: dict) -> None:
    body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
    header = f"Content-Length: {len(body)}\r\n\r\n".encode("ascii")
    sys.stdout.buffer.write(header + body)
    sys.stdout.buffer.flush()


def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        stripped = line.rstrip(b"\r\n")
        if not stripped:
            break
        if b":" in stripped:
            k, v = stripped.split(b":", 1)
            headers[k.decode("ascii").strip().lower()] = v.decode("ascii").strip()
    length = int(headers.get("content-length", "0"))
    if length <= 0:
        return None
    body = sys.stdin.buffer.read(length)
    if len(body) < length:
        return None
    return json.loads(body.decode("utf-8"))


def publish_diags(uri: str, version: int, text: str) -> None:
    diags = []
    if "ERROR_HERE" in text:
        diags.append({
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 10}},
            "severity": 1,
            "source": "test-lsp",
            "message": "Found ERROR_HERE marker (ığüşöç)",
        })
    if "STALE_DIAG_TEST" in text and version >= 2:
        # Deliberately emit a stale version=1 diagnostic first, then a fresh one if requested
        send({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "version": 1,
                "diagnostics": [{
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}},
                    "severity": 1,
                    "message": "STALE_DIAG_SHOULD_BE_DROPPED",
                }],
            },
        })
    send({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "version": version,
            "diagnostics": diags,
        },
    })


def main() -> None:
    log("starting test LSP server")
    shutting_down = False
    while True:
        msg = read_msg()
        if msg is None:
            log("stdin EOF")
            break
        method = msg.get("method")
        req_id = msg.get("id")
        params = msg.get("params") or {}

        if method == "initialize":
            log(f"initialize rootUri={params.get('rootUri')}")
            send({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "capabilities": {
                        "textDocumentSync": 1,
                        "completionProvider": {"triggerCharacters": ["."]},
                    },
                    "serverInfo": {"name": "blaze-test-lsp", "version": "1.0"},
                },
            })
        elif method == "initialized":
            log("initialized")
            if STALL_AFTER_INIT:
                log("stalling stdin intentionally for backpressure test")
                time.sleep(30)
        elif method == "textDocument/didOpen":
            td = params["textDocument"]
            uri = td["uri"]
            ver = td["version"]
            txt = td["text"]
            docs[uri] = (ver, txt)
            if "CRASH_NOW" in txt:
                log("crashing on CRASH_NOW")
                sys.exit(42)
            publish_diags(uri, ver, txt)
        elif method == "textDocument/didChange":
            td = params["textDocument"]
            uri = td["uri"]
            ver = td["version"]
            txt = params["contentChanges"][-1]["text"]
            docs[uri] = (ver, txt)
            if "CRASH_NOW" in txt:
                log("crashing on CRASH_NOW")
                sys.exit(42)
            publish_diags(uri, ver, txt)
        elif method == "textDocument/didSave":
            uri = params["textDocument"]["uri"]
            ver, txt = docs.get(uri, (1, ""))
            log(f"saved {uri} v{ver}")
        elif method == "textDocument/didClose":
            uri = params["textDocument"]["uri"]
            docs.pop(uri, None)
            log(f"closed {uri}")
        elif method == "textDocument/completion":
            uri = params["textDocument"]["uri"]
            ver, txt = docs.get(uri, (0, ""))
            send({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "isIncomplete": False,
                    "items": [{"label": f"complete_v{ver}_{len(txt)}"}],
                },
            })
        elif method == "custom/echo":
            # Slight varied sleep to exercise out-of-order response matching
            delay = float(params.get("delayMs", 0)) / 1000.0
            if delay > 0:
                time.sleep(delay)
            send({"jsonrpc": "2.0", "id": req_id, "result": params})
        elif method == "custom/hang":
            log("hanging intentionally for timeout test")
            time.sleep(10)
        elif method == "shutdown":
            shutting_down = True
            log("shutdown requested")
            send({"jsonrpc": "2.0", "id": req_id, "result": None})
        elif method == "exit":
            log(f"exit requested (ignore={IGNORE_EXIT})")
            if not IGNORE_EXIT:
                sys.exit(0 if shutting_down else 1)
        elif req_id is not None:
            send({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {"code": -32601, "message": f"Method not found: {method}"},
            })


if __name__ == "__main__":
    main()
