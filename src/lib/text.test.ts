import { describe, expect, it } from "vitest";
import { cut, firstWords, lead, lines, named, numbered, onLine, place, plain } from "./text";
import { strings } from "./ui.svelte";

describe("page text", () => {
  it("gives a page's first words as it has them, its line breaks as spaces", () => {
    expect(firstWords(" وأحوج أيضا بمعنى\rاحْتاجَ. والحَاجُ: ضرب")).toBe("وأحوج أيضا بمعنى احْتاجَ.");
    expect(firstWords("فصل الخاء", 4)).toBe("فصل الخاء");
    expect(firstWords("")).toBe("");
  });

  it("numbers the names still alike, the later ones from (2), the first as it is, in the interface's digits", () => {
    // الخطابي's غريب الحديث prints 1/112 twice, both pages opening with the same four words
    const at = "غريب الحديث، ١/١١٢ «وَقَالَ أَبُو سُلَيْمَانَ فِي حَدِيثِ…»";
    expect(numbered([at, "كتب", at, at, "كتب"], strings.ar.number)).toEqual([at, "كتب", `${at} (٢)`, `${at} (٣)`, "كتب (٢)"]);
    expect(numbered(["أ", "أ", "أ"], strings.en.number)).toEqual(["أ", "أ (2)", "أ (3)"]);
    expect(numbered(["أ", "ب"], strings.ar.number)).toEqual(["أ", "ب"]);
    expect(numbered([], strings.ar.number)).toEqual([]);
  });

  it("cuts the highlight at UTF-8 byte offsets, never by searching", () => {
    // كتب is 6 bytes; «في الكتب» puts it at bytes 9..15 (في = 4, space = 1, ال = 4)
    expect(cut("في الكتب هنا", { start_b: 9, end_b: 15 })).toEqual({
      before: "في ال",
      mark: "كتب",
      after: " هنا",
    });
  });

  it("highlights nothing with no span, or one outside the text", () => {
    const none = { before: "كتب", mark: "", after: "" };
    expect(cut("كتب")).toEqual(none);
    expect(cut("كتب", null)).toEqual(none);
    expect(cut("كتب", { start_b: 2, end_b: 99 })).toEqual(none);
    expect(cut("كتب", { start_b: 4, end_b: 4 })).toEqual(none);
  });

  it("shows the page's \\r and \\r\\n as line breaks", () => {
    expect(lines("أ\rب\r\nج\nد")).toBe("أ\nب\nج\nد");
  });

  it("takes a quote's place over its pages from the reference", () => {
    const q = { page_id: 7, end_page: 8, start_b: 10, end_b: 20 };
    expect(place(q as never)).toEqual({
      quote_page: 7,
      start_b: 10,
      end_page: 8,
      end_b: 20,
    });
  });
});

describe("an interface count", () => {
  it("cuts after its number, in either interface's digits, the text kept whole; a count said in words has no number", () => {
    expect(lead("٣ مؤلفين")).toEqual(["٣", " مؤلفين"]);
    expect(lead("٦٧٤ صفحةً")).toEqual(["٦٧٤", " صفحةً"]);
    expect(lead("1 author")).toEqual(["1", " author"]);
    expect(lead("674 pages")).toEqual(["674", " pages"]);
    expect(lead("مؤلفان")).toEqual(["", "مؤلفان"]);
    expect(lead("صفحة واحدة")).toEqual(["", "صفحة واحدة"]);
    expect(lead("…")).toEqual(["", "…"]);
  });
});

describe("drawn text", () => {
  it("puts a joiner after each word-final mark, and nowhere else", () => {
    expect(onLine("اللهَ الكِتابُ، ابن")).toBe("اللهَ\u034F الكِتابُ\u034F، ابن");
    expect(onLine("دريدٍ")).toBe("دريدٍ\u034F");
    expect(onLine("اللَّهُ")).toBe("اللَّهُ\u034F");
    expect(onLine("كتاب")).toBe("كتاب");
  });

  it("copies back the db text exactly", () => {
    for (const s of ["اللهَ الكِتابُ، ابن", "اللَّهُ\nدريدٍ", "كتب"]) expect(plain(onLine(s))).toBe(s);
  });

  it("names a control by the db's text, never with the joiner drawn on screen, its empty parts left out", () => {
    expect(named(onLine("كَتَبَ"), false, "3 معنى")).toBe("كَتَبَ 3 معنى");
    expect(named("لسان العرب", "")).toBe("لسان العرب");
    expect(named("اللَّهُ", undefined, null)).not.toContain("\u034F");
  });
});
