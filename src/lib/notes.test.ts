import { describe, expect, it } from "vitest";
import type { BookRef, Entry, Exception, Variant } from "./api";
import { flagsOf, placeOf, says, unpaged } from "./notes";

const book = (name: string, title = name): BookRef => ({ name, title, author: "" });
const proof = (root: string, root_id: string, page_id: number, quote: string | null, form = "راح"): Exception => ({
  form,
  root,
  root_id,
  book: book("tahdhib", "تهذيب اللغة"),
  page_id,
  volume: "5",
  page: "139",
  quote,
  end_page: page_id,
  start_b: 10,
  end_b: 16,
});
/** each flag as its word and, per root, its name and its proofs' pages */
const shape = (own: Exception[], all = own) =>
  flagsOf(own, all).map((f) => [f.word, f.roots.map((r) => [r.name, r.proofs.map((p) => p.page_id)])]);

describe("a root's notes", () => {
  it("shows a proof's quote only where it says more than the word, harakat and tatweel aside", () => {
    // the word alone, as written or with other marks: 23,686 of the 24,108 quotes
    for (const quote of ["راح", "رَاحَ", "راحٌ", "راَحٌ", "رـاح", " راح "]) expect(says({ form: "رَاح", quote })).toBeNull();
    // more than the word: shown as the db gives it
    expect(says({ form: "آمَهْ", quote: "إنَّ فِيمَا قُلْتَ آمَهْ" })).toBe("إنَّ فِيمَا قُلْتَ آمَهْ");
    // another word, not the form's letters: shown
    expect(says({ form: "راح", quote: "أراح" })).toBe("أراح");
    // a proof with no quote (a gharib book's): none, its book and page still shown
    expect(says({ form: "راح", quote: null })).toBeNull();
  });

  it("gives one flag to a word's vowellings, named by its letters, each root once by its UUID with all its proofs", () => {
    const [ruh, rih] = ["66c0", "5f44"];
    const own = [
      proof("روح", ruh, 1, "راح", "راح"),
      proof("ريح", rih, 2, "راح", "راح"),
      proof("روح", ruh, 3, "رَاحَ", "رَاحَ"),
      proof("ريح", rih, 3, "رَاحَ", "رَاحَ"),
    ];
    expect(shape(own)).toEqual([
      [
        "راح",
        [
          ["روح", [1, 3]],
          ["ريح", [2, 3]],
        ],
      ],
    ]);
    // named bare: a word met first vowelled is named by its letters
    expect(flagsOf(own.slice(2)).map((f) => f.word)).toEqual(["راح"]);
    // each the word alone: no quote shown
    expect(flagsOf(own)[0].roots.flatMap((r) => r.proofs.map((p) => p.quote))).toEqual([null, null, null, null]);
  });

  it("gives a word's roots together where its vowellings sit under different roots (آلُ and آلٍ: آل under three)", () => {
    const [ahl, awl, aly] = ["a1", "a2", "a3"];
    const own = [
      proof("أهل", ahl, 1, "آلُ", "آلُ"),
      proof("أول", awl, 2, "آلُ", "آلُ"),
      proof("ألي", aly, 3, "آلٍ", "آلٍ"),
      proof("أول", awl, 4, "آلٍ", "آلٍ"),
    ];
    expect(shape(own)).toEqual([
      [
        "آل",
        [
          ["أهل", [1]],
          ["أول", [2, 4]],
          ["ألي", [3]],
        ],
      ],
    ]);
    // an item listing only آلُ (أهل): the lookup's other items list آلٍ, and its root is the word's too
    expect(shape(own.slice(0, 2), own)).toEqual(shape(own));
  });

  it("keeps words of other letters apart, each its own roots, never their union: hamza seats, ى/ي and ة/ه count", () => {
    // ابن matches أبن, listed under أبن، بنن، بين, and ابن, listed under أبن، بني: two flags, not one of four roots
    const own = [
      proof("أبن", "a1", 1, "أبن", "أبن"),
      proof("بنن", "b2", 2, "أبن", "أبن"),
      proof("بين", "c3", 3, "أبن", "أبن"),
      proof("أبن", "a1", 4, "ابن", "ابن"),
      proof("بني", "d4", 5, "ابن", "ابن"),
    ];
    expect(shape(own)).toEqual([
      [
        "أبن",
        [
          ["أبن", [1]],
          ["بنن", [2]],
          ["بين", [3]],
        ],
      ],
      [
        "ابن",
        [
          ["أبن", [4]],
          ["بني", [5]],
        ],
      ],
    ]);
    const words = (forms: string[]) => flagsOf(forms.map((f, i) => proof("ر", `r${i}`, i, f, f))).map((f) => f.word);
    expect(words(["هدى", "هدي", "صلاة", "صلاه", "أل", "آل"])).toEqual(["هدى", "هدي", "صلاة", "صلاه", "أل", "آل"]);
    // a word the item does not list is not its flag, though another item's proofs name it
    expect(shape(own.slice(3), own).map(([word]) => word)).toEqual(["ابن"]);
  });

  it("shows two references to one page that read alike once, the first's place kept; a quote that says more apart", () => {
    const first = { ...proof("روح", "66c0", 7, "راحٌ", "راحٌ"), start_b: 386, end_b: 394 };
    const second = { ...proof("روح", "66c0", 7, "رَاحٌ", "رَاحٌ"), start_b: 81, end_b: 91 };
    const more = proof("روح", "66c0", 7, "ثم راح القوم");
    const other = { ...proof("روح", "66c0", 7, "راح"), book: book("ayn", "العين") };
    // the lookup's other items give the same proofs again: once
    const [flag] = flagsOf([first, second, more, other], [first, second, more, other, first, other]);
    expect(flag.roots[0].proofs.map((p) => [p.book.name, p.page_id, p.quote, p.start_b])).toEqual([
      ["tahdhib", 7, null, 386],
      ["tahdhib", 7, "ثم راح القوم", 10],
      ["ayn", 7, null, 10],
    ]);
  });

  it("names two items shown alike apart, by their UUIDs (متى the root and the particle)", () => {
    const [flag] = flagsOf([proof("متى", "b1b1", 4, "متى", "متى"), proof("متى", "b2b2", 4, "متى", "متى")]);
    expect(flag.roots.map((r) => [r.name, r.id])).toEqual([
      ["متى", "b1b1"],
      ["متى", "b2b2"],
    ]);
    expect(flagsOf([])).toEqual([]);
  });

  it("opens a proof's page with its place highlighted, as a quote's; nowhere where the page lacks it", () => {
    expect(placeOf(proof("روح", "66c0", 2324436, "راح"))).toEqual({
      quote_page: 2324436,
      start_b: 10,
      end_page: 2324436,
      end_b: 16,
    });
    expect(placeOf({ ...proof("روح", "66c0", 1, "راح"), start_b: null, end_b: null, end_page: null })).toBeUndefined();
  });

  it("names a spelling's books where the db gives no entry of it, with no page", () => {
    const entry = (name: string): Entry => ({ book: book(name), heading: "أبا", page_id: 1, last_page: 1 });
    const v: Variant = {
      spelling: "أبا",
      books: ["lisan", "ayn", "sihah"],
      sources: [book("lisan"), book("ayn"), book("sihah")],
      entries: [entry("ayn")],
    };
    expect(unpaged(v).map((b) => b.name)).toEqual(["lisan", "sihah"]);
    expect(unpaged({ ...v, entries: [entry("lisan"), entry("ayn"), entry("sihah")] })).toEqual([]);
  });
});
