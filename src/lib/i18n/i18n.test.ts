import { describe, expect, it } from "vitest";
import { dir, strings } from "../ui.svelte";

const keys = (o: object): string[] =>
  Object.entries(o)
    .flatMap(([k, v]) => (v && typeof v === "object" ? keys(v).map((s) => `${k}.${s}`) : [k]))
    .sort();

describe("the interface's strings", () => {
  it("has the same keys in Arabic and English", () => {
    expect(keys(strings.en)).toEqual(keys(strings.ar));
  });

  it("is right-to-left in Arabic, left-to-right in English", () => {
    expect(dir("ar")).toBe("rtl");
    expect(dir("en")).toBe("ltr");
  });

  it("places a page with a volume and no printed page by its volume, in both languages", () => {
    expect(strings.ar.page("3", null)).toBe("الجزء ٣");
    expect(strings.en.page("3", "")).toBe("vol. 3");
    expect([strings.ar.page("3", "12"), strings.en.page(null, "12"), strings.en.page(null, null)]).toEqual(["٣/١٢", "p. 12", ""]);
  });

  it("writes a volume and page in the interface's digits: Arabic in Arabic, 0-9 in English", () => {
    expect([strings.ar.page("5", "368"), strings.ar.page(null, "12"), strings.ar.page("", "")]).toEqual(["٥/٣٦٨", "ص ١٢", ""]);
    expect([strings.en.page("5", "368"), strings.en.page(null, "12")]).toEqual(["5/368", "p. 12"]);
  });

  it("writes an author's year of death in the interface's language and digits, and nothing without one", () => {
    expect([strings.ar.died(711), strings.ar.died(170), strings.ar.died(986)]).toEqual(["(ت ٧١١ هـ)", "(ت ١٧٠ هـ)", "(ت ٩٨٦ هـ)"]);
    expect([strings.en.died(711), strings.en.died(170), strings.en.died(986)]).toEqual(["(d. 711 AH)", "(d. 170 AH)", "(d. 986 AH)"]);
    for (const s of [strings.ar, strings.en]) expect([s.died(null), s.died(undefined)]).toEqual(["", ""]);
  });

  it("says a word typed with its particles was found without them, in both languages", () => {
    expect(strings.ar.foundAs("والمكتب", "المكتب")).toBe("لا توجد «والمكتب» في المعجم؛ هذه «المكتب».");
    expect(strings.en.foundAs("والمكتب", "المكتب")).toBe("“والمكتب” is not in the lexicon; this is “المكتب”.");
  });

  it("names a root's «+» and «☆» apart from a word's of the same letters", () => {
    for (const s of [strings.ar, strings.en]) {
      expect(s.translationsOfNode("item", "كتب")).not.toBe(s.translationsOfNode("word", "كتب"));
      expect(s.bookmark("item", "كتب")).not.toBe(s.bookmark("word", "كتب"));
    }
  });
});
