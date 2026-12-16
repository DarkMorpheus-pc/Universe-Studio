import React, { useCallback, useEffect, useRef, useState } from 'react';
import { AlertTriangle, History, Plus, RefreshCw, RotateCcw, ShieldAlert, X } from 'lucide-react';
import {
  CheckpointInfo,
  GitStatusSummary,
  RestorePlan,
  studioApi,
} from '../engine/tauriBridge';

interface GitCheckpointsPanelProps {
  repoRoot: string;
  /** called after a successful restore so the editor/explorer reload the files from disk */
  onRestored: (result: { applied: number; preRestoreId: string; changedPaths: string[]; discardedDrafts: boolean }) => void;
  /** project-relative paths of editor tabs with unsaved (Monaco) drafts */
  dirtyPaths: string[];
  /** the disk may have changed without a successful restore (failed restore + best-effort rollback) */
  onReload: () => void;
  onLog: (level: 'info' | 'success' | 'warn' | 'error', message: string) => void;
}

function errMsg(err: unknown): string {
  if (typeof err === 'object' && err !== null && 'message' in err) {
    return String((err as { message: unknown }).message);
  }
  return String(err);
}

const KIND_LABEL: Record<CheckpointInfo['kind'], string> = {
  manual: 'Manuel',
  preRestore: 'Geri yükleme öncesi',
  auto: 'Otomatik',
};

export const GitCheckpointsPanel: React.FC<GitCheckpointsPanelProps> = ({ repoRoot, onRestored, onLog, dirtyPaths, onReload }) => {
  const [status, setStatus] = useState<GitStatusSummary | null>(null);
  const [checkpoints, setCheckpoints] = useState<CheckpointInfo[]>([]);
  const [label, setLabel] = useState('');
  const [busy, setBusy] = useState(false);
  const [plan, setPlan] = useState<RestorePlan | null>(null);
  const [planError, setPlanError] = useState<string | null>(null);
  /** the plan can no longer be applied (stale/failed); the user must re-plan */
  const [stale, setStale] = useState(false);
  const [discardDrafts, setDiscardDrafts] = useState(false);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);
  /** synchronous re-entrancy guard (React state updates are async, a fast double click could slip through) */
  const busyRef = useRef(false);
  const conflictingDrafts = plan ? plan.changes.map((c) => c.path).filter((p) => dirtyPaths.includes(p)) : [];

  const refresh = useCallback(async () => {
    try {
      const [st, list] = await Promise.all([studioApi.gitStatus(repoRoot), studioApi.listCheckpoints(repoRoot)]);
      setStatus(st);
      setCheckpoints(list);
    } catch (err) {
      onLog('error', `Git durumu okunamadı: ${errMsg(err)}`);
    }
  }, [repoRoot, onLog]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const create = async () => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setNotice(null);
    try {
      const cp = await studioApi.createCheckpoint(repoRoot, label.trim() || 'Manuel checkpoint');
      onLog(
        cp.partial ? 'warn' : 'success',
        `Checkpoint ${cp.shortOid} oluşturuldu (${cp.fileCount} dosya)${cp.partial ? ` — kısmi: ${cp.skipped.length} öğe kapsam dışı` : ''}`
      );
      setNotice({ kind: 'success', text: `Checkpoint ${cp.shortOid} oluşturuldu (${cp.fileCount} dosya)` });
      setLabel('');
      await refresh();
    } catch (err) {
      setNotice({ kind: 'error', text: `Checkpoint oluşturulamadı: ${errMsg(err)}` });
      onLog('error', `Checkpoint oluşturulamadı: ${errMsg(err)}`);
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  const openPlan = async (cp: Pick<CheckpointInfo, 'id'>) => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setPlanError(null);
    setStale(false);
    setDiscardDrafts(false);
    setNotice(null);
    try {
      setPlan(await studioApi.planRestore(repoRoot, cp.id));
    } catch (err) {
      setPlan(null);
      setNotice({ kind: 'error', text: `Geri yükleme planı oluşturulamadı: ${errMsg(err)}` });
      onLog('error', `Geri yükleme planı oluşturulamadı: ${errMsg(err)}`);
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  const cancelPlan = () => {
    if (busyRef.current) return;
    setPlan(null);
    setPlanError(null);
    setStale(false);
    setDiscardDrafts(false);
  };

  const confirmRestore = async () => {
    if (!plan) return;
    if (busyRef.current || stale) return;
    if (conflictingDrafts.length > 0 && !discardDrafts) return; // explicit consent required to drop unsaved drafts
    busyRef.current = true;
    setBusy(true);
    setPlanError(null);
    try {
      const result = await studioApi.restoreCheckpoint(repoRoot, plan.checkpoint.id, plan.planToken, true);
      const text = `Geri yüklendi: ${result.applied} dosya değişti. Geri almak için "${result.preRestoreCheckpoint.shortOid}" checkpoint'ini kullanın`;
      onLog('success', text);
      const changedPaths = plan.changes.map((c) => c.path);
      setPlan(null);
      setStale(false);
      setNotice({ kind: 'success', text });
      await refresh();
      onRestored({
        applied: result.applied,
        preRestoreId: result.preRestoreCheckpoint.id,
        changedPaths,
        discardedDrafts: conflictingDrafts.length > 0 && discardDrafts,
      });
      setDiscardDrafts(false);
    } catch (err) {
      const msg = errMsg(err);
      // after ANY failed restore this plan is dead (stale token / failure): the user must re-plan
      setStale(true);
      setPlanError(msg);
      onLog('error', `Geri yükleme başarısız: ${msg}`);
      // the disk may have been partially changed (rollback is best-effort): make the editor reload from disk
      if (msg.includes('Geri yükleme') && msg.includes('yolunda başarısız')) onReload();
      void refresh();
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  return (
    <div data-testid="git-panel" className="flex-1 overflow-y-auto p-2 space-y-2 text-xs">
      {status && (
        <div className="p-2 rounded-sm bg-[#18191B] border border-[#282A2E] text-[11px] text-[#B8BCC4] space-y-0.5">
          {status.isRepo ? (
            <>
              <div className="font-mono text-[#DCDFE6]">
                {status.branch ?? '(dal yok)'}
                {status.unborn ? ' · henüz commit yok' : ` · ${status.headOid?.slice(0, 7)}`}
              </div>
              <div>
                {status.staged} staged · {status.unstaged} değişmiş · {status.deleted} silinmiş · {status.untracked} izlenmeyen
                {status.conflicted > 0 && <span className="text-[#E0A8AC]"> · {status.conflicted} çakışma</span>}
              </div>
              {status.nestedRepos.length > 0 && (
                <div className="text-[#C4A46D]">İç içe repo (checkpoint dışı): {status.nestedRepos.join(', ')}</div>
              )}
            </>
          ) : (
            <div>Bu klasör bir git deposu değil; checkpoint oluşturulamaz.</div>
          )}
        </div>
      )}

      <div className="flex items-center gap-1">
        <input
          type="text"
          data-testid="checkpoint-label"
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          placeholder="Checkpoint adı…"
          aria-label="Checkpoint adı"
          className="flex-1 min-w-0 px-1.5 py-0.5 text-[11px] bg-[#141517] border border-[#2D3036] rounded-xs text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
        />
        <button
          type="button"
          data-testid="checkpoint-create"
          disabled={busy || !status?.isRepo}
          onClick={() => void create()}
          title="Çalışma alanının geri döndürülebilir görüntüsünü al (commit/stash yapmaz)"
          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-xs bg-[#2B5B84] text-white text-[11px] disabled:opacity-40 cursor-pointer"
        >
          <Plus className="w-3 h-3" /> Al
        </button>
        <button
          type="button"
          onClick={() => void refresh()}
          aria-label="Yenile"
          className="p-1 text-[#8A8E96] hover:text-[#E2E4E8] cursor-pointer"
        >
          <RefreshCw className="w-3 h-3" />
        </button>
      </div>

      {notice && (
        <div
          data-testid="git-notice"
          data-kind={notice.kind}
          role={notice.kind === 'error' ? 'alert' : 'status'}
          className={`p-2 rounded-sm border text-[11px] whitespace-pre-wrap break-words ${
            notice.kind === 'error'
              ? 'bg-[#302022] border-[#5C3539] text-[#E0A8AC]'
              : 'bg-[#1E2A22] border-[#2F4A38] text-[#9FD3AE]'
          }`}
        >
          {notice.text}
        </div>
      )}

      {checkpoints.length === 0 ? (
        <div className="p-2 rounded-sm bg-[#18191B] border border-[#282A2E] text-[11px] text-[#7E828C]">
          Henüz checkpoint yok.
        </div>
      ) : (
        checkpoints.map((cp) => (
          <div key={cp.id} data-testid="checkpoint-row" data-checkpoint-id={cp.id} data-kind={cp.kind} className="p-2 rounded-sm bg-[#18191B] border border-[#282A2E] space-y-1">
            <div className="flex items-center justify-between gap-1 text-[11px]">
              <span className="font-mono text-[#8A99AD]">{cp.shortOid}</span>
              <span className="text-[10px] text-[#7E828C]">{KIND_LABEL[cp.kind]}</span>
            </div>
            <div className="text-[11px] text-[#DCDFE6] leading-snug break-words">{cp.label}</div>
            <div className="text-[10px] text-[#7E828C]">
              {new Date(cp.createdUtc).toLocaleString('tr-TR')} · {cp.fileCount} dosya
              {cp.partial && <span className="text-[#C4A46D]"> · kısmi</span>}
            </div>
            <button
              type="button"
              data-testid="checkpoint-detail-toggle"
              aria-expanded={detailId === cp.id}
              onClick={() => setDetailId(detailId === cp.id ? null : cp.id)}
              className="mr-3 text-[11px] text-[#8A99AD] hover:underline cursor-pointer"
            >
              {detailId === cp.id ? 'Detayı gizle' : 'Detay'}
            </button>
            {detailId === cp.id && (
              <dl data-testid="checkpoint-detail" className="my-1 p-1.5 rounded-xs bg-[#141517] border border-[#26282C] text-[10.5px] text-[#9AA0AA] space-y-0.5 break-all">
                <div>Kimlik: <span className="font-mono">{cp.id}</span></div>
                <div>Ref: <span className="font-mono">{cp.refName}</span></div>
                <div>Commit: <span className="font-mono">{cp.oid}</span></div>
                <div>Dal / HEAD: {cp.branch ?? '—'} / <span className="font-mono">{cp.headOid?.slice(0, 7) ?? '—'}</span></div>
                <div>Dosya: {cp.fileCount} · İndex kaydedildi: {cp.indexCaptured ? 'evet' : 'hayır'}</div>
                {cp.skipped.length > 0 && (
                  <div className="text-[#C4A46D]">
                    Kapsam dışı ({cp.skippedTotal}):
                    <ul className="list-disc pl-4">
                      {cp.skipped.map((it, i) => <li key={`${it.path}-${i}`}>{it.path} — {it.reason}</li>)}
                    </ul>
                  </div>
                )}
              </dl>
            )}
            <button
              type="button"
              data-testid="checkpoint-restore"
              disabled={busy}
              onClick={() => void openPlan(cp)}
              className="inline-flex items-center gap-1 text-[11px] text-[#B89B67] hover:underline disabled:opacity-40 cursor-pointer"
            >
              <RotateCcw className="w-3 h-3" /> Önizle ve geri yükle…
            </button>
          </div>
        ))
      )}

      {plan && (
        <div data-testid="restore-modal" role="dialog" aria-modal="true" aria-label="Geri yükleme planı" className="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
          <div className="w-full max-w-lg max-h-[80vh] bg-[#1E1F22] border border-[#33363D] rounded-md shadow-2xl flex flex-col overflow-hidden">
            <div className="px-4 py-3 bg-[#252526] border-b border-[#2F3136] flex items-start justify-between gap-2">
              <div>
                <div className="flex items-center gap-1.5 text-sm font-semibold text-[#E2E4E8]">
                  <History className="w-4 h-4" /> Geri yükleme planı
                </div>
                <div className="text-[11px] text-[#8F939B] mt-0.5">
                  {plan.checkpoint.shortOid} · {plan.checkpoint.label}
                </div>
              </div>
              <button type="button" aria-label="Kapat" data-testid="restore-close" disabled={busy} onClick={cancelPlan} className="p-1 text-[#8F939B] hover:text-[#E2E4E8] cursor-pointer">
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-3 space-y-2 text-[11.5px]">
              {plan.blockers.length > 0 && (
                <div role="alert" className="p-2 rounded-xs bg-[#302022] border border-[#5C3539] text-[#E0A8AC] space-y-1">
                  <div className="flex items-center gap-1 font-semibold"><ShieldAlert className="w-3.5 h-3.5" /> Geri yükleme engellendi (veri kaybı / güvenlik riski)</div>
                  <ul className="list-disc pl-4 space-y-0.5">
                    {plan.blockers.map((b) => <li key={b}>{b}</li>)}
                  </ul>
                </div>
              )}
              {plan.warnings.length > 0 && (
                <div className="p-2 rounded-xs bg-[#26231C] border border-[#4D422C] text-[#D4BE94] space-y-1">
                  <div className="flex items-center gap-1 font-semibold"><AlertTriangle className="w-3.5 h-3.5" /> Uyarılar</div>
                  <ul className="list-disc pl-4 space-y-0.5">
                    {plan.warnings.map((w) => <li key={w}>{w}</li>)}
                  </ul>
                </div>
              )}
              <div className="text-[#B8BCC4]">
                {plan.changes.length === 0
                  ? 'Çalışma alanı zaten bu checkpoint ile aynı; değişecek dosya yok.'
                  : `${plan.changes.length} dosya değişecek. Önce mevcut durumunuz otomatik olarak "geri yükleme öncesi" checkpoint'ine alınır; bu işlem de geri alınabilir.`}
              </div>
              <ul className="font-mono text-[11px] space-y-0.5">
                {plan.changes.map((c) => (
                  <li key={c.path} className={c.action === 'delete' ? 'text-[#D89696]' : 'text-[#98C3A1]'}>
                    {c.action === 'delete' ? '− silinecek ' : '＋ yazılacak '}
                    {c.path}
                  </li>
                ))}
              </ul>
              <div className="text-[10.5px] text-[#7E828C]">
                Dosya sistemi işlemleri atomik değildir: bir hata olursa uygulanan değişiklikler geri alınmaya çalışılır
                ve sizi geri yükleme öncesi checkpoint'e yönlendiririz. Ignore edilmiş dosyalara dokunulmaz.
              </div>
              {conflictingDrafts.length > 0 && (
                <div data-testid="restore-drafts-warning" role="alert" className="p-2 rounded-xs bg-[#2B2519] border border-[#6B5A2E] text-[#E3CD8F] space-y-1">
                  <div className="font-semibold">Kaydedilmemiş editör değişiklikleriniz bu geri yüklemeyle çakışıyor</div>
                  <ul className="list-disc pl-4 font-mono text-[11px]">
                    {conflictingDrafts.map((p) => <li key={p}>{p}</li>)}
                  </ul>
                  <label className="flex items-start gap-1.5 cursor-pointer">
                    <input
                      type="checkbox"
                      data-testid="restore-discard-drafts"
                      checked={discardDrafts}
                      disabled={busy}
                      onChange={(e) => setDiscardDrafts(e.target.checked)}
                      className="mt-0.5"
                    />
                    <span>Bu dosyalardaki kaydedilmemiş değişiklikleri at ve diskteki geri yüklenen sürümü aç. (İşaretlemezseniz hiçbir şey geri yüklenmez; önce kaydedin veya vazgeçin.)</span>
                  </label>
                </div>
              )}
              {planError && (
                <div data-testid="restore-error" role="alert" className="p-2 rounded-xs bg-[#302022] border border-[#5C3539] text-[#E0A8AC] whitespace-pre-wrap">
                  {planError}
                </div>
              )}
            </div>

            <div className="px-4 py-2.5 bg-[#252526] border-t border-[#2F3136] flex justify-end gap-2">
              <button type="button" data-testid="restore-cancel" disabled={busy} onClick={cancelPlan} className="px-3 py-1.5 rounded-sm bg-[#2D2F34] text-[#CCCCCC] text-xs cursor-pointer">
                Vazgeç
              </button>
              {stale && (
                <button
                  type="button"
                  data-testid="restore-replan"
                  disabled={busy}
                  onClick={() => void openPlan(plan.checkpoint)}
                  className="px-3 py-1.5 rounded-sm bg-[#2B5B84] text-white text-xs cursor-pointer disabled:opacity-40"
                >
                  Planı yenile
                </button>
              )}
              <button
                type="button"
                data-testid="restore-confirm"
                disabled={busy || stale || plan.blockers.length > 0 || plan.changes.length === 0 || (conflictingDrafts.length > 0 && !discardDrafts)}
                onClick={() => void confirmRestore()}
                className="px-3.5 py-1.5 rounded-sm bg-[#8A4B3C] hover:bg-[#A15B4A] text-white text-xs font-medium disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
              >
                Onayla ve geri yükle
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
