import { useEffect, useState } from "react";
import { ask, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { FileCode2, FolderOpen, Loader2, Plus, RefreshCw, X } from "lucide-react";
import { api, errorText } from "../lib/api";
import { relativeTime } from "../lib/format";
import type { AppInfo, BibExport, Collection, Settings, UpdateInfo } from "../lib/types";
import { AiSetup } from "./AiSetup";
import { Dialog, Label } from "./Dialog";
import { Toggle } from "./Inputs";
import { InterestsEditor } from "./InterestsEditor";
import { SyncPanel } from "./SyncPanel";
import { treeOrder } from "./Inbox";

export type Section = "ai" | "interests" | "check" | "sync" | "bib" | "about";

interface Props {
  collections: Collection[];
  info: AppInfo | null;
  initialSection?: Section;
  onClose: () => void;
  onSaved: (s: Settings) => void;
  /** A newer version was found with "Check for updates": show the update notice. */
  onUpdateFound: (u: UpdateInfo) => void;
  toast: (text: string, kind?: "info" | "error") => void;
}

export function SettingsDialog(p: Props) {
  const [section, setSection] = useState<Section>(p.initialSection ?? "ai");
  const [s, setS] = useState<Settings | null>(null);
  const [exports, setExports] = useState<BibExport[]>([]);
  const [bibCollection, setBibCollection] = useState("");
  const [error, setError] = useState("");
  const [updateState, setUpdateState] = useState<"" | "checking" | "latest" | "found" | string>("");

  useEffect(() => {
    void api.getSettings().then(setS);
    void api.listBibExports().then(setExports);
  }, []);

  if (!s) return null;
  const update = (patch: Partial<Settings>) => setS({ ...s, ...patch });

  const save = async () => {
    setError("");
    try {
      await api.saveSettings(s);
      p.onSaved(s);
      p.onClose();
    } catch (e) {
      setError(errorText(e));
    }
  };

  const addExport = async (collectionId: string | null) => {
    const name = collectionId ? (p.collections.find((c) => c.id === collectionId)?.name ?? "references") : "library";
    const path = await saveDialog({ defaultPath: "references.bib", filters: [{ name: "BibTeX", extensions: ["bib"] }], title: `Keep a .bib file in sync with “${name}”` });
    if (!path) return;
    if (await api.fileIsForeign(path)) {
      const ok = await ask(
        `${path} already exists and wasn't written by Lectio.\n\nLectio will replace its contents with the entries from “${name}”, and keep replacing them whenever your library changes. Continue?`,
        { title: "Replace existing .bib file?", kind: "warning", okLabel: "Replace and sync", cancelLabel: "Cancel" },
      );
      if (!ok) return;
    }
    try {
      await api.addBibExport(collectionId, path);
      setExports(await api.listBibExports());
      p.toast(`${path.split(/[\\/]/).pop()} is now kept in sync.`);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const place = p.info?.os === "macos" ? "menu bar" : "system tray";
  const nav: [Section, string][] = [
    ["ai", "AI"],
    ["interests", "Interests"],
    ["check", "Daily check"],
    ["sync", "Sync"],
    ["bib", "LaTeX .bib files"],
    ["about", "About"],
  ];

  return (
    <Dialog
      title="Settings"
      onClose={p.onClose}
      width="max-w-3xl"
      footer={
        <>
          {error && <span className="mr-auto self-center text-xs text-red-600">{error}</span>}
          <button className="btn" onClick={p.onClose}>
            Cancel
          </button>
          <button className="btn btn-primary" onClick={save}>
            Save
          </button>
        </>
      }
    >
      <div className="flex min-h-[440px] gap-5">
        <div className="flex w-36 shrink-0 flex-col gap-0.5">
          {nav.map(([k, label]) => (
            <button key={k} className={`rounded-lg px-2 py-1.5 text-left text-[13px] ${section === k ? "bg-accent text-white" : "hover:bg-surface-2"}`} onClick={() => setSection(k)}>
              {label}
            </button>
          ))}
        </div>

        <div className="min-w-0 flex-1">
          {section === "ai" && (
            <>
              <p className="mb-4 text-[13px] text-muted">
                The AI reads each suggested paper's title and abstract, rates its relevance to you from 0 to 10, and writes a two-sentence summary. Without one, suggestions are still found by keyword,
                just not ranked or summarised.
              </p>
              <AiSetup value={{ provider: s.provider, model: s.model }} onChange={(v) => update(v)} />
              {s.provider && (
                <button className="mt-4 text-xs text-muted hover:text-ink" onClick={() => update({ provider: "", model: "" })}>
                  Stop using AI (keyword matching only)
                </button>
              )}
              <Label hint="Suggestions rated lower are tucked away (you can still show them).">Hide below relevance {s.minRelevance}</Label>
              <input type="range" min={0} max={9} step={1} className="w-full" value={s.minRelevance} onChange={(e) => update({ minRelevance: Number(e.target.value) })} />
            </>
          )}

          {section === "interests" && <InterestsEditor value={s} onChange={update} />}

          {section === "sync" && (
            <SyncPanel
              onJoined={async () => {
                // Interests may have come from another computer: show them, so Save doesn't put the old ones back.
                const fresh = await api.getSettings();
                setS(fresh);
                p.onSaved(fresh);
              }}
            />
          )}

          {section === "check" && (
            <>
              <div className="mb-4 flex items-center gap-2 text-[13px]">
                <span>Check for new papers every day at</span>
                <select className="field w-auto" value={s.digestHour} onChange={(e) => update({ digestHour: Number(e.target.value) })}>
                  {Array.from({ length: 24 }, (_, h) => (
                    <option key={h} value={h}>
                      {String(h).padStart(2, "0")}:00
                    </option>
                  ))}
                </select>
              </div>
              <p className="-mt-2 mb-4 text-xs text-muted">If the computer is off or asleep then, the check runs as soon as Lectio is running again.</p>
              <div className="mb-4 flex items-center gap-2 text-[13px]">
                <span>The very first check looks back</span>
                <select className="field w-auto" value={s.lookbackDays} onChange={(e) => update({ lookbackDays: Number(e.target.value) })}>
                  {[1, 3, 7, 14].map((d) => (
                    <option key={d} value={d}>
                      {d} day{d === 1 ? "" : "s"}
                    </option>
                  ))}
                </select>
              </div>
              <Toggle
                checked={s.background}
                onChange={(background) => update({ background })}
                title="Run in the background"
                text={`Lectio starts hidden when you log in and stays in the ${place} when you close its window, so the daily check happens even when you're not using it. Choose Quit Lectio from the ${place} icon to close it fully.`}
              />
              {p.info && <p className="-mt-2 mb-4 ml-12 text-xs text-muted">{p.info.autostart ? "Lectio is set to start at login." : s.background ? "Lectio will be set to start at login when you save." : "Lectio doesn't start at login."}</p>}
              <Toggle
                checked={s.notifySuggestions}
                onChange={(notifySuggestions) => update({ notifySuggestions })}
                title="Notify me about new suggestions"
                text="A desktop notification when the daily check finds papers above your relevance threshold. They still wait in the Inbox for you to approve."
              />
              <button
                className="btn ml-12"
                onClick={async () => {
                  await api.testNotification();
                  p.toast("Test notification sent. Check your desktop.");
                }}
              >
                Send a test notification
              </button>
            </>
          )}

          {section === "bib" && (
            <>
              <p className="text-[13px] text-muted">
                Point a LaTeX project at a .bib file and Lectio keeps it up to date: whenever you add, edit or remove a paper in that collection, the file is rewritten. Use{" "}
                <code className="rounded bg-surface-2 px-1">\cite{"{key}"}</code> with the keys shown in Lectio.
              </p>
              <div className="mt-3 flex flex-col gap-1.5">
                {exports.map((e) => (
                  <div key={e.id} className="flex items-center gap-2 rounded-lg border border-line px-2 py-1.5">
                    <FileCode2 size={15} className="text-muted" />
                    <div className="min-w-0 flex-1">
                      <div className="truncate font-mono text-xs" title={e.path}>
                        {e.path}
                      </div>
                      <div className="text-[11px] text-muted">
                        {e.collectionId ? (p.collections.find((c) => c.id === e.collectionId)?.name ?? "?") : "Whole library"}
                        {e.lastWritten ? ` · updated ${relativeTime(e.lastWritten)}` : ""}
                      </div>
                    </div>
                    <button
                      className="btn btn-ghost px-1"
                      title="Stop syncing (the file is left as it is)"
                      onClick={async () => {
                        await api.deleteBibExport(e.id);
                        setExports(await api.listBibExports());
                      }}
                    >
                      <X size={14} />
                    </button>
                  </div>
                ))}
                {exports.length === 0 && <p className="text-xs text-muted">No .bib files are synced yet.</p>}
              </div>
              <div className="mt-3 flex items-center gap-2">
                <select className="field w-auto" value={bibCollection} onChange={(e) => setBibCollection(e.target.value)} aria-label="Collection">
                  <option value="">Whole library</option>
                  {treeOrder(p.collections).map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
                <button className="btn" onClick={() => void addExport(bibCollection || null)}>
                  <Plus size={14} /> Choose .bib file…
                </button>
              </div>
            </>
          )}

          {section === "about" && p.info && (
            <div className="space-y-3 text-[13px]">
              <div className="flex items-center gap-2">
                <button
                  className="btn"
                  disabled={updateState === "checking"}
                  onClick={async () => {
                    setUpdateState("checking");
                    try {
                      const u = await api.checkUpdate();
                      if (u) {
                        p.onUpdateFound(u);
                        setUpdateState("found");
                      } else setUpdateState("latest");
                    } catch (e) {
                      setUpdateState(errorText(e));
                    }
                  }}
                >
                  {updateState === "checking" ? <Loader2 size={14} className="animate-spin" /> : <RefreshCw size={14} />} Check for updates
                </button>
                <span className="text-xs text-muted">
                  {updateState === "latest"
                    ? `You have the newest version (${p.info.version}).`
                    : updateState === "found"
                      ? "A newer version is available: see the notice at the top of the window."
                      : updateState === "checking"
                        ? ""
                        : updateState}
                </span>
              </div>
              <p>
                <b>Lectio</b> {p.info.version}. Daily paper suggestions from arXiv and journals (via Crossref and OpenAlex), rated by Claude, ChatGPT or Gemini.
              </p>
              <div>
                <div className="text-xs font-medium">Your library (database and PDFs)</div>
                <div className="flex items-center gap-2">
                  <code className="min-w-0 flex-1 truncate rounded bg-surface-2 px-1.5 py-0.5 text-xs">{p.info.dataDir}</code>
                  <button className="btn py-0.5 text-xs" onClick={() => void api.openDataDir()}>
                    <FolderOpen size={13} /> Open
                  </button>
                </div>
                <p className="mt-1 text-xs text-muted">Back up this folder to keep your library.</p>
              </div>
              <div>
                <div className="text-xs font-medium">API keys (readable only by you)</div>
                <code className="block truncate rounded bg-surface-2 px-1.5 py-0.5 text-xs">{p.info.keyDir}</code>
              </div>
              <p className="text-xs text-muted">
                What leaves your computer: searches to arXiv, Crossref and OpenAlex, a check with GitHub for new versions of Lectio, and the titles and abstracts of new papers (plus the titles of papers you recently added) to the AI you chose. Your
                notes, PDFs and collections stay on this computer, unless you turn on Sync (then everything but PDFs and keys goes to your sync folder).
              </p>
            </div>
          )}
        </div>
      </div>
    </Dialog>
  );
}
