// BibTeX import. parseBibtex reads .bib files; bibToItem turns entries into
// Folio items, keeping their citation keys so existing \cite commands still work.
import { emptyItem, type Creator, type Item } from "./types";

export interface BibEntry {
  type: string;
  key: string;
  /** Field values without their outer braces/quotes, in source order. */
  fields: [string, string][];
}

export class BibtexError extends Error {
  name = "BibtexError";
}

// ---------- Parsing ----------

/** Parses every @entry in `text`. Skips @comment/@preamble/@string. */
export function parseBibtex(text: string): BibEntry[] {
  const entries: BibEntry[] = [];
  let i = 0;
  while ((i = text.indexOf("@", i)) !== -1) {
    const typeMatch = /^@\s*([A-Za-z]+)\s*([{(])/.exec(text.slice(i));
    if (!typeMatch) {
      i++;
      continue;
    }
    const type = typeMatch[1].toLowerCase();
    const close = typeMatch[2] === "{" ? "}" : ")";
    const p = i + typeMatch[0].length;
    const end = findClose(text, p - 1, typeMatch[2], close);
    if (end === -1) throw new BibtexError(`The @${type} entry is missing a closing “${close}”.`);
    if (["comment", "preamble", "string"].includes(type)) {
      i = end + 1;
      continue;
    }
    const body = text.slice(p, end);
    const comma = body.indexOf(",");
    const key = (comma === -1 ? body : body.slice(0, comma)).trim();
    if (!key) throw new BibtexError(`The @${type} entry has no citation key.`);
    entries.push({ type, key, fields: comma === -1 ? [] : parseFields(body.slice(comma + 1)) });
    i = end + 1;
  }
  return entries;
}

function findClose(text: string, openIndex: number, open: string, close: string): number {
  let depth = 0;
  for (let i = openIndex; i < text.length; i++) {
    const ch = text[i];
    if (ch === "\\") {
      i++;
    } else if (ch === "{" || ch === open) {
      depth++;
    } else if (ch === "}" || ch === close) {
      depth--;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function parseFields(body: string): [string, string][] {
  const fields: [string, string][] = [];
  let i = 0;
  while (i < body.length) {
    const m = /^[\s,]*([A-Za-z][\w:-]*)\s*=\s*/.exec(body.slice(i));
    if (!m) break;
    i += m[0].length;
    const name = m[1].toLowerCase();
    const parts: string[] = [];
    // A value is one or more pieces joined with #: {…}, "…", or a bare word/number.
    for (;;) {
      const ch = body[i];
      if (ch === "{") {
        const end = findClose(body, i, "{", "}");
        if (end === -1) throw new BibtexError(`The “${name}” field is missing a closing brace.`);
        parts.push(body.slice(i + 1, end));
        i = end + 1;
      } else if (ch === '"') {
        let j = i + 1;
        let depth = 0;
        for (; j < body.length; j++) {
          if (body[j] === "{") depth++;
          else if (body[j] === "}") depth--;
          else if (body[j] === '"' && depth === 0) break;
        }
        parts.push(body.slice(i + 1, j));
        i = j + 1;
      } else {
        const bare = /^[^\s,#}]+/.exec(body.slice(i))?.[0] ?? "";
        parts.push(bare);
        i += bare.length;
      }
      const hash = /^\s*#\s*/.exec(body.slice(i));
      if (!hash) break;
      i += hash[0].length;
    }
    fields.push([name, parts.join("").replace(/\s+/g, " ").trim()]);
  }
  return fields;
}

export function field(entry: BibEntry, name: string): string {
  return entry.fields.find(([n]) => n === name)?.[1] ?? "";
}

// ---------- LaTeX → text ----------

const ACCENTS: Record<string, Record<string, string>> = {
  '"': { a: "ä", o: "ö", u: "ü", e: "ë", i: "ï", A: "Ä", O: "Ö", U: "Ü", y: "ÿ" },
  "'": { a: "á", e: "é", i: "í", o: "ó", u: "ú", y: "ý", c: "ć", n: "ń", s: "ś", z: "ź", A: "Á", E: "É", I: "Í", O: "Ó", U: "Ú" },
  "`": { a: "à", e: "è", i: "ì", o: "ò", u: "ù", A: "À", E: "È" },
  "^": { a: "â", e: "ê", i: "î", o: "ô", u: "û" },
  "~": { a: "ã", n: "ñ", o: "õ", N: "Ñ" },
  c: { c: "ç", C: "Ç", s: "ş" },
  v: { c: "č", s: "š", z: "ž", r: "ř", e: "ě", C: "Č", S: "Š", Z: "Ž" },
  H: { o: "ő", u: "ű" },
  "=": { a: "ā", e: "ē", i: "ī", o: "ō", u: "ū" },
};
const SYMBOLS: Record<string, string> = { ss: "ß", o: "ø", O: "Ø", ae: "æ", AE: "Æ", oe: "œ", l: "ł", L: "Ł", aa: "å", AA: "Å", i: "ı" };

const MATH: Record<string, string> = {
  alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ε", varepsilon: "ε", zeta: "ζ", eta: "η", theta: "θ", kappa: "κ",
  lambda: "λ", mu: "μ", nu: "ν", xi: "ξ", pi: "π", rho: "ρ", sigma: "σ", tau: "τ", phi: "φ", varphi: "φ", chi: "χ", psi: "ψ",
  omega: "ω", Gamma: "Γ", Delta: "Δ", Theta: "Θ", Lambda: "Λ", Xi: "Ξ", Pi: "Π", Sigma: "Σ", Phi: "Φ", Psi: "Ψ", Omega: "Ω",
  times: "×", cdot: "·", infty: "∞", pm: "±", le: "≤", leq: "≤", ge: "≥", geq: "≥", ne: "≠", neq: "≠", approx: "≈", sim: "∼",
  to: "→", rightarrow: "→", partial: "∂", nabla: "∇", ell: "ℓ", prime: "′",
};
const SUP: Record<string, string> = { "0": "⁰", "1": "¹", "2": "²", "3": "³", "4": "⁴", "5": "⁵", "6": "⁶", "7": "⁷", "8": "⁸", "9": "⁹", "+": "⁺", "-": "⁻", n: "ⁿ" };
const SUB: Record<string, string> = { "0": "₀", "1": "₁", "2": "₂", "3": "₃", "4": "₄", "5": "₅", "6": "₆", "7": "₇", "8": "₈", "9": "₉" };

/** Simple inline maths: "$\delta'$" -> "δ'", "2$\times$ 2" -> "2× 2", "$L^2$" -> "L²". */
function mathToText(m: string): string {
  return m
    .replace(/\\(mathrm|mathbf|mathcal|text|operatorname)\s*/g, "")
    .replace(/\\([a-zA-Z]+)\s*/g, (all, name) => MATH[name] ?? all)
    .replace(/\^\{?([0-9n+-])\}?/g, (all, c) => SUP[c] ?? all)
    .replace(/_\{?([0-9])\}?/g, (all, c) => SUB[c] ?? all);
}

/** Turns LaTeX accents and escapes into plain Unicode text and drops braces. */
export function latexToText(value: string): string {
  return value
    // No-op commands some publishers put in titles ("\relax Riemann", "\protect\emph").
    .replace(/\\(relax|protect|ignorespaces|nobreak|unskip|xspace)(?![a-zA-Z])\s*/g, "")
    .replace(/\\noopsort\s*\{[^{}]*\}/g, "")
    .replace(/\$([^$]*)\$/g, (_, m) => mathToText(m))
    .replace(/\\(alpha|beta|gamma|delta|epsilon|lambda|mu|pi|sigma|omega|times)(?![a-zA-Z])\s*/g, (_, n) => MATH[n])
    .replace(/---/g, "—")
    .replace(/--/g, "–")
    .replace(/\{\\([a-zA-Z"'`^~=])\s*\{?\\?([a-zA-Z])\}?\}/g, (m, cmd, ch) => ACCENTS[cmd]?.[ch] ?? m)
    .replace(/\\([a-zA-Z"'`^~=])\s*\{?\\?([a-zA-Z])\}?/g, (m, cmd, ch) => ACCENTS[cmd]?.[ch] ?? m)
    .replace(/\{?\\(ss|ae|AE|oe|aa|AA|o|O|l|L)\}?(?![a-zA-Z])/g, (_, s) => SYMBOLS[s])
    .replace(/\\([&%$#_{}])/g, "$1")
    .replace(/\\(textit|textbf|emph|mathrm|textrm|textsc|mbox)\s*/g, "")
    .replace(/[{}]/g, "")
    .replace(/~/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

/** "Shu, Chi-Wang and Osher, Stanley" or "Chi-Wang Shu and others" → creators. */
export function parseCreators(value: string): Creator[] {
  // Split on " and " outside braces.
  const names: string[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < value.length; i++) {
    const ch = value[i];
    if (ch === "{") depth++;
    else if (ch === "}") depth--;
    else if (depth === 0 && /^\s+and\s+/i.test(value.slice(i, i + 6)) && /\s/.test(ch)) {
      names.push(value.slice(start, i));
      const m = /^\s+and\s+/i.exec(value.slice(i))!;
      i += m[0].length - 1;
      start = i + 1;
    }
  }
  names.push(value.slice(start));
  return names
    .map((n) => n.trim())
    .filter((n) => n && n.toLowerCase() !== "others")
    .map((n) => {
      // A fully braced name is an organisation: keep it whole.
      if (/^\{[^{}]*\}$/.test(n)) return { family: latexToText(n), given: "" };
      if (n.includes(",")) {
        const [family, ...rest] = n.split(",");
        return { family: latexToText(family), given: latexToText(rest.join(",")) };
      }
      const words = latexToText(n).split(" ");
      // Keep particles like "van der" with the family name.
      let split = words.length - 1;
      while (split > 0 && /^(van|von|der|de|da|del|di|la|le|du)$/i.test(words[split - 1])) split--;
      return { family: words.slice(split).join(" "), given: words.slice(0, split).join(" ") };
    });
}

const TYPE_MAP: Record<string, string> = {
  article: "article",
  inproceedings: "inproceedings",
  conference: "inproceedings",
  book: "book",
  incollection: "incollection",
  inbook: "incollection",
  phdthesis: "phdthesis",
  mastersthesis: "phdthesis",
  techreport: "techreport",
  report: "techreport",
  online: "misc",
  unpublished: "misc",
};

export function bibToItem(entry: BibEntry): Item {
  const f = (name: string) => field(entry, name);
  const eprint = f("eprint");
  const isArxiv = /arxiv/i.test(f("archiveprefix") || f("eprinttype") || f("journal")) || /arxiv\.org/.test(f("url"));
  const arxivFromUrl = /arxiv\.org\/(?:abs|pdf)\/([\w.\/-]+?)(?:v\d+)?(?:\.pdf)?$/.exec(f("url"))?.[1] ?? "";
  const arxivFromJournal = /arxiv[:\s]*(\d{4}\.\d{4,5})/i.exec(f("journal") + " " + f("note"))?.[1] ?? "";
  return {
    ...emptyItem(),
    itemType: TYPE_MAP[entry.type] ?? "misc",
    citekey: entry.key,
    title: latexToText(f("title")),
    creators: parseCreators(f("author") || f("editor")),
    year: latexToText(f("year") || f("date").slice(0, 4)),
    venue: latexToText(f("journal") || f("journaltitle") || f("booktitle") || f("school") || f("institution")),
    volume: latexToText(f("volume")),
    issue: latexToText(f("number") || f("issue")),
    pages: latexToText(f("pages")).replace(/[-–—]+/g, "-"),
    publisher: latexToText(f("publisher")),
    doi: f("doi").replace(/^https?:\/\/(dx\.)?doi\.org\//i, "").trim(),
    arxivId: (isArxiv && eprint) || arxivFromUrl || arxivFromJournal,
    url: f("url"),
    abstract: latexToText(f("abstract")),
    tags: f("keywords")
      .split(/[;,]/)
      .map((k) => latexToText(k))
      .filter(Boolean),
  };
}
