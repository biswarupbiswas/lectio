import { describe, expect, it } from "vitest";
import { compareWithRecord, sameTitle } from "./doiCheck";

const base = { title: "", creators: [], year: "", venue: "", volume: "", issue: "", pages: "", publisher: "", abstract: "" };

describe("sameTitle", () => {
  it("accepts the same title with different case, punctuation and markup", () => {
    expect(sameTitle("Entropy stable schemes for ten-moment Gaussian closure equations", "Entropy Stable Schemes For Ten-Moment Gaussian Closure Equations")).toBe(true);
    expect(sameTitle("Ten-moment ﬂuid model with <i>heat flux</i> closure", "Ten-moment fluid model with heat flux closure")).toBe(true);
  });
  it("rejects a different paper", () => {
    expect(sameTitle("Moment closure hierarchies for kinetic theories", "Hyperbolic turbulence models for moment closures")).toBe(false);
    expect(sameTitle("", "Anything")).toBe(false);
  });
});

describe("compareWithRecord", () => {
  it("lists empty fields the record can fill and fields that disagree", () => {
    const mine = { ...base, title: "Numerical approximations of the 10-moment Gaussian closure", year: "2005", pages: "1809–1831" };
    const found = {
      ...base,
      title: "Numerical approximations of the 10-moment Gaussian closure",
      creators: [{ family: "Berthon", given: "Christophe" }],
      year: "2006",
      venue: "Mathematics of Computation",
      pages: "1809-1831",
    };
    const { missing, different } = compareWithRecord(mine, found);
    expect(missing.map((m) => m.field)).toEqual(["creators", "venue"]);
    expect(different.map((d) => d.field)).toEqual(["year"]);
  });
});
