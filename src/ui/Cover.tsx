// A generated "book cover" for a paper: a gradient and pattern picked from a
// hash of the title, with the venue and year, so the shelf is easy to scan.
import type { Item } from "../lib/types";

const PALETTES: [string, string][] = [
  ["#6d4aff", "#c084fc"],
  ["#0ea5e9", "#6366f1"],
  ["#10b981", "#0ea5e9"],
  ["#f59e0b", "#ef4444"],
  ["#ec4899", "#8b5cf6"],
  ["#14b8a6", "#84cc16"],
  ["#f97316", "#facc15"],
  ["#334155", "#6366f1"],
  ["#be185d", "#f97316"],
  ["#1e3a8a", "#06b6d4"],
  ["#7c2d12", "#d97706"],
  ["#065f46", "#14b8a6"],
];

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}

const STOP = new Set(["a", "an", "the", "on", "of", "in", "for", "and", "to", "with", "towards", "via", "using", "new", "high", "order"]);

/** The most telling word of a title, e.g. "WENO" or "Relativistic". */
export function keyword(title: string): string {
  const words = title.replace(/[^\p{L}\p{N}\s-]/gu, " ").split(/\s+/).filter(Boolean);
  const acronym = words.find((w) => w.length >= 3 && w === w.toUpperCase() && /[A-Z]/.test(w));
  return acronym ?? words.find((w) => w.length > 3 && !STOP.has(w.toLowerCase())) ?? words[0] ?? "Paper";
}

function venueShort(item: Item): string {
  if (!item.venue) return item.arxivId ? "arXiv" : "";
  const v = item.venue.replace(/^The\s+/i, "");
  if (v.length <= 22) return v;
  return v
    .split(/\s+/)
    .filter((w) => !STOP.has(w.toLowerCase()))
    .map((w) => w[0].toUpperCase())
    .join("");
}

function pattern(kind: number, id: string) {
  switch (kind) {
    case 0:
      return (
        <pattern id={id} width="28" height="28" patternUnits="userSpaceOnUse">
          <circle cx="14" cy="14" r="2" fill="white" opacity="0.25" />
        </pattern>
      );
    case 1:
      return (
        <pattern id={id} width="40" height="20" patternUnits="userSpaceOnUse">
          <path d="M0 10 Q10 0 20 10 T40 10" fill="none" stroke="white" strokeOpacity="0.2" strokeWidth="1.5" />
        </pattern>
      );
    case 2:
      return (
        <pattern id={id} width="16" height="16" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <line x1="0" y1="0" x2="0" y2="16" stroke="white" strokeOpacity="0.15" strokeWidth="6" />
        </pattern>
      );
    default:
      return (
        <pattern id={id} width="24" height="24" patternUnits="userSpaceOnUse">
          <path d="M24 0H0V24" fill="none" stroke="white" strokeOpacity="0.15" />
        </pattern>
      );
  }
}

export function Cover({ item, className = "", big = false }: { item: Item; className?: string; big?: boolean }) {
  const h = hash(item.id + item.title);
  const [a, b] = PALETTES[h % PALETTES.length];
  const pid = `p${h.toString(36)}`;
  const word = keyword(item.title);
  return (
    <div className={`relative overflow-hidden rounded-xl text-white ${className}`} style={{ background: `linear-gradient(${(h >> 4) % 360}deg, ${a}, ${b})` }}>
      <svg className="absolute inset-0 h-full w-full" aria-hidden>
        <defs>{pattern((h >> 8) % 4, pid)}</defs>
        <rect width="100%" height="100%" fill={`url(#${pid})`} />
        <circle cx={`${20 + ((h >> 12) % 70)}%`} cy={`${10 + ((h >> 16) % 60)}%`} r={big ? 90 : 46} fill="white" opacity="0.1" />
      </svg>
      <div className="relative flex h-full flex-col justify-between p-3">
        <div className="text-[10px] font-semibold uppercase tracking-wider opacity-80">{venueShort(item)}</div>
        <div>
          <div className={`font-display font-semibold leading-none break-words ${big ? "text-3xl" : word.length > 10 ? "text-base" : "text-xl"}`}>{word}</div>
          <div className="mt-1 text-[11px] opacity-80">{item.year}</div>
        </div>
      </div>
    </div>
  );
}
