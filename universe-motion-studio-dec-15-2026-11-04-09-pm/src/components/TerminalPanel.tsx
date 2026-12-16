import React, { useCallback, useEffect, useRef, useState } from 'react';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { Plus, RotateCw, X } from 'lucide-react';
import {
  isTauriRuntime,
  listenStudioEvent,
  PtyExitEvent,
  PtyOutputEvent,
  PtySessionInfo,
  studioApi,
} from '../engine/tauriBridge';

interface TerminalPanelProps {
  visible: boolean;
  projectKey: string;
}

interface UiSession {
  id: string;
  title: string;
  cwd: string;
  exited: boolean;
  exitCode: number | null;
}

interface TermEntry {
  term: Terminal;
  fit: FitAddon;
}

function decodeBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

const MAX_PENDING_BYTES = 2 * 1024 * 1024;

function exitMessage(code: number | null): Uint8Array {
  return new TextEncoder().encode(
    `\r\n\x1b[2m[Süreç sonlandı${code !== null ? ` (çıkış kodu ${code})` : ''}]\x1b[0m\r\n`
  );
}

export const TerminalPanel: React.FC<TerminalPanelProps> = ({ visible, projectKey }) => {
  const inTauri = isTauriRuntime();
  const [sessions, setSessions] = useState<UiSession[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const termsRef = useRef<Map<string, TermEntry>>(new Map());
  const pendingRef = useRef<Map<string, { chunks: Uint8Array[]; bytes: number }>>(new Map());
  const pendingExitsRef = useRef<Map<string, number | null>>(new Map());
  const closedIdsRef = useRef<Set<string>>(new Set());
  const didAutoSpawnRef = useRef(false);
  const sessionsRef = useRef<UiSession[]>([]);
  const rootRef = useRef<HTMLDivElement>(null);
  const spawningRef = useRef(false);
  const visibleRef = useRef(visible);
  const activeIdRef = useRef<string | null>(null);
  sessionsRef.current = sessions;
  visibleRef.current = visible;
  activeIdRef.current = activeId;

  const writeToTerm = useCallback((id: string, bytes: Uint8Array) => {
    if (closedIdsRef.current.has(id)) return; // late output of a terminal the user already closed
    const entry = termsRef.current.get(id);
    if (entry) {
      entry.term.write(bytes);
      return;
    }
    // Output that arrives before the xterm instance exists is buffered, but never unbounded.
    const pending = pendingRef.current.get(id) ?? { chunks: [], bytes: 0 };
    if (pending.bytes + bytes.length <= MAX_PENDING_BYTES) {
      pending.chunks.push(bytes);
      pending.bytes += bytes.length;
      pendingRef.current.set(id, pending);
    }
  }, []);

  const fitActive = useCallback(() => {
    const id = activeIdRef.current;
    if (!id || !visibleRef.current) return;
    const entry = termsRef.current.get(id);
    if (!entry) return;
    try {
      entry.fit.fit();
    } catch {
      // container not measurable yet
    }
  }, []);

  // PTY output / exit events (one subscription for all sessions)
  useEffect(() => {
    if (!inTauri) return;
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    (async () => {
      const offOut = await listenStudioEvent<PtyOutputEvent>('pty://output', (ev) => {
        writeToTerm(ev.sessionId, decodeBase64(ev.dataBase64));
      });
      const offExit = await listenStudioEvent<PtyExitEvent>('pty://exit', (ev) => {
        if (closedIdsRef.current.has(ev.sessionId)) return;
        if (!sessionsRef.current.some((s) => s.id === ev.sessionId)) {
          // the exit raced ahead of the UI registering the session: apply it when the session appears
          pendingExitsRef.current.set(ev.sessionId, ev.exitCode);
          return;
        }
        writeToTerm(ev.sessionId, exitMessage(ev.exitCode));
        setSessions((prev) =>
          prev.map((s) => (s.id === ev.sessionId ? { ...s, exited: true, exitCode: ev.exitCode } : s))
        );
      });
      if (disposed) {
        offOut();
        offExit();
      } else {
        unlisteners.push(offOut, offExit);
      }
    })();

    return () => {
      disposed = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [inTauri, writeToTerm]);

  const spawnSession = useCallback(async (): Promise<string | null> => {
    if (spawningRef.current) return activeIdRef.current;
    spawningRef.current = true;
    setError(null);
    try {
      const info: PtySessionInfo = await studioApi.ptySpawn(80, 24);
      const earlyExit = pendingExitsRef.current.get(info.sessionId);
      const hasEarlyExit = pendingExitsRef.current.has(info.sessionId);
      pendingExitsRef.current.delete(info.sessionId);
      const ui: UiSession = {
        id: info.sessionId,
        title: `${info.shell} ${sessionsRef.current.length + 1}`,
        cwd: info.cwd,
        exited: hasEarlyExit,
        exitCode: hasEarlyExit ? (earlyExit ?? null) : null,
      };
      if (hasEarlyExit) {
        writeToTerm(info.sessionId, exitMessage(earlyExit ?? null));
      }
      setSessions((prev) => [...prev, ui]);
      setActiveId(info.sessionId);
      return info.sessionId;
    } catch (err) {
      const msg =
        typeof err === 'object' && err !== null && 'message' in err
          ? String((err as { message: unknown }).message)
          : String(err);
      setError(msg);
      return null;
    } finally {
      spawningRef.current = false;
    }
  }, [writeToTerm]);

  useEffect(() => {
    if (!inTauri) return;
    const onTermCmd = (ev: Event) => {
      const detail = (
        ev as CustomEvent<{ type: 'new-session' } | { type: 'run-text'; text: string }>
      ).detail;
      if (!detail) return;
      if (detail.type === 'new-session') {
        didAutoSpawnRef.current = true;
        void spawnSession();
        return;
      }
      if (detail.type === 'run-text' && detail.text.trim()) {
        didAutoSpawnRef.current = true;
        void (async () => {
          let targetId = activeIdRef.current;
          const activeObj = sessionsRef.current.find((s) => s.id === targetId && !s.exited);
          if (!activeObj) {
            const fallback = sessionsRef.current.find((s) => !s.exited);
            targetId = fallback ? fallback.id : await spawnSession();
          }
          if (targetId) {
            const line = detail.text.endsWith('\n') ? detail.text : `${detail.text}\n`;
            await studioApi.ptyWrite(targetId, line).catch(() => undefined);
          }
        })();
      }
    };
    window.addEventListener('blaze:terminal-command', onTermCmd);
    return () => window.removeEventListener('blaze:terminal-command', onTermCmd);
  }, [inTauri, spawnSession]);

  // open the first terminal the first time the tab is shown (closing the last tab must NOT respawn)
  useEffect(() => {
    if (inTauri && visible && !didAutoSpawnRef.current && sessions.length === 0 && !error) {
      didAutoSpawnRef.current = true;
      void spawnSession();
    }
  }, [inTauri, visible, sessions.length, error, spawnSession]);

  const attachTerminal = useCallback((id: string, el: HTMLDivElement) => {
    if (termsRef.current.has(id)) return;
    const term = new Terminal({
      fontFamily: '"JetBrains Mono", "Fira Code", ui-monospace, monospace',
      fontSize: 12,
      cursorBlink: true,
      scrollback: 5000,
      allowProposedApi: false,
      theme: { background: '#161616', foreground: '#CCCCCC', cursor: '#CCCCCC' },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    term.onData((data) => {
      void studioApi.ptyWrite(id, data).catch(() => undefined);
    });
    term.onResize(({ cols, rows }) => {
      void studioApi.ptyResize(id, cols, rows).catch(() => undefined);
    });
    termsRef.current.set(id, { term, fit });
    const pending = pendingRef.current.get(id);
    if (pending) {
      pending.chunks.forEach((chunk) => term.write(chunk));
      pendingRef.current.delete(id);
    }
    try {
      fit.fit();
    } catch {
      // hidden container – fitted later when visible
    }
  }, []);

  const closeSession = useCallback(
    (id: string) => {
      void studioApi.ptyClose(id).catch(() => undefined); // already-exited sessions are fine
      closedIdsRef.current.add(id);
      const entry = termsRef.current.get(id);
      entry?.term.dispose();
      termsRef.current.delete(id);
      pendingRef.current.delete(id);
      pendingExitsRef.current.delete(id);
      const remainingAfter = sessionsRef.current.filter((s) => s.id !== id);
      if (activeIdRef.current === id) {
        setActiveId(remainingAfter.length > 0 ? remainingAfter[remainingAfter.length - 1].id : null);
      }
      // functional update: two closes landing before a render must not resurrect the first closed tab
      setSessions((prev) => prev.filter((s) => s.id !== id));
    },
    []
  );

  // refit / focus when the tab becomes visible or the active session changes
  useEffect(() => {
    if (!visible || !activeId) return;
    const raf = requestAnimationFrame(() => {
      fitActive();
      termsRef.current.get(activeId)?.term.focus();
    });
    return () => cancelAnimationFrame(raf);
  }, [visible, activeId, fitActive]);

  // refit when the panel itself is resized (sashes, window)
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const observer = new ResizeObserver(() => fitActive());
    observer.observe(root);
    return () => observer.disconnect();
  }, [fitActive]);

  // leaving the IDE screen unmounts the panel: never leave orphaned shells behind
  useEffect(() => {
    const terms = termsRef.current;
    return () => {
      sessionsRef.current.forEach((s) => {
        void studioApi.ptyClose(s.id).catch(() => undefined);
      });
      terms.forEach((entry) => entry.term.dispose());
      terms.clear();
    };
  }, []);

  if (!inTauri) {
    return (
      <div className={`${visible ? 'flex' : 'hidden'} flex-1 items-center justify-center p-4 bg-[#161616]`}>
        <p className="text-[11.5px] text-[#8A8E96] text-center leading-relaxed max-w-md">
          Gerçek terminal (PTY) yalnızca masaüstü Universe Motion Studio uygulamasında çalışır.
          Tarayıcı önizlemesinde shell başlatılamaz; bu yüzden burada simüle edilmiş bir terminal gösterilmiyor.
        </p>
      </div>
    );
  }

  return (
    <div ref={rootRef} className={`${visible ? 'flex' : 'hidden'} flex-1 flex-col min-h-0 bg-[#161616]`}>
      <div className="h-6 px-1 flex items-center gap-0.5 border-b border-[#26282C] bg-[#1B1C1E] shrink-0 overflow-x-auto">
        {sessions.map((s) => (
          <div
            key={s.id}
            className={`group flex items-center rounded-xs text-[11px] shrink-0 ${
              s.id === activeId ? 'bg-[#263547] text-[#E8ECEF]' : 'text-[#8A8E96] hover:bg-[#232529]'
            }`}
          >
            <button
              type="button"
              title={s.cwd}
              onClick={() => setActiveId(s.id)}
              className="px-2 py-0.5 font-mono whitespace-nowrap cursor-pointer"
            >
              {s.title}
              {s.exited ? ' ✕' : ''}
            </button>
            <button
              type="button"
              aria-label={`${s.title} terminalini kapat`}
              onClick={() => closeSession(s.id)}
              className="pr-1.5 text-[#6E727A] hover:text-[#E2E4E8] cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          </div>
        ))}
        <button
          type="button"
          aria-label="Yeni terminal aç"
          title={`${projectKey} klasöründe yeni terminal`}
          onClick={() => void spawnSession()}
          className="p-1 text-[#8A8E96] hover:text-[#E2E4E8] cursor-pointer"
        >
          <Plus className="w-3.5 h-3.5" />
        </button>
      </div>

      {error && (
        <div role="alert" className="m-2 p-2 rounded-xs bg-[#302022] border border-[#5C3539] text-[11.5px] text-[#E0A8AC] flex items-start justify-between gap-2">
          <span>Terminal başlatılamadı: {error}</span>
          <button
            type="button"
            onClick={() => {
              setError(null);
              void spawnSession();
            }}
            className="inline-flex items-center gap-1 shrink-0 text-[#E8ECEF] hover:underline cursor-pointer"
          >
            <RotateCw className="w-3 h-3" /> Tekrar dene
          </button>
        </div>
      )}

      <div className="flex-1 min-h-0 relative">
        {sessions.map((s) => (
          <div
            key={s.id}
            ref={(el) => {
              if (el) attachTerminal(s.id, el);
            }}
            className={`absolute inset-0 px-1.5 py-1 ${s.id === activeId ? 'block' : 'hidden'}`}
          />
        ))}
      </div>
    </div>
  );
};
