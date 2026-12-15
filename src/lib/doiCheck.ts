import { creatorsToText } from "./format";
import type { Item } from "./types";

/** Fields a DOI lookup can fill in or correct. */
export const CHECKED_FIELDS = ["title", "creators", "year", "venue", "volume", "issue", "pages", "publisher", "abstract"] as const;
export type CheckedField = (typeof CHECKED_FIELDS)[number];

export const FIELD_LABELS: Record<CheckedField, string> = {
  title: "Title",
  creators: "Authors",
  year: "Year",
  venue: "Journal",
  volume: "Volume",
  issue: "Issue",
  pages: "Pages",
  publisher: "Publisher",
  abstract: "Abstract",
};

function words(s: string): string[] {
  return s
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/<[^>]+>/g, " ")
    .split(/[^a-z0-9]+/)
    .filter((w) => w.length > 1);
}

/** How alike two titles are, from 0 to 1: the share of words they have in common. */
export function titleSimilarity(a: string, b: string): number {
  const wa = words(a);
  const wb = words(b);
  if (!wa.length || !wb.length) return 0;
  const sb = new Set(wb);
  const common = wa.filter((w) => sb.has(w)).length;
  return common / Math.max(wa.length, wb.length);
}

/** Whether the record found for the DOI is the paper in the library: the titles mostly agree. */
export function sameTitle(a: string, b: string): boolean {
  return titleSimilarity(a, b) >= 0.75;
}

function text(item: Pick<Item, CheckedField>, f: CheckedField): string {
  return f === "creators" ? creatorsToText(item.creators) : String(item[f] ?? "");
}

function norm(f: CheckedField, s: string): string {
  return f === "title" || f === "abstract" ? words(s).join(" ") : s.trim().toLowerCase().replace(/\s+/g, " ").replace(/[–—]/g, "-");
}

export interface FieldCheck {
  field: CheckedField;
  /** What the library has. */
  mine: string;
  /** What the DOI's record says. */
  found: string;
}

/** The fields the DOI's record has a value for that the library entry lacks or has differently. */
export function compareWithRecord(mine: Pick<Item, CheckedField>, found: Pick<Item, CheckedField>): { missing: FieldCheck[]; different: FieldCheck[] } {
  const missing: FieldCheck[] = [];
  const different: FieldCheck[] = [];
  for (const field of CHECKED_FIELDS) {
    const m = text(mine, field).trim();
    const f = text(found, field).trim();
    if (!f) continue;
    if (!m) missing.push({ field, mine: m, found: f });
    else if (field !== "abstract" && norm(field, m) !== norm(field, f)) different.push({ field, mine: m, found: f });
  }
  return { missing, different };
}
