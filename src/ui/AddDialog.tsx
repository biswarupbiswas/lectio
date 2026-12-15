import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FileUp, Loader2 } from "lucide-react";
import { api, errorText } from "../lib/api";
import { bibToItem, parseBibtex } from "../lib/bibtex";
import { shortAuthors } from "../lib/format";
import { emptyItem, type Collection, type Item } from "../lib/types";
import { Dialog, Label } from "./Dialog";

type Tab = "id" | "bibtex" | "manual";

interface Props {
  collections: Collection[];
  defaultCollection: string | null;
  initialTab?: Tab;
  /** Prefilled DOI or arXiv id (from search). */
  initialInput?: string;
  onClose: () => void;
  /** Called with the ids of newly added items. */
  onAdded: (ids: string[], message: string) => void;
}

export function AddDialog(p: Props) {
  const [tab, setTab] = useState<Tab>(p.initialTab ?? "id");
  const [ids, setIds] = useState(p.initialInput ?? "");
  const [bib, setBib] = useState("");
  const [bibName, setBibName] = useState("");
  const [collectionId, setCollectionId] = useState(p.defaultCollection ?? "");
  const [tag, setTag] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [progress, setProgress] = useState("");

  let parsed: Item[] = [];
  let parseError = "";
  if (tab === "bibtex" && bib.trim()) {
    try {
      parsed = parseBibtex(bib).map(bibToItem);
    } catch (e) {
      parseError = errorText(e);
    }
  }

  const finish = async (items: Item[], failures: string[]) => {
    const tags = tag.trim() ? [tag.trim()] : undefined;
    const r = await api.importItems(items, collectionId || null, tags);
    const parts = [`Added ${r.added} item${r.added === 1 ? "" : "s"}`];
    if (r.duplicates) parts.push(`${r.duplicates} already in your library`);
    if (failures.length) parts.push(`${failures.length} not found`);
    p.onAdded(r.ids, parts.join(", ") + ".");
    if (failures.length) setError(failures.join("\n"));
    else p.onClose();
  };

  const addByIds = async () => {
    const lines = ids.split(/[\n,]+/).map((l) => l.trim()).filter(Boolean);
    if (!lines.length) return;
    setBusy(true);
    setError("");
    const found: Item[] = [];
    const failures: string[] = [];
    for (const [i, line] of lines.entries()) {
      setProgress(`Looking up ${i + 1} of ${lines.length}…`);
      try {
        found.push(await api.lookupIdentifier(line));
      } catch (e) {
        failures.push(`${line}: ${errorText(e)}`);
      }
    }
    setProgress("");
    try {
      await finish(found, failures);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const chooseBib = async () => {
    const path = await openDialog({ filters: [{ name: "BibTeX", extensions: ["bib", "bibtex", "txt"] }], multiple: false });
    if (typeof path !== "string") return;
    try {
      setBib(await api.readTextFile(path));
      setBibName(path.split(/[\\/]/).pop() ?? path);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const addManual = async () => {
    setBusy(true);
    try {
      const item = await api.saveItem({ ...emptyItem(), title: "New item" });
      if (collectionId) await api.addToCollection([item.id], collectionId);
      p.onAdded([item.id], "Created a new item. Fill in its details on the right.");
      p.onClose();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  const primary =
    tab === "id" ? (
      <button className="btn btn-primary" disabled={busy || !ids.trim()} onClick={addByIds}>
        {busy && <Loader2 size={14} className="animate-spin" />} {progress || "Add"}
      </button>
    ) : tab === "bibtex" ? (
      <button
        className="btn btn-primary"
        disabled={busy || !parsed.length}
        onClick={async () => {
          setBusy(true);
          try {
            await finish(parsed, []);
          } catch (e) {
            setError(errorText(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        Import {parsed.length || ""} {parsed.length === 1 ? "entry" : "entries"}
      </button>
    ) : (
      <button className="btn btn-primary" disabled={busy} onClick={addManual}>
        Create item
      </button>
    );

  return (
    <Dialog
      title="Add to library"
      onClose={p.onClose}
      footer={
        <>
          <button className="btn" onClick={p.onClose}>
            Cancel
          </button>
          {primary}
        </>
      }
    >
      <div className="mb-3 flex gap-1 rounded-lg bg-surface-2 p-0.5 text-xs" role="tablist">
        {(
          [
            ["id", "DOI or arXiv"],
            ["bibtex", "BibTeX"],
            ["manual", "Manual entry"],
          ] as const
        ).map(([k, label]) => (
          <button
            key={k}
            role="tab"
            aria-selected={tab === k}
            className={`flex-1 rounded py-1 ${tab === k ? "bg-surface font-medium shadow-sm" : "text-muted"}`}
            onClick={() => {
              setTab(k);
              setError("");
            }}
          >
            {label}
          </button>
        ))}
      </div>

      {tab === "id" && (
        <>
          <Label hint="One per line. DOIs, arXiv ids, or doi.org / arxiv.org links all work.">Identifiers</Label>
          <textarea
            autoFocus
            className="field font-mono"
            rows={5}
            placeholder={"10.1016/j.jcp.2024.113456\narXiv:2510.01234\nhttps://doi.org/10.1007/s10915-025-02891-2"}
            value={ids}
            onChange={(e) => setIds(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && void addByIds()}
          />
        </>
      )}

      {tab === "bibtex" && (
        <>
          <div className="flex items-center gap-2">
            <button className="btn" onClick={chooseBib}>
              <FileUp size={14} /> Open .bib file…
            </button>
            {bibName && <span className="truncate text-xs text-muted">{bibName}</span>}
          </div>
          <Label hint="Or paste entries here. Citation keys are kept, so your existing \cite commands keep working.">BibTeX</Label>
          <textarea
            className="field font-mono text-xs"
            rows={8}
            placeholder="@article{shu1988efficient, ...}"
            value={bib}
            onChange={(e) => {
              setBib(e.target.value);
              setBibName("");
            }}
          />
          {parseError && <p className="mt-1 text-xs text-red-600">{parseError}</p>}
          {parsed.length > 0 && (
            <div className="mt-2 max-h-36 overflow-y-auto rounded border border-line text-xs">
              {parsed.map((it) => (
                <div key={it.citekey} className="flex gap-2 border-b border-line px-2 py-1 last:border-0">
                  <span className="w-36 shrink-0 truncate font-mono text-muted">{it.citekey}</span>
                  <span className="min-w-0 flex-1 truncate">{it.title}</span>
                  <span className="w-28 shrink-0 truncate text-muted">
                    {shortAuthors(it.creators)} {it.year}
                  </span>
                </div>
              ))}
            </div>
          )}
        </>
      )}

      {tab === "manual" && <p className="text-muted">Creates an empty item that you fill in by hand in the details panel.</p>}

      <div className="mt-4 grid grid-cols-2 gap-3">
        <div>
          <Label>Add to collection</Label>
          <select className="field" value={collectionId} onChange={(e) => setCollectionId(e.target.value)}>
            <option value="">None</option>
            {p.collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </div>
        {tab !== "manual" && (
          <div>
            <Label>Tag (optional)</Label>
            <input className="field" value={tag} onChange={(e) => setTag(e.target.value)} placeholder="e.g. thesis" />
          </div>
        )}
      </div>
      {error && <pre className="mt-3 whitespace-pre-wrap rounded bg-red-50 p-2 text-xs text-red-800 dark:bg-red-950 dark:text-red-200">{error}</pre>}
    </Dialog>
  );
}
