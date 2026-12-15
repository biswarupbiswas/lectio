import { useCallback, useEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  BookOpenText,
  FolderOpen,
  CheckCircle2,
  Clipboard,
  Download,
  ExternalLink,
  FileText,
  FolderPlus,
  Paperclip,
  Plus,
  Quote,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { api, errorText } from "../lib/api";
import { creatorsToText, formatDate, itemLink, parseCreatorLines } from "../lib/format";
import { CHECKED_FIELDS, FIELD_LABELS, compareWithRecord, sameTitle, type CheckedField } from "../lib/doiCheck";
import { ITEM_TYPES, type Attachment, type Collection, type Item, type Note } from "../lib/types";

interface Props {
  item: Item;
  collections: Collection[];
  allTags: string[];
  onSaved: (item: Item) => void;
  onChanged: () => void;
  onDelete: (ids: string[]) => void;
  onClose: () => void;
  toast: (text: string, kind?: "info" | "error") => void;
}

type Draft = Item & { creatorsText: string };

function toDraft(item: Item): Draft {
  return { ...item, creatorsText: creatorsToText(item.creators) };
}

export function ItemPane(p: Props) {
  const { item } = p;
  const [draft, setDraft] = useState<Draft>(() => toDraft(item));
  const [notes, setNotes] = useState<Note[]>([]);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [busy, setBusy] = useState(false);
  const dirty = useRef(false);

  // Reset the draft when another item is selected or the item changes elsewhere.
  useEffect(() => {
    if (!dirty.current) setDraft(toDraft(item));
  }, [item]);
  useEffect(() => {
    dirty.current = false;
    setDraft(toDraft(item));
    void api.listNotes(item.id).then(setNotes);
    void api.listAttachments(item.id).then(setAttachments);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [item.id]);

  const save = useCallback(
    async (d: Draft) => {
      if (!dirty.current) return;
      dirty.current = false;
      const { creatorsText, ...rest } = d;
      try {
        const saved = await api.saveItem({ ...rest, creators: parseCreatorLines(creatorsText) });
        p.onSaved(saved);
        if (saved.citekey !== d.citekey && d.citekey.trim()) {
          p.toast(`The key “${d.citekey}” is taken, so this item uses “${saved.citekey}”.`);
        }
      } catch (e) {
        p.toast(errorText(e), "error");
      }
    },
    [p],
  );

  const set = <K extends keyof Draft>(key: K, value: Draft[K]) => {
    dirty.current = true;
    setDraft((d) => ({ ...d, [key]: value }));
  };
  const saveNow = (patch: Partial<Draft>) => {
    dirty.current = true;
    const d = { ...draft, ...patch };
    setDraft(d);
    void save(d);
  };
  const blur = () => void save(draft);

  const refreshAttachments = async () => {
    setAttachments(await api.listAttachments(item.id));
    p.onChanged();
  };

  const attachPdf = async () => {
    const path = await openDialog({ filters: [{ name: "PDF", extensions: ["pdf"] }], multiple: false });
    if (typeof path !== "string") return;
    try {
      await api.attachFile(item.id, path);
      await refreshAttachments();
    } catch (e) {
      p.toast(errorText(e), "error");
    }
  };

  const downloadPdf = async () => {
    setBusy(true);
    try {
      await api.downloadPdf(item.id);
      await refreshAttachments();
      p.toast("PDF downloaded.");
    } catch (e) {
      p.toast(errorText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  const openPdf = async (a: Attachment) => {
    try {
      await api.openAttachment(a.id);
    } catch (e) {
      p.toast(errorText(e), "error");
    }
  };

  const copy = async (text: string, what: string) => {
    await navigator.clipboard.writeText(text);
    p.toast(`Copied ${what}.`);
  };

  const link = itemLink(item);
  const itemCollections = p.collections.filter((c) => item.collections.includes(c.id));
  const otherCollections = p.collections.filter((c) => !item.collections.includes(c.id));

  return (
    <aside className="flex h-full w-[400px] shrink-0 flex-col border-l border-line">
      <div className="flex flex-wrap gap-1.5 border-b border-line px-3 py-2">
        {attachments[0] ? (
          <button className="btn btn-primary" title="Open in your PDF viewer" onClick={() => void openPdf(attachments[0])}>
            <BookOpenText size={14} /> Open PDF
          </button>
        ) : item.arxivId ? (
          <button className="btn btn-primary" disabled={busy} onClick={downloadPdf}>
            <Download size={14} /> {busy ? "Downloading…" : "Get PDF"}
          </button>
        ) : null}
        <button className="btn" title="Copy \cite{…} for your LaTeX file" onClick={() => copy(`\\cite{${item.citekey}}`, `\\cite{${item.citekey}}`)}>
          <Quote size={14} /> Cite
        </button>
        <button className="btn" title="Copy the BibTeX entry" onClick={async () => copy(await api.exportBibtex([item.id]), "BibTeX")}>
          <Clipboard size={14} /> BibTeX
        </button>
        {link && (
          <button className="btn" title={link} onClick={() => void openUrl(link)}>
            <ExternalLink size={14} /> Open
          </button>
        )}
        <button className="btn btn-ghost ml-auto text-red-600" title="Delete item" aria-label="Delete item" onClick={() => p.onDelete([item.id])}>
          <Trash2 size={14} />
        </button>
        <button className="btn btn-ghost" title="Close panel (Esc)" aria-label="Close panel" onClick={p.onClose}>
          <X size={15} />
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-3 py-3 text-[13px]">
        <textarea
          className="w-full resize-none bg-transparent text-base font-semibold leading-snug outline-none"
          rows={Math.max(2, Math.ceil(draft.title.length / 42))}
          value={draft.title}
          placeholder="Title"
          onChange={(e) => set("title", e.target.value)}
          onBlur={blur}
        />

        <div className="mb-3 mt-1 flex gap-1" role="radiogroup" aria-label="Reading status">
          {(["unread", "reading", "read"] as const).map((s) => (
            <button
              key={s}
              role="radio"
              aria-checked={draft.readStatus === s}
              className={`rounded-full px-2.5 py-0.5 text-xs capitalize ${
                draft.readStatus === s ? "bg-accent text-white" : "bg-surface-2 text-muted"
              }`}
              onClick={() => saveNow({ readStatus: s })}
            >
              {s}
            </button>
          ))}
        </div>

        <dl className="grid grid-cols-[88px_1fr] items-start gap-x-2 gap-y-1.5">
          <Field label="Type">
            <select className="field" value={draft.itemType} onChange={(e) => saveNow({ itemType: e.target.value })}>
              {Object.entries(ITEM_TYPES).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </Field>
          <Field label="Authors" hint="One per line: Family, Given">
            <textarea
              className="field resize-y"
              rows={Math.min(8, Math.max(2, draft.creatorsText.split("\n").length))}
              value={draft.creatorsText}
              onChange={(e) => set("creatorsText", e.target.value)}
              onBlur={blur}
            />
          </Field>
          <Text label="Year" k="year" draft={draft} set={set} blur={blur} />
          <Text label={draft.itemType === "article" ? "Journal" : "Venue"} k="venue" draft={draft} set={set} blur={blur} />
          <Text label="Volume" k="volume" draft={draft} set={set} blur={blur} />
          <Text label="Issue" k="issue" draft={draft} set={set} blur={blur} />
          <Text label="Pages" k="pages" draft={draft} set={set} blur={blur} />
          <Text label="Publisher" k="publisher" draft={draft} set={set} blur={blur} />
          <LookupRow kind="doi" key={`doi-${item.id}`} draft={draft} set={set} blur={blur} saveNow={saveNow} toast={p.toast} />
          <LookupRow
            kind="arxiv"
            key={`arxiv-${item.id}`}
            draft={draft}
            set={set}
            blur={blur}
            saveNow={saveNow}
            toast={p.toast}
            savePdf={async (id) => {
              await api.downloadPdf(item.id, `https://arxiv.org/pdf/${id}`);
              await refreshAttachments();
            }}
          />
          <Text label="URL" k="url" draft={draft} set={set} blur={blur} />
          <Text label="Cite key" k="citekey" draft={draft} set={set} blur={blur} mono />
          <Field label="Added">
            <span className="py-1 text-muted">{formatDate(item.dateAdded)}</span>
          </Field>
        </dl>

        <Heading>Tags</Heading>
        <TagEditor tags={item.tags} allTags={p.allTags} onChange={async (tags) => {
          await api.setTags(item.id, tags);
          p.onChanged();
        }} />

        <Heading>Collections</Heading>
        <div className="flex flex-wrap gap-1.5">
          {itemCollections.map((c) => (
            <span key={c.id} className="flex items-center gap-1 rounded bg-surface-2 px-2 py-0.5 text-xs ">
              {c.name}
              <button aria-label={`Remove from ${c.name}`} onClick={async () => {
                await api.removeFromCollection([item.id], c.id);
                p.onChanged();
              }}>
                <X size={11} />
              </button>
            </span>
          ))}
          {otherCollections.length > 0 && (
            <label className="flex items-center gap-1 text-xs text-accent">
              <FolderPlus size={12} />
              <select
                className="bg-transparent outline-none"
                value=""
                onChange={async (e) => {
                  if (!e.target.value) return;
                  await api.addToCollection([item.id], e.target.value);
                  p.onChanged();
                }}
              >
                <option value="">Add to collection…</option>
                {otherCollections.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          {p.collections.length === 0 && <span className="text-xs text-muted">Create collections in the sidebar.</span>}
        </div>

        <Heading
          action={
            <button className="flex items-center gap-1 text-xs font-normal normal-case text-accent" onClick={attachPdf}>
              <Paperclip size={12} /> Attach PDF
            </button>
          }
        >
          PDFs
        </Heading>
        {attachments.length === 0 && <p className="text-xs text-muted">No PDF yet. Attach one, or drop a PDF file onto this panel.</p>}
        {attachments.map((a) => (
          <div key={a.id} className="group flex items-center gap-2 rounded px-1 py-1 hover:bg-surface-2">
            <FileText size={14} className="text-red-500" />
            <button className="min-w-0 flex-1 truncate text-left" title="Open in your PDF viewer" onClick={() => void openPdf(a)}>
              {a.filename}
            </button>
            <button className="hidden text-muted group-hover:block" title="Show in folder" onClick={() => void api.revealAttachment(a.id).catch((e) => p.toast(errorText(e), "error"))}>
              <FolderOpen size={13} />
            </button>
            <button className="hidden text-muted group-hover:block" title="Delete PDF" onClick={async () => {
              await api.deleteAttachment(a.id);
              await refreshAttachments();
            }}>
              <Trash2 size={13} />
            </button>
          </div>
        ))}

        <Heading>Abstract</Heading>
        <textarea
          className="field resize-y leading-relaxed"
          rows={draft.abstract ? 8 : 2}
          value={draft.abstract}
          placeholder="No abstract"
          onChange={(e) => set("abstract", e.target.value)}
          onBlur={blur}
        />

        <Heading
          action={
            <button className="flex items-center gap-1 text-xs font-normal normal-case text-accent" onClick={async () => {
              const n = await api.saveNote(item.id, null, "");
              setNotes((ns) => [...ns, n]);
            }}>
              <Plus size={12} /> Add note
            </button>
          }
        >
          Notes
        </Heading>
        {notes.length === 0 && <p className="text-xs text-muted">No notes.</p>}
        {notes.map((n) => (
          <NoteEditor key={n.id} note={n} onDelete={async () => {
            await api.deleteNote(n.id);
            setNotes((ns) => ns.filter((x) => x.id !== n.id));
          }} />
        ))}

        <Heading>Extra</Heading>
        <textarea className="field resize-y" rows={2} value={draft.extra} onChange={(e) => set("extra", e.target.value)} onBlur={blur} />
      </div>
    </aside>
  );
}

function Heading({ children, action }: { children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <div className="mb-1.5 mt-5 flex items-center justify-between text-[11px] font-semibold uppercase tracking-wide text-muted">
      {children}
      {action}
    </div>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <>
      <dt className="pt-1.5 text-right text-xs text-muted" title={hint}>
        {label}
      </dt>
      <dd>{children}</dd>
    </>
  );
}

/** The DOI or arXiv field, with a button that looks the identifier up. When it is found, its record
 *  can fill in the empty fields or replace all the details; when it isn't, nothing changes. */
function LookupRow({
  kind,
  draft,
  set,
  blur,
  saveNow,
  toast,
  savePdf,
}: {
  kind: "doi" | "arxiv";
  draft: Draft;
  set: (k: TextKey, v: string) => void;
  blur: () => void;
  saveNow: (patch: Partial<Draft>) => void;
  toast: (text: string, kind?: "info" | "error") => void;
  /** Downloads the arXiv PDF for this id and attaches it to the entry. */
  savePdf?: (arxivId: string) => Promise<void>;
}) {
  const [checking, setChecking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [found, setFound] = useState<Item | null>(null);
  const [error, setError] = useState("");
  const key = kind === "doi" ? "doi" : "arxivId";
  const name = kind === "doi" ? "DOI" : "arXiv id";
  const doi = draft[key].trim();
  const link = (f: Item) => (kind === "doi" ? `https://doi.org/${f.doi || doi}` : `https://arxiv.org/abs/${f.arxivId || doi}`);

  const check = async () => {
    if (!doi || checking) return;
    setChecking(true);
    setError("");
    setFound(null);
    try {
      setFound(await api.lookupIdentifier(doi));
    } catch (e) {
      setError(`Nothing changed: ${errorText(e)}`);
    } finally {
      setChecking(false);
    }
  };

  const apply = (fields: CheckedField[], replace: boolean) => {
    if (!found) return;
    const patch: Partial<Draft> = {};
    for (const f of fields) {
      if (f === "creators") {
        if (found.creators.length) patch.creatorsText = creatorsToText(found.creators);
      } else if (found[f]?.trim()) {
        patch[f] = found[f];
      }
    }
    if (replace && found.itemType) patch.itemType = found.itemType;
    // The identifier looked up, tidied; the other one only where the entry has none.
    if (kind === "doi") {
      if (found.doi) patch.doi = found.doi;
      if (found.arxivId && !draft.arxivId.trim()) patch.arxivId = found.arxivId;
    } else {
      if (found.arxivId) patch.arxivId = found.arxivId;
      if (found.doi && !draft.doi.trim()) patch.doi = found.doi;
    }
    saveNow(patch);
    toast(replace ? `Replaced the details with the ${name}'s record.` : `Filled in the empty fields from the ${name}.`);
    setFound(null);
  };

  const mine = { ...draft, creators: parseCreatorLines(draft.creatorsText) };
  const cmp = found ? compareWithRecord(mine, found) : null;
  const match = found ? !draft.title.trim() || sameTitle(draft.title, found.title) : false;
  const authors = found ? found.creators.slice(0, 3).map((c) => c.family).join(", ") + (found.creators.length > 3 ? " et al." : "") : "";
  const where = found ? [found.venue, found.volume && `vol. ${found.volume}`, found.pages, found.year].filter(Boolean).join(", ") : "";

  return (
    <>
      <Field label={kind === "doi" ? "DOI" : "arXiv"}>
        <div className="flex items-center gap-1">
          <input
            className="field min-w-0 flex-1"
            value={draft[key]}
            onChange={(e) => {
              set(key, e.target.value);
              setFound(null);
              setError("");
            }}
            onBlur={blur}
            onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          />
          <button
            className="btn btn-ghost shrink-0 px-1.5"
            disabled={!doi || checking}
            title={doi ? `Look up this ${name} and compare it with this entry` : `Type a ${name} to look it up`}
            aria-label={`Look up ${name}`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => void check()}
          >
            <Search size={14} className={checking ? "animate-pulse" : undefined} />
          </button>
        </div>
      </Field>
      {(found || error) && (
        <div className="col-span-2 mb-1 rounded-md border border-line bg-surface-2 p-2 text-xs">
          {error ? (
            <div className="flex items-start gap-1.5 text-red-600">
              <AlertTriangle size={14} className="mt-px shrink-0" />
              <span className="flex-1">{error}</span>
              <button aria-label="Close" onClick={() => setError("")}>
                <X size={12} />
              </button>
            </div>
          ) : (
            found &&
            cmp && (
              <>
                <div className={`mb-1.5 flex items-start gap-1.5 font-medium ${match ? "text-green-700 dark:text-green-400" : "text-amber-700 dark:text-amber-400"}`}>
                  {match ? <CheckCircle2 size={14} className="mt-px shrink-0" /> : <AlertTriangle size={14} className="mt-px shrink-0" />}
                  <span className="flex-1">{match ? `This ${name} is this paper.` : `This ${name} points to a different title. Check that it is the right paper.`}</span>
                  <button aria-label="Close" onClick={() => setFound(null)}>
                    <X size={12} />
                  </button>
                </div>
                <div className="font-medium leading-snug">{found.title}</div>
                {authors && <div className="text-muted">{authors}</div>}
                {where && <div className="text-muted">{where}</div>}
                {cmp.different.length > 0 && (
                  <div className="mt-1.5">
                    <div className="text-muted">Differs from your entry:</div>
                    <ul className="ml-3 list-disc">
                      {cmp.different.map((d) => (
                        <li key={d.field}>
                          {FIELD_LABELS[d.field]}: <span className="text-muted line-through">{d.mine.split("\n").join("; ")}</span> → {d.found.split("\n").join("; ")}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
                {cmp.missing.length > 0 && <div className="mt-1.5 text-muted">Empty in your entry: {cmp.missing.map((m) => FIELD_LABELS[m.field]).join(", ")}</div>}
                <div className="mt-2 flex flex-wrap gap-1.5">
                  <button
                    className="btn"
                    disabled={!cmp.missing.length}
                    title="Copy only what your entry is missing"
                    onClick={() => apply(cmp.missing.map((m) => m.field), false)}
                  >
                    Fill empty fields
                  </button>
                  <button
                    className="btn"
                    title={`Replace title, authors, year, journal, volume, issue, pages, publisher and abstract with the ${name}'s record. Cite key, tags, notes and PDFs stay.`}
                    onClick={() => apply([...CHECKED_FIELDS], true)}
                  >
                    Replace all details
                  </button>
                  {savePdf && (
                    <button
                      className="btn"
                      disabled={saving}
                      title="Download the PDF from arXiv and attach it to this entry"
                      onClick={async () => {
                        setSaving(true);
                        try {
                          await savePdf(found.arxivId || doi);
                          toast("PDF saved from arXiv.");
                        } catch (e) {
                          toast(errorText(e), "error");
                        } finally {
                          setSaving(false);
                        }
                      }}
                    >
                      <Download size={13} /> {saving ? "Saving…" : "Save PDF"}
                    </button>
                  )}
                  <button className="btn btn-ghost ml-auto" title={link(found)} onClick={() => void openUrl(link(found))}>
                    <ExternalLink size={13} /> {kind === "doi" ? "doi.org" : "arxiv.org"}
                  </button>
                </div>
              </>
            )
          )}
        </div>
      )}
    </>
  );
}

type TextKey = "year" | "venue" | "volume" | "issue" | "pages" | "publisher" | "doi" | "arxivId" | "url" | "citekey";

function Text({
  label,
  k,
  draft,
  set,
  blur,
  mono,
}: {
  label: string;
  k: TextKey;
  draft: Draft;
  set: (k: TextKey, v: string) => void;
  blur: () => void;
  mono?: boolean;
}) {
  return (
    <Field label={label}>
      <input
        className={`field ${mono ? "font-mono" : ""}`}
        value={draft[k]}
        onChange={(e) => set(k, e.target.value)}
        onBlur={blur}
        onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
      />
    </Field>
  );
}

function TagEditor({ tags, allTags, onChange }: { tags: string[]; allTags: string[]; onChange: (tags: string[]) => void }) {
  const [text, setText] = useState("");
  const add = () => {
    const t = text.trim();
    if (t && !tags.includes(t)) onChange([...tags, t]);
    setText("");
  };
  const suggestions = text ? allTags.filter((t) => t.toLowerCase().startsWith(text.toLowerCase()) && !tags.includes(t)).slice(0, 5) : [];
  return (
    <div>
      <div className="flex flex-wrap gap-1.5">
        {tags.map((t) => (
          <span key={t} className="flex items-center gap-1 rounded-full bg-amber-100 px-2 py-0.5 text-xs text-amber-900 dark:bg-amber-900/40 dark:text-amber-200">
            {t}
            <button aria-label={`Remove tag ${t}`} onClick={() => onChange(tags.filter((x) => x !== t))}>
              <X size={11} />
            </button>
          </span>
        ))}
        <input
          className="min-w-24 flex-1 bg-transparent text-xs outline-none"
          placeholder="Add tag…"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === ",") {
              e.preventDefault();
              add();
            }
          }}
          onBlur={add}
        />
      </div>
      {suggestions.length > 0 && (
        <div className="mt-1 flex gap-1">
          {suggestions.map((s) => (
            <button key={s} className="rounded bg-surface-2 px-1.5 text-xs " onMouseDown={(e) => {
              e.preventDefault();
              onChange([...tags, s]);
              setText("");
            }}>
              {s}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function NoteEditor({ note, onDelete }: { note: Note; onDelete: () => void }) {
  const [text, setText] = useState(note.content);
  const saved = useRef(note.content);
  const save = async () => {
    if (text === saved.current) return;
    saved.current = text;
    await api.saveNote(note.itemId, note.id, text);
  };
  return (
    <div className="group relative mb-2">
      <textarea
        autoFocus={!note.content}
        className="field resize-y bg-yellow-50 leading-relaxed dark:bg-yellow-950/30"
        rows={Math.max(3, text.split("\n").length)}
        value={text}
        placeholder="Write a note…"
        onChange={(e) => setText(e.target.value)}
        onBlur={save}
      />
      <button className="absolute right-1.5 top-1.5 hidden text-muted group-hover:block" title="Delete note" onClick={onDelete}>
        <Trash2 size={12} />
      </button>
    </div>
  );
}

/** Pane shown when several items are selected. */
export function MultiPane({
  ids,
  collections,
  onAddToCollection,
  onAddTag,
  onExport,
  onDelete,
  onClose,
}: {
  ids: string[];
  collections: Collection[];
  onAddToCollection: (collectionId: string) => void;
  onAddTag: (tag: string) => void;
  onExport: () => void;
  onDelete: () => void;
  onClose: () => void;
}) {
  const [tag, setTag] = useState("");
  return (
    <aside className="flex h-full w-[400px] shrink-0 flex-col gap-3 border-l border-line p-4 text-sm">
      <div className="flex items-center font-semibold">
        <span className="flex-1">{ids.length} items selected</span>
        <button className="btn btn-ghost -mr-2" title="Close panel (Esc)" aria-label="Close panel" onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      <select className="field" value="" onChange={(e) => e.target.value && onAddToCollection(e.target.value)}>
        <option value="">Add to collection…</option>
        {collections.map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (tag.trim()) onAddTag(tag.trim());
          setTag("");
        }}
      >
        <input className="field" placeholder="Add a tag to all" value={tag} onChange={(e) => setTag(e.target.value)} />
        <button className="btn">Tag</button>
      </form>
      <button className="btn justify-center" onClick={onExport}>
        Export selected as .bib…
      </button>
      <button className="btn justify-center text-red-600" onClick={onDelete}>
        <Trash2 size={14} /> Delete {ids.length} items
      </button>
    </aside>
  );
}
