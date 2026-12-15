import type { Creator, Item } from "./types";

export function creatorName(c: Creator): string {
  return c.given ? `${c.given} ${c.family}` : c.family;
}

/** "Shu", "Shu & Osher", "Shu et al." */
export function shortAuthors(creators: Creator[]): string {
  const names = creators.map((c) => c.family).filter(Boolean);
  if (names.length === 0) return "";
  if (names.length === 1) return names[0];
  if (names.length === 2) return `${names[0]} & ${names[1]}`;
  return `${names[0]} et al.`;
}

export function allAuthors(creators: Creator[], max = 8): string {
  const names = creators.map(creatorName);
  return names.length > max ? `${names.slice(0, max).join(", ")}, … (+${names.length - max})` : names.join(", ");
}

/** "Shu, Chi-Wang; Osher, Stanley" for editing; parsed back by parseCreatorLines. */
export function creatorsToText(creators: Creator[]): string {
  return creators.map((c) => (c.given ? `${c.family}, ${c.given}` : c.family)).join("\n");
}

export function parseCreatorLines(text: string): Creator[] {
  return text
    .split(/\n|;/)
    .map((l) => l.trim())
    .filter(Boolean)
    .map((l) => {
      if (l.includes(",")) {
        const [family, ...rest] = l.split(",");
        return { family: family.trim(), given: rest.join(",").trim() };
      }
      const words = l.split(/\s+/);
      return { family: words.pop() ?? "", given: words.join(" ") };
    });
}

export function formatDate(ms: number): string {
  if (!ms) return "";
  return new Date(ms).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

export function relativeTime(ms: number): string {
  const diff = Date.now() - ms;
  const min = Math.round(diff / 60000);
  if (min < 1) return "just now";
  if (min < 60) return `${min} min ago`;
  const h = Math.round(min / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.round(h / 24);
  return d === 1 ? "yesterday" : `${d} days ago`;
}

/** Text searched by the library filter. */
export function searchText(item: Item): string {
  return [
    item.title,
    item.creators.map(creatorName).join(" "),
    item.year,
    item.venue,
    item.doi,
    item.arxivId,
    item.citekey,
    item.tags.join(" "),
    item.abstract,
    item.extra,
  ]
    .join(" ")
    .toLowerCase();
}

export function itemLink(item: Item): string {
  if (item.doi) return `https://doi.org/${item.doi}`;
  if (item.arxivId) return `https://arxiv.org/abs/${item.arxivId}`;
  return item.url;
}

/** Whole days from today to a YYYY-MM-DD date (negative = past). */
export function daysUntil(date: string): number {
  const [y, m, d] = date.split("-").map(Number);
  const target = new Date(y, (m ?? 1) - 1, d ?? 1);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  return Math.round((target.getTime() - today.getTime()) / 86400000);
}

export function dueLabel(date: string): { text: string; tone: "late" | "soon" | "later" } {
  const n = daysUntil(date);
  if (n < 0) return { text: n === -1 ? "1 day overdue" : `${-n} days overdue`, tone: "late" };
  if (n === 0) return { text: "today", tone: "soon" };
  if (n === 1) return { text: "tomorrow", tone: "soon" };
  if (n <= 7) return { text: `in ${n} days`, tone: "soon" };
  if (n <= 60) { const w = Math.round(n / 7); return { text: `in ${w} week${w === 1 ? "" : "s"}`, tone: "later" }; }
  return { text: new Date(date).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" }), tone: "later" };
}

export function localDay(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
