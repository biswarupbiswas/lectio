// Ranked, typo-tolerant search over the papers in the library.
import { creatorName } from "./format";
import type { Item } from "./types";
/** Lowercase, accents removed, punctuation turned into spaces (dots, slashes and dashes kept inside ids). */
export function norm(s: string): string {
  return s
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9./:-]+/g, " ")
    .replace(/(^|\s)[.:/-]+|[.:/-]+(?=\s|$)/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function tokens(query: string): string[] {
  return norm(query).split(" ").filter(Boolean);
}

const STOP = new Set(["of", "the", "and", "for", "in", "on", "a", "an", "&"]);

/** "Journal of Computational Physics" -> "jcp". */
function acronym(words: string[]): string {
  return words.filter((w) => !STOP.has(w)).map((w) => w[0]).join("");
}

/** Edit distance, giving up (returning max+1) as soon as it exceeds `max`. */
function within(a: string, b: string, max: number): boolean {
  if (Math.abs(a.length - b.length) > max) return false;
  let prev = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const cur = [i];
    let best = i;
    for (let j = 1; j <= b.length; j++) {
      cur[j] = Math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      best = Math.min(best, cur[j]);
    }
    if (best > max) return false;
    prev = cur;
  }
  return prev[b.length] <= max;
}

interface Field {
  text: string;
  words: string[];
  acro: string;
  weight: number;
  label: string;
}

export type FieldSpec = [text: string, weight: number, label: string];

function prepare(specs: FieldSpec[]): Field[] {
  return specs
    .filter(([t]) => t)
    .map(([t, weight, label]) => {
      const text = norm(t);
      const parts = text.split(/[\s./:-]+/).filter(Boolean);
      const words = [...new Set([...text.split(" "), ...parts])];
      return { text, words, acro: acronym(parts), weight, label };
    });
}

/** How well one query word matches one field: 1 = word starts with it, down to 0. */
function tokenScore(tok: string, f: Field): number {
  let best = 0;
  for (const w of f.words) {
    if (w === tok) return 1.2;
    if (w.startsWith(tok)) best = Math.max(best, tok.length === 1 ? 0.4 : 1);
  }
  if (best) return best;
  if (tok.length >= 3 && f.text.includes(tok)) return 0.6;
  if (tok.length >= 2 && f.acro.length >= 2 && f.acro === tok) return 0.9;
  // Typos: words only (a year or an id must match exactly).
  if (tok.length >= 4 && !/\d/.test(tok)) {
    const max = tok.length >= 8 ? 2 : 1;
    for (const w of f.words) {
      if (w.length >= 3 && (within(tok, w, max) || (w.length > tok.length && within(tok, w.slice(0, tok.length), max)))) return 0.5;
    }
  }
  return 0;
}

export interface Match {
  score: number;
  /** Labels of the fields that matched, best first. */
  fields: string[];
}

/** Every query word must match some field; returns null otherwise. */
export function matchFields(fields: Field[], toks: string[], phrase: string): Match | null {
  if (!toks.length) return { score: 0, fields: [] };
  let score = 0;
  const hit = new Map<string, number>();
  for (const tok of toks) {
    let best = 0;
    let bestField: Field | null = null;
    for (const f of fields) {
      const s = tokenScore(tok, f) * f.weight;
      if (s > best) {
        best = s;
        bestField = f;
      }
    }
    if (!bestField) return null;
    score += best;
    hit.set(bestField.label, (hit.get(bestField.label) ?? 0) + best);
  }
  // The whole query as a phrase, especially at the start of the first field (the title).
  if (toks.length > 1 && fields[0]?.text.includes(phrase)) score += fields[0].weight * (fields[0].text.startsWith(phrase) ? 2 : 1);
  return { score, fields: [...hit.entries()].sort((a, b) => b[1] - a[1]).map(([l]) => l) };
}

// ---------- Papers ----------

const itemCache = new WeakMap<Item, Field[]>();

export function itemFields(it: Item): Field[] {
  let f = itemCache.get(it);
  if (!f) {
    f = prepare([
      [it.title, 10, "title"],
      [it.creators.map((c) => c.family).join(" "), 8, "author"],
      [it.creators.map(creatorName).join(" "), 5, "author"],
      [it.citekey, 7, "citekey"],
      [it.doi, 9, "DOI"],
      [it.arxivId, 9, "arXiv"],
      [it.year, 6, "year"],
      [it.venue, 4, "journal"],
      [it.tags.join(" "), 5, "tag"],
      [it.abstract, 1.2, "abstract"],
      [it.extra, 1, "extra"],
    ]);
    itemCache.set(it, f);
  }
  return f;
}

export interface PaperHit {
  item: Item;
  score: number;
  fields: string[];
}

export function searchItems(items: Item[], query: string): PaperHit[] {
  const toks = tokens(query);
  if (!toks.length) return [];
  const phrase = toks.join(" ");
  const out: PaperHit[] = [];
  for (const item of items) {
    const m = matchFields(itemFields(item), toks, phrase);
    if (m) out.push({ item, score: m.score + (item.starred ? 0.5 : 0), fields: m.fields });
  }
  return out.sort((a, b) => b.score - a.score || b.item.dateAdded - a.item.dateAdded);
}

/** True if the item matches every word (used to filter the library list). */
export function itemMatches(item: Item, query: string): boolean {
  const toks = tokens(query);
  return !toks.length || matchFields(itemFields(item), toks, toks.join(" ")) !== null;
}

