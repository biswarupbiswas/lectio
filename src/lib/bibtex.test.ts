import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { bibToItem, latexToText, parseBibtex, parseCreators } from "./bibtex";

// 20 classic references (WENO schemes, relativistic hydrodynamics) with mixed
// @Article/@article/@Book/@misc casing, accents and double-braced titles.
const fixture = readFileSync(new URL("./__fixtures__/sample.bib", import.meta.url), "utf8");

describe("real bibliography", () => {
  const entries = parseBibtex(fixture);
  const items = entries.map(bibToItem);

  it("reads every entry", () => {
    expect(entries).toHaveLength(20);
    expect(new Set(items.map((i) => i.citekey)).size).toBe(20);
  });

  it("maps fields and keeps citation keys", () => {
    const jiang = items.find((i) => i.citekey === "jiang1996efficient")!;
    expect(jiang.itemType).toBe("article");
    expect(jiang.title).toBe("Efficient Implementation of Weighted ENO Schemes");
    expect(jiang.venue).toBe("Journal of Computational Physics");
    expect(jiang.creators.map((c) => c.family)).toEqual(["Jiang", "Shu"]);
    expect(jiang.creators[1].given).toBe("Chi-Wang");
    expect(jiang.pages).toBe("202-228");
    const aloy = items.find((i) => i.citekey === "aloy1999genesis")!;
    expect(aloy.doi).toBe("10.1086/313214");
    expect(aloy.itemType).toBe("article");
  });

  it("gives every item a title and year", () => {
    for (const it of items) {
      expect(it.title, it.citekey).not.toBe("");
      expect(it.year, it.citekey).toMatch(/^\d{4}$/);
      expect(it.title, it.citekey).not.toMatch(/[{}]/);
    }
  });
});

describe("LaTeX and names", () => {
  it("converts accents", () => {
    expect(latexToText('M{\\"u}ller')).toBe("Müller");
    expect(latexToText("Ib{\\'a}{\\~n}ez")).toBe("Ibáñez");
    expect(latexToText("\\'Etienne")).toBe("Étienne");
    expect(latexToText("Gau{\\ss}")).toBe("Gauß");
    expect(latexToText("{{GENESIS}: A Code}")).toBe("GENESIS: A Code");
  });

  it("parses author lists", () => {
    expect(parseCreators("Shu, Chi-Wang and Stanley Osher and others")).toEqual([
      { family: "Shu", given: "Chi-Wang" },
      { family: "Osher", given: "Stanley" },
    ]);
    expect(parseCreators("Bram van Leer")).toEqual([{ family: "van Leer", given: "Bram" }]);
    expect(parseCreators("{NASA Langley Research Center}")).toEqual([{ family: "NASA Langley Research Center", given: "" }]);
  });
});

it("drops no-op commands and converts simple maths in titles", () => {
  expect(latexToText("two-dimensional \\relax{R}iemann problems")).toBe("two-dimensional Riemann problems");
  expect(latexToText("\\relax{On the convergence of Godunov scheme}")).toBe("On the convergence of Godunov scheme");
  expect(latexToText("2-\\relax{D} \\relax{E}uler equations")).toBe("2-D Euler equations");
  expect(latexToText("Formation of $\\delta$-shocks")).toBe("Formation of δ-shocks");
  expect(latexToText("$\\delta$ and $\\delta'$ shock waves")).toBe("δ and δ' shock waves");
  expect(latexToText("a 2$\\times$ 2 system")).toBe("a 2× 2 system");
  expect(latexToText("estimates in $L^2$")).toBe("estimates in L²");
  expect(latexToText("the Cahn--Hilliard equation")).toBe("the Cahn–Hilliard equation");
  expect(latexToText("costs 5\\$ only")).toBe("costs 5$ only");
});
