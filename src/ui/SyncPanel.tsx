import { useEffect, useState } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Loader2, Monitor, RefreshCw } from "lucide-react";
import { api, errorText } from "../lib/api";
import { relativeTime } from "../lib/format";
import type { SyncStatus } from "../lib/types";

/** Picks a folder for syncing, offering ~/Dropbox/Apps/Lectio when Dropbox is there. */
export async function chooseSyncFolder(suggested: string | null): Promise<string | null> {
  const picked = await open({
    directory: true,
    defaultPath: suggested ?? undefined,
    title: "Choose a folder in Dropbox (or another cloud drive) for your Lectio library",
  });
  return typeof picked === "string" ? picked : null;
}

/**
 * Settings → Sync: use one library on several computers through a folder that
 * Dropbox, Google Drive, OneDrive or iCloud Drive keeps in sync. PDFs stay on each computer.
 * `onJoined` is called after a first sync, which may have brought interests from another computer.
 */
export function SyncPanel({ onJoined }: { onJoined: () => void }) {
  const [st, setSt] = useState<SyncStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    void api.syncStatus().then(setSt);
    const t = setInterval(() => void api.syncStatus().then(setSt), 5000);
    return () => clearInterval(t);
  }, []);

  if (!st) return null;

  const run = async (f: () => Promise<SyncStatus>, joined = false) => {
    setBusy(true);
    setError("");
    try {
      setSt(await f());
      if (joined) onJoined();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const choose = async () => {
    const folder = await chooseSyncFolder(st.folder || st.suggestedFolder);
    if (folder) await run(() => api.syncSetFolder(folder), true);
  };

  const stop = async () => {
    const ok = await ask("This computer stops syncing. Its library stays here as it is, and the other computers keep theirs.", {
      title: "Stop syncing?",
      okLabel: "Stop syncing",
      cancelLabel: "Cancel",
    });
    if (ok) await run(() => api.syncSetFolder(null));
  };

  return (
    <div className="space-y-4 text-[13px]">
      <p className="text-muted">
        Use the same library on several computers. Choose a folder inside Dropbox (or Google Drive, OneDrive, iCloud Drive) here and on your other computers. Lectio keeps one small file per computer
        there and merges them every few seconds. PDFs are not uploaded: they stay on the computer that downloaded them.
      </p>

      {!st.folder ? (
        <div className="space-y-2">
          <button className="btn btn-primary" disabled={busy} onClick={choose}>
            {busy ? <Loader2 size={14} className="animate-spin" /> : <FolderOpen size={14} />} Choose sync folder…
          </button>
          {st.suggestedFolder && <p className="text-xs text-muted">Suggested: {st.suggestedFolder}</p>}
        </div>
      ) : (
        <div className="space-y-3">
          <div>
            <div className="text-xs font-medium">Sync folder</div>
            <div className="flex items-center gap-2">
              <code className="min-w-0 flex-1 truncate rounded bg-surface-2 px-1.5 py-0.5 text-xs">{st.folder}</code>
              <button className="btn py-0.5 text-xs" disabled={busy} onClick={choose}>
                Change…
              </button>
            </div>
          </div>
          <div className="flex items-center gap-3">
            <button className="btn" disabled={busy} onClick={() => void run(api.syncNow, true)}>
              {busy ? <Loader2 size={14} className="animate-spin" /> : <RefreshCw size={14} />} Sync now
            </button>
            <span className="text-xs text-muted">{st.error ? "" : st.lastSync ? `Synced ${relativeTime(st.lastSync)}.` : "Not synced yet."}</span>
          </div>
          {st.error && <p className="text-xs text-red-600">{st.error}</p>}
          <div>
            <div className="mb-1 text-xs font-medium">Computers</div>
            <ul className="space-y-1 text-xs">
              <li className="flex items-center gap-2">
                <Monitor size={13} className="text-muted" /> {st.deviceName} <span className="text-muted">(this computer)</span>
              </li>
              {st.devices.map((d) => (
                <li key={d.name + d.writtenAt} className="flex items-center gap-2">
                  <Monitor size={13} className="text-muted" /> {d.name} <span className="text-muted">changed {relativeTime(d.writtenAt)}</span>
                </li>
              ))}
            </ul>
            {st.devices.length === 0 && <p className="mt-1 text-xs text-muted">No other computer yet. Choose this folder in Lectio on your other computer, once Dropbox has synced it there.</p>}
          </div>
          <button className="text-xs text-muted hover:text-ink" disabled={busy} onClick={stop}>
            Stop syncing on this computer
          </button>
        </div>
      )}

      {error && <p className="text-xs text-red-600">{error}</p>}
      <p className="text-xs text-muted">Synced: papers, tags, collections, notes, the inbox and your interests. Not synced: PDFs, API keys (add yours on each computer) and .bib file locations.</p>
    </div>
  );
}
