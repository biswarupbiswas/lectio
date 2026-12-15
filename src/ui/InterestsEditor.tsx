import { useEffect, useRef, useState } from "react";
import { Loader2, Plus, Search, X } from "lucide-react";
import { api, errorText } from "../lib/api";
import { categoryName, searchCategories } from "../lib/arxiv";
import type { JournalHit, Settings } from "../lib/types";
import { Label } from "./Dialog";
import { ChipInput } from "./Inputs";

type Interests = Pick<Settings, "researchField" | "keywords" | "arxivCategories" | "journals">;

/** What to look for (keywords, research area) and where (arXiv categories, journals). */
export function InterestsEditor({ value, onChange }: { value: Interests; onChange: (patch: Partial<Interests>) => void }) {
  return (
    <div>
      <Label hint="Papers whose title or abstract contains one of these are suggested. Multi-word keywords match when their words appear in order, e.g. “finite volume” also matches “finite-volume schemes”.">
        Keywords
      </Label>
      <ChipInput values={value.keywords} onChange={(keywords) => onChange({ keywords })} placeholder="Type a keyword and press Enter (commas add several)" />

      <Label hint="Optional. A sentence or two about your research helps the AI judge relevance.">Your research area</Label>
      <textarea
        className="field resize-y"
        rows={2}
        value={value.researchField}
        placeholder="e.g. High-order shock-capturing schemes for relativistic hydrodynamics"
        onChange={(e) => onChange({ researchField: e.target.value })}
      />

      <Label hint="New preprints in these categories are checked every day.">arXiv categories</Label>
      <CategoryPicker values={value.arxivCategories} onChange={(arxivCategories) => onChange({ arxivCategories })} />

      <Label hint="New articles in these journals are checked every day (via Crossref).">Journals</Label>
      <div className="flex flex-col gap-1">
        {value.journals.map((j) => (
          <div key={j.issn} className="flex items-center gap-2 rounded-lg border border-line px-2 py-1 text-[13px]">
            <span className="min-w-0 flex-1 truncate">{j.name}</span>
            <span className="font-mono text-[11px] text-muted">{j.issn}</span>
            <button className="text-muted hover:text-red-600" aria-label={`Stop following ${j.name}`} onClick={() => onChange({ journals: value.journals.filter((x) => x.issn !== j.issn) })}>
              <X size={13} />
            </button>
          </div>
        ))}
        {value.journals.length === 0 && <p className="text-xs text-muted">No journals yet.</p>}
      </div>
      <JournalSearch
        exclude={value.journals.map((j) => j.issn)}
        onPick={(j) => onChange({ journals: [...value.journals, { name: j.name, issn: j.issn }] })}
      />
    </div>
  );
}

function CategoryPicker({ values, onChange }: { values: string[]; onChange: (v: string[]) => void }) {
  const [q, setQ] = useState("");
  const hits = searchCategories(q).filter((c) => !values.includes(c.id));
  return (
    <div>
      <div className="flex flex-wrap gap-1.5">
        {values.map((id) => (
          <span key={id} className="flex items-center gap-1 rounded bg-accent-soft px-1.5 py-0.5 text-xs text-accent" title={categoryName(id)}>
            <span className="font-mono">{id}</span>
            <span className="opacity-75">{categoryName(id) !== id ? categoryName(id) : ""}</span>
            <button aria-label={`Remove ${id}`} onClick={() => onChange(values.filter((x) => x !== id))}>
              <X size={11} />
            </button>
          </span>
        ))}
      </div>
      <div className="relative mt-1.5">
        <Search size={13} className="pointer-events-none absolute left-2 top-2 text-muted" />
        <input
          className="field pl-7"
          placeholder="Find a category: “fluid”, “machine learning”, “q-bio”…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && hits[0]) {
              onChange([...values, hits[0].id]);
              setQ("");
            }
          }}
        />
        {q && (
          <ul className="absolute left-0 right-0 top-full z-30 mt-1 max-h-64 overflow-y-auto rounded-xl border border-line bg-surface py-1 shadow-xl">
            {hits.map((c) => (
              <li key={c.id}>
                <button
                  className="flex w-full items-center gap-2 px-3 py-1.5 text-left text-[13px] hover:bg-accent-soft"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    onChange([...values, c.id]);
                    setQ("");
                  }}
                >
                  <span className="w-32 shrink-0 font-mono text-xs text-muted">{c.id}</span>
                  <span className="min-w-0 flex-1 truncate">{c.name}</span>
                  <span className="shrink-0 text-[11px] text-muted">{c.group}</span>
                </button>
              </li>
            ))}
            {hits.length === 0 && <li className="px-3 py-1.5 text-xs text-muted">No matching category.</li>}
          </ul>
        )}
      </div>
    </div>
  );
}

/** Searches Crossref for journals by name, so any field's journals can be followed. */
function JournalSearch({ exclude, onPick }: { exclude: string[]; onPick: (j: JournalHit) => void }) {
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<JournalHit[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const seq = useRef(0);

  useEffect(() => {
    const query = q.trim();
    setError("");
    if (query.length < 3) {
      setHits([]);
      return;
    }
    const n = ++seq.current;
    const t = setTimeout(async () => {
      setBusy(true);
      try {
        const found = await api.searchJournals(query);
        if (n === seq.current) setHits(found);
      } catch (e) {
        if (n === seq.current) setError(errorText(e));
      } finally {
        if (n === seq.current) setBusy(false);
      }
    }, 400);
    return () => clearTimeout(t);
  }, [q]);

  const shown = hits.filter((h) => !exclude.includes(h.issn));
  return (
    <div className="relative mt-1.5">
      {busy ? <Loader2 size={13} className="absolute left-2 top-2 animate-spin text-muted" /> : <Plus size={13} className="pointer-events-none absolute left-2 top-2 text-muted" />}
      <input className="field pl-7" placeholder="Add a journal: type part of its name" value={q} onChange={(e) => setQ(e.target.value)} />
      {error && <p className="mt-1 text-xs text-red-600">{error}</p>}
      {q.trim().length >= 3 && !busy && (shown.length > 0 || hits.length === 0) && (
        <ul className="absolute left-0 right-0 top-full z-30 mt-1 max-h-64 overflow-y-auto rounded-xl border border-line bg-surface py-1 shadow-xl">
          {shown.map((j) => (
            <li key={j.issn}>
              <button
                className="flex w-full items-center gap-2 px-3 py-1.5 text-left text-[13px] hover:bg-accent-soft"
                onMouseDown={(e) => {
                  e.preventDefault();
                  onPick(j);
                  setQ("");
                }}
              >
                <span className="min-w-0 flex-1 truncate">{j.name}</span>
                <span className="max-w-40 shrink-0 truncate text-[11px] text-muted">{j.publisher}</span>
                <span className="shrink-0 font-mono text-[11px] text-muted">{j.issn}</span>
              </button>
            </li>
          ))}
          {hits.length === 0 && !error && <li className="px-3 py-1.5 text-xs text-muted">No journal found. Try fewer or different words.</li>}
        </ul>
      )}
    </div>
  );
}
