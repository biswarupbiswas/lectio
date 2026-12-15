import { useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, Check, ChevronDown, ChevronRight, ExternalLink, FolderPlus, Loader2, RefreshCw, Settings2, Sparkles, X } from "lucide-react";
import { allAuthors, itemLink, relativeTime } from "../lib/format";
import type { Collection, DigestStatus, Settings, Suggestion } from "../lib/types";

interface Props {
  suggestions: Suggestion[];
  dismissed: Suggestion[];
  settings: Settings | null;
  hasApiKey: boolean;
  status: DigestStatus | null;
  collections: Collection[];
  onCheck: () => void;
  onAdd: (s: Suggestion, collectionIds: string[], download: boolean) => Promise<void>;
  onCreateCollection: (name: string) => Promise<Collection>;
  onDismiss: (ids: string[]) => void;
  onRestore: (ids: string[]) => void;
  onOpenSettings: () => void;
}

export function InboxView(p: Props) {
  const [source, setSource] = useState<string>("all");
  const [showLow, setShowLow] = useState(false);
  const [showDismissed, setShowDismissed] = useState(false);
  const [collectionId, setCollectionId] = useState<string>("");
  const [download, setDownload] = useState(true);

  const min = p.settings?.minRelevance ?? 0;
  const sources = useMemo(() => [...new Set(p.suggestions.map((s) => s.source))].sort(), [p.suggestions]);
  const bySource = p.suggestions.filter((s) => source === "all" || s.source === source);
  const visible = bySource.filter((s) => showLow || s.score >= min);
  const hiddenLow = bySource.length - bySource.filter((s) => s.score >= min).length;
  const noKeywords = p.settings && p.settings.keywords.length === 0;
  const report = p.status?.lastReport;
  const running = p.status?.running;

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header className="border-b border-line px-5 py-3">
        <div className="flex items-center gap-3">
          <div className="flex-1">
            <h1 className="text-base font-semibold">Inbox</h1>
            <p className="text-xs text-muted">
              New papers from {sourceText(p.settings)} that match your keywords. Nothing is added to your library until you click Add.
            </p>
          </div>
          <button className="btn" onClick={p.onCheck} disabled={!!running || !!noKeywords}>
            {running ? <Loader2 size={14} className="animate-spin" /> : <RefreshCw size={14} />}
            {running ? "Checking…" : "Check now"}
          </button>
        </div>
        <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
          {p.status?.lastRun ? <span>Last checked {relativeTime(p.status.lastRun)}. Checks run daily at {hourText(p.settings?.digestHour ?? 8)} while Lectio is open{p.settings?.background ? " or in the background" : ""}.</span> : <span>Not checked yet.</span>}
          {report && report.finishedAt > 0 && (
            <span>
              Last check: {report.checked} papers scanned, {report.added} new suggestion{report.added === 1 ? "" : "s"}
              {report.rankedBy ? `, ranked by ${report.rankedBy}` : ""}.
            </span>
          )}
          {!p.hasApiKey && !noKeywords && (
            <button className="text-accent" onClick={p.onOpenSettings}>
              Add a Claude, ChatGPT or Gemini API key in Settings for summaries and relevance ranking
            </button>
          )}
        </div>
        {report && report.errors.length > 0 && !noKeywords && (
          <div className="mt-2 flex gap-2 rounded bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:bg-amber-900/30 dark:text-amber-200">
            <AlertTriangle size={14} className="shrink-0" />
            <div>{report.errors.map((e, i) => <div key={i}>{e}</div>)}</div>
          </div>
        )}
        {p.suggestions.length > 0 && (
          <div className="mt-3 flex flex-wrap items-center gap-2 text-xs">
            <select className="field w-auto py-0.5" value={source} onChange={(e) => setSource(e.target.value)} aria-label="Source">
              <option value="all">All sources</option>
              {sources.map((s) => (
                <option key={s}>{s}</option>
              ))}
            </select>
            <span className="text-muted">|</span>
            <span className="text-muted">Add to</span>
            <select className="field w-auto py-0.5" value={collectionId} onChange={(e) => setCollectionId(e.target.value)} aria-label="Collection for added papers">
              <option value="">Library only (no collection)</option>
              {p.collections.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
            <label className="flex items-center gap-1">
              <input type="checkbox" checked={download} onChange={(e) => setDownload(e.target.checked)} /> Download arXiv PDFs
            </label>
            <span className="flex-1" />
            {visible.length > 1 && (
              <button className="btn py-0.5 text-xs" onClick={() => p.onDismiss(visible.map((s) => s.id))}>
                Dismiss all {visible.length}
              </button>
            )}
          </div>
        )}
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto bg-bg px-5 py-4">
        {noKeywords ? (
          <Empty
            title="Tell Lectio what to look for"
            body="Add your research keywords. Lectio then checks arXiv and your journals every day and lists matching papers here for you to approve."
            action={
              <button className="btn btn-primary" onClick={p.onOpenSettings}>
                <Settings2 size={14} /> Add keywords
              </button>
            }
          />
        ) : visible.length === 0 ? (
          <Empty
            title={running ? "Checking for new papers…" : "You're all caught up"}
            body={
              running
                ? "This takes up to a minute."
                : hiddenLow > 0
                  ? `${hiddenLow} lower-relevance suggestion${hiddenLow === 1 ? " is" : "s are"} hidden.`
                  : "New suggestions appear here after the next daily check."
            }
            action={
              hiddenLow > 0 && !running ? (
                <button className="btn" onClick={() => setShowLow(true)}>
                  Show them
                </button>
              ) : undefined
            }
          />
        ) : (
          <div className="mx-auto flex max-w-4xl flex-col gap-3">
            {visible.map((s) => (
              <Card
                key={s.id}
                s={s}
                min={min}
                collections={p.collections}
                onAdd={(ids) => p.onAdd(s, ids ?? (collectionId ? [collectionId] : []), download)}
                onCreateCollection={p.onCreateCollection}
                onDismiss={() => p.onDismiss([s.id])}
              />
            ))}
            {hiddenLow > 0 && (
              <button className="mx-auto text-xs text-accent" onClick={() => setShowLow((v) => !v)}>
                {showLow ? "Hide" : "Show"} {hiddenLow} lower-relevance suggestion{hiddenLow === 1 ? "" : "s"} (below {min})
              </button>
            )}
          </div>
        )}

        {p.dismissed.length > 0 && (
          <div className="mx-auto mt-8 max-w-4xl">
            <button className="flex items-center gap-1 text-xs text-muted" onClick={() => setShowDismissed((v) => !v)}>
              {showDismissed ? <ChevronDown size={12} /> : <ChevronRight size={12} />} Recently dismissed ({p.dismissed.length})
            </button>
            {showDismissed && (
              <div className="mt-2 flex flex-col gap-1">
                {p.dismissed.slice(0, 50).map((s) => (
                  <div key={s.id} className="flex items-center gap-2 text-xs text-muted">
                    <span className="min-w-0 flex-1 truncate">{s.paper.title}</span>
                    <button className="text-accent" onClick={() => p.onRestore([s.id])}>
                      Restore
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function Empty({ title, body, action }: { title: string; body: string; action?: React.ReactNode }) {
  return (
    <div className="mx-auto mt-16 max-w-md text-center">
      <Sparkles className="mx-auto mb-3 text-amber-500" />
      <h2 className="font-semibold">{title}</h2>
      <p className="mt-1 text-sm text-muted">{body}</p>
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

function Card({
  s,
  min,
  collections,
  onAdd,
  onCreateCollection,
  onDismiss,
}: {
  s: Suggestion;
  min: number;
  collections: Collection[];
  /** Adds to the given collections, or to the default chosen at the top when omitted. */
  onAdd: (collectionIds?: string[]) => Promise<void>;
  onCreateCollection: (name: string) => Promise<Collection>;
  onDismiss: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const [menu, setMenu] = useState(false);
  const add = async (ids?: string[]) => {
    setMenu(false);
    setAdding(true);
    try {
      await onAdd(ids);
    } finally {
      setAdding(false);
    }
  };
  const rated = !!s.summary;
  const score = Math.round(s.score * 10) / 10;
  const tone = !rated ? "bg-surface-2 text-ink" : score >= 7 ? "bg-green-600 text-white" : score >= min ? "bg-accent text-white" : "bg-surface-2 text-muted";
  const link = itemLink(s.paper);
  return (
    <article className="card card-hover p-4">
      <div className="flex items-start gap-3">
        <div className={`mt-0.5 w-9 shrink-0 rounded py-1 text-center text-xs font-bold ${tone}`} title={rated ? "The AI's relevance rating (0–10)" : "Keyword match score (no AI rating)"}>
          {rated ? score : "kw"}
        </div>
        <div className="min-w-0 flex-1">
          <div className="mb-0.5 flex flex-wrap items-center gap-2 text-[11px] text-muted">
            <span className={`rounded px-1.5 py-px font-medium ${s.source === "arXiv" ? "bg-red-50 text-red-700 dark:bg-red-950 dark:text-red-300" : "bg-indigo-50 text-indigo-700 dark:bg-indigo-950 dark:text-indigo-300"}`}>
              {s.source}
            </span>
            {s.published && <span>{s.published}</span>}
            {s.matchedKeywords.map((k) => (
              <span key={k} className="rounded bg-amber-50 px-1.5 py-px text-amber-800 dark:bg-amber-950 dark:text-amber-300">
                {k}
              </span>
            ))}
          </div>
          <button className="text-left text-[15px] font-semibold leading-snug hover:text-accent" onClick={() => setOpen((o) => !o)}>
            {s.paper.title}
          </button>
          <div className="mt-0.5 text-xs text-muted">{allAuthors(s.paper.creators, 6)}</div>
          {rated && (
            <div className="mt-2 space-y-1 text-[13px]">
              <p>{s.summary}</p>
              <p className="text-muted">
                <span className="font-medium text-ink">Why: </span>
                {s.reason}
              </p>
            </div>
          )}
          {(open || !rated) && s.paper.abstract && (
            <p className={`mt-2 text-[13px] leading-relaxed text-muted ${open ? "" : "line-clamp-3"}`}>{s.paper.abstract}</p>
          )}
          {s.paper.abstract && (
            <button className="mt-1 text-xs text-accent" onClick={() => setOpen((o) => !o)}>
              {open ? "Hide abstract" : rated ? "Show abstract" : "Show more"}
            </button>
          )}
        </div>
        <div className="flex shrink-0 flex-col gap-1.5">
          <button className="btn btn-primary justify-center" disabled={adding} onClick={() => void add()}>
            {adding ? <Loader2 size={14} className="animate-spin" /> : <Check size={14} />} Add
          </button>
          <div className="relative">
            <button className="btn w-full justify-center" disabled={adding} aria-expanded={menu} onClick={() => setMenu((m) => !m)} title="Add to a collection of your choice">
              <FolderPlus size={14} /> Add to…
            </button>
            {menu && <CollectionMenu collections={collections} onPick={(ids) => void add(ids)} onCreate={onCreateCollection} onClose={() => setMenu(false)} />}
          </div>
          <button className="btn justify-center" onClick={onDismiss}>
            <X size={14} /> Dismiss
          </button>
          {link && (
            <button className="btn btn-ghost justify-center text-xs" onClick={() => void openUrl(link)}>
              <ExternalLink size={12} /> Open
            </button>
          )}
        </div>
      </div>
    </article>
  );
}

/** 8 → "8 AM", 13 → "1 PM", 0 → "midnight". */
function hourText(h: number): string {
  if (h === 0) return "midnight";
  if (h === 12) return "noon";
  return `${h % 12} ${h < 12 ? "AM" : "PM"}`;
}

/** "arXiv (math.NA) and 17 journals" */
function sourceText(s: Settings | null): string {
  if (!s) return "arXiv and your journals";
  const parts: string[] = [];
  if (s.arxivCategories.length) parts.push(`arXiv (${s.arxivCategories.join(", ")})`);
  if (s.journals.length) parts.push(s.journals.length <= 2 ? s.journals.map((j) => j.name).join(" and ") : `${s.journals.length} journals`);
  return parts.join(" and ") || "your sources";
}

/** Tick collections to add the paper to; "New collection" creates one on the spot. */
function CollectionMenu({
  collections,
  onPick,
  onCreate,
  onClose,
}: {
  collections: Collection[];
  onPick: (ids: string[]) => void;
  onCreate: (name: string) => Promise<Collection>;
  onClose: () => void;
}) {
  const [chosen, setChosen] = useState<string[]>([]);
  const [name, setName] = useState("");
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const away = (e: MouseEvent) => ref.current && !ref.current.contains(e.target as Node) && onClose();
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [onClose]);
  const depth = (c: Collection): number => (c.parentId ? 1 + depth(collections.find((x) => x.id === c.parentId) ?? { ...c, parentId: null }) : 0);
  const ordered = treeOrder(collections);
  const create = async () => {
    const n = name.trim();
    if (!n) return;
    const c = await onCreate(n);
    setChosen((x) => [...x, c.id]);
    setName("");
  };
  return (
    <div ref={ref} className="absolute right-0 top-full z-40 mt-1 w-64 rounded-xl border border-line bg-surface p-2 text-[13px] shadow-xl">
      <div className="max-h-56 overflow-y-auto">
        {ordered.map((c) => (
          <label key={c.id} className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-1 hover:bg-surface-2" style={{ paddingLeft: 6 + depth(c) * 14 }}>
            <input type="checkbox" checked={chosen.includes(c.id)} onChange={(e) => setChosen((x) => (e.target.checked ? [...x, c.id] : x.filter((y) => y !== c.id)))} />
            <span className="truncate">{c.name}</span>
          </label>
        ))}
        {collections.length === 0 && <p className="px-1.5 py-1 text-xs text-muted">No collections yet. Make one below.</p>}
      </div>
      <form
        className="mt-1.5 flex gap-1 border-t border-line pt-2"
        onSubmit={(e) => {
          e.preventDefault();
          void create();
        }}
      >
        <input className="field py-0.5 text-xs" placeholder="New collection…" value={name} onChange={(e) => setName(e.target.value)} />
        <button className="btn px-2 py-0.5 text-xs" disabled={!name.trim()}>
          Create
        </button>
      </form>
      <button className="btn btn-primary mt-2 w-full justify-center" disabled={!chosen.length} onClick={() => onPick(chosen)}>
        <Check size={14} /> Add to {chosen.length || ""} collection{chosen.length === 1 ? "" : "s"}
      </button>
    </div>
  );
}

/** Collections ordered as a tree: each parent followed by its children. */
export function treeOrder(collections: Collection[]): Collection[] {
  const out: Collection[] = [];
  const walk = (parent: string | null) => {
    for (const c of collections.filter((x) => x.parentId === parent)) {
      out.push(c);
      walk(c.id);
    }
  };
  walk(null);
  return out;
}
