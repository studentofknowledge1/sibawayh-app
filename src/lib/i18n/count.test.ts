import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../ui.svelte";
import { counted, digits, numeral } from "./count";

// every counted noun of the interface, at the numbers where the plural rules change
const AT = [0, 1, 2, 3, 10, 11, 99, 100, 101, 102, 103, 111, 674];

/** By language and noun: its forms at AT, the Arabic in Arabic digits. */
const FORMS = {
  ar: {
    words: ["٠ كلمة", "كلمة واحدة", "كلمتان", "٣ كلمات", "١٠ كلمات", "١١ كلمةً", "٩٩ كلمةً", "١٠٠ كلمة", "١٠١ كلمة", "١٠٢ كلمة", "١٠٣ كلمات", "١١١ كلمةً", "٦٧٤ كلمةً"],
    meanings: ["٠ معنى", "معنى واحد", "معنيان", "٣ معانٍ", "١٠ معانٍ", "١١ معنًى", "٩٩ معنًى", "١٠٠ معنى", "١٠١ معنى", "١٠٢ معنى", "١٠٣ معانٍ", "١١١ معنًى", "٦٧٤ معنًى"],
    authors: ["٠ مؤلف", "مؤلف واحد", "مؤلفان", "٣ مؤلفين", "١٠ مؤلفين", "١١ مؤلفًا", "٩٩ مؤلفًا", "١٠٠ مؤلف", "١٠١ مؤلف", "١٠٢ مؤلف", "١٠٣ مؤلفين", "١١١ مؤلفًا", "٦٧٤ مؤلفًا"],
    books: ["٠ كتاب", "كتاب واحد", "كتابان", "٣ كتب", "١٠ كتب", "١١ كتابًا", "٩٩ كتابًا", "١٠٠ كتاب", "١٠١ كتاب", "١٠٢ كتاب", "١٠٣ كتب", "١١١ كتابًا", "٦٧٤ كتابًا"],
    pages: ["٠ صفحة", "صفحة واحدة", "صفحتان", "٣ صفحات", "١٠ صفحات", "١١ صفحةً", "٩٩ صفحةً", "١٠٠ صفحة", "١٠١ صفحة", "١٠٢ صفحة", "١٠٣ صفحات", "١١١ صفحةً", "٦٧٤ صفحةً"],
    places: ["٠ موضع", "موضع واحد", "موضعان", "٣ مواضع", "١٠ مواضع", "١١ موضعًا", "٩٩ موضعًا", "١٠٠ موضع", "١٠١ موضع", "١٠٢ موضع", "١٠٣ مواضع", "١١١ موضعًا", "٦٧٤ موضعًا"],
  },
  en: {
    words: AT.map((n) => (n === 1 ? "1 word" : `${n} words`)),
    meanings: AT.map((n) => (n === 1 ? "1 meaning" : `${n} meanings`)),
    authors: AT.map((n) => (n === 1 ? "1 author" : `${n} authors`)),
    books: AT.map((n) => (n === 1 ? "1 book" : `${n} books`)),
    pages: AT.map((n) => (n === 1 ? "1 page" : `${n} pages`)),
    places: AT.map((n) => (n === 1 ? "1 place" : `${n} places`)),
  },
};

describe("a count agrees with its number", () => {
  for (const lang of ["ar", "en"] as const) {
    for (const noun of Object.keys(strings[lang].count) as (keyof typeof FORMS.ar)[]) {
      it(`counts ${noun} in ${lang === "ar" ? "Arabic" : "English"}`, () => {
        expect(AT.map(strings[lang].count[noun])).toEqual(FORMS[lang][noun]);
      });
    }
  }

  it("covers every counted noun, the same in both languages", () => {
    expect(Object.keys(strings.ar.count).sort()).toEqual(Object.keys(FORMS.ar).sort());
    expect(Object.keys(strings.en.count).sort()).toEqual(Object.keys(FORMS.en).sort());
  });

  it("counts a root's words, meanings and books so on its line", () => {
    const c = { words: 495, meanings: 272, books: 21 };
    expect(strings.ar.counts(c, true)).toBe("٤٩٥ كلمةً · ٢٧٢ معنًى · ٢١ كتابًا");
    expect(strings.ar.counts({ words: 1, meanings: 2, books: 3 }, true)).toBe("كلمة واحدة · معنيان · ٣ كتب");
    expect(strings.en.counts(c, true)).toBe("495 words · 272 meanings · 21 books");
    expect(strings.en.counts({ words: 1, meanings: 1, books: 1 }, true)).toBe("1 word · 1 meaning · 1 book");
  });

  it("shows no words count for an item with no words branch, a noun or a particle", () => {
    const c = { words: 0, meanings: 28, books: 9 };
    expect(strings.ar.counts(c, false)).toBe("٢٨ معنًى · ٩ كتب");
    expect(strings.en.counts(c, false)).toBe("28 meanings · 9 books");
  });

  it("agrees the import's summary with what it skipped: its pronoun by the count", () => {
    expect([0, 1, 2, 3, 10, 11, 100, 102].map((n) => strings.ar.tally("الترجمات", 4, n))).toEqual([
      "الترجمات: أُضيف ٤",
      "الترجمات: أُضيف ٤، وتُرك ١ لوجوده",
      "الترجمات: أُضيف ٤، وتُرك ٢ لوجودهما",
      "الترجمات: أُضيف ٤، وتُرك ٣ لوجودها",
      "الترجمات: أُضيف ٤، وتُرك ١٠ لوجودها",
      "الترجمات: أُضيف ٤، وتُرك ١١ لوجودها",
      "الترجمات: أُضيف ٤، وتُرك ١٠٠ لوجودها",
      "الترجمات: أُضيف ٤، وتُرك ١٠٢ لوجودها",
    ]);
    expect(strings.en.tally("Translations", 4, 1)).toBe("Translations: 4 added, 1 skipped as already there");
  });

  it("says an import that added nothing so, and leaves out what it skipped when nothing was", () => {
    expect([strings.ar.tally("الترجمات", 1, 0), strings.ar.tally("الترجمات", 0, 2), strings.ar.tally("السجل", 0, 0)]).toEqual([
      "الترجمات: أُضيف ١",
      "الترجمات: لم يُضف شيء، وتُرك ٢ لوجودهما",
      "السجل: لم يُضف شيء",
    ]);
    expect([strings.en.tally("Translations", 1, 0), strings.en.tally("Translations", 0, 2), strings.en.tally("History", 0, 0)]).toEqual([
      "Translations: 1 added",
      "Translations: nothing added, 2 skipped as already there",
      "History: nothing added",
    ]);
  });

  it("names the roots a written word is listed under by their count, and joins their names, in both languages", () => {
    // after the word (ItemCard.svelte: «راح في مادتين: روح وريح», "راح under 2 roots: روح and ريح"): 2 the
    // dual, genitive after «في»; 3 to 7 (the most a word's letters are listed under, its vowellings together: 696
    // words under 3 to 7) the plural of a few; the other forms as 11.5 gives them
    expect([1, 2, 3, 4, 5, 6, 7, 11, 100].map(strings.ar.exception)).toEqual([
      "في مادة واحدة",
      "في مادتين",
      "في ٣ مواد",
      "في ٤ مواد",
      "في ٥ مواد",
      "في ٦ مواد",
      "في ٧ مواد",
      "في ١١ مادةً",
      "في ١٠٠ مادة",
    ]);
    expect([2, 3, 7].map(strings.en.exception)).toEqual(["under 2 roots", "under 3 roots", "under 7 roots"]);
    // the badge joins the names so (ItemCard.svelte)
    const join = (lang: "ar" | "en", names: string[]) =>
      names.map((name, i) => (i ? strings[lang].and(names.length, i) : "") + name).join("");
    expect(join("ar", ["روح", "ريح"])).toBe("روح وريح");
    expect(join("ar", ["أبد", "بدد", "بدو"])).toBe("أبد وبدد وبدو");
    expect(join("en", ["روح", "ريح"])).toBe("روح and ريح");
    expect(join("en", ["أبد", "بدد", "بدو", "أبو"])).toBe("أبد, بدد, بدو and أبو");
  });

  it("takes the category from Intl.PluralRules, a category with no form taking `other`'s", () => {
    const n = counted("ar", { one: "#: one", other: "#: other" });
    expect([0, 1, 2, 3, 11, 100].map(n)).toEqual(["٠: other", "١: one", "٢: other", "٣: other", "١١: other", "١٠٠: other"]);
  });
});

describe("the interface's digits", () => {
  afterEach(() => void vi.restoreAllMocks());

  const N = [0, 1, 9, 10, 85, 368, 674, 1340, 65535];

  it("writes a number in Arabic digits in Arabic, whole, with no grouping", () => {
    expect(N.map(numeral("ar"))).toEqual(["٠", "١", "٩", "١٠", "٨٥", "٣٦٨", "٦٧٤", "١٣٤٠", "٦٥٥٣٥"]);
  });

  it("writes it in 0-9 in English, whole", () => {
    expect(N.map(numeral("en"))).toEqual(N.map(String));
  });

  it("names the digits it writes, whatever the engine's default for the language", () => {
    // an engine whose Arabic writes 0-9 unless told (CLDR's Arabic of the Maghreb does), and whose English writes
    // Arabic digits: a locale with no numbering named takes them
    const Real = Intl.NumberFormat;
    vi.spyOn(Intl, "NumberFormat").mockImplementation(function (locale?: string | string[], options?: Intl.NumberFormatOptions) {
      const named = String(locale).includes("-u-nu-");
      return new Real(named ? locale : String(locale).startsWith("ar") ? "ar-u-nu-latn" : "en-u-nu-arab", options);
    } as typeof Intl.NumberFormat);
    expect([numeral("ar")(674), numeral("en")(674)]).toEqual(["٦٧٤", "674"]);
  });

  it("maps a db string's digits, its other characters kept: Arabic digits in Arabic, 0-9 in English", () => {
    expect(["5", "368", "1614", "0", "", "12 أ", "١٢"].map(digits("ar"))).toEqual(["٥", "٣٦٨", "١٦١٤", "٠", "", "١٢ أ", "١٢"]);
    expect(["5", "368", "12 أ"].map(digits("en"))).toEqual(["5", "368", "12 أ"]);
  });

  it("writes every number of the Arabic interface's sentences in Arabic digits", () => {
    const ar = strings.ar;
    expect([
      ar.welcomeStep(3, 3),
      ar.number(18),
      ar.pageMark("lisan", 8101),
      ar.fontSizeRange(12, 32),
      ar.portRange,
      ar.portInUse(28500),
      ar.tally("الترجمات", 12, 3),
    ]).toEqual([
      "٣ من ٣",
      "١٨",
      "lisan، الصفحة ٨١٠١",
      "حجم الخط عدد صحيح من ١٢ إلى ٣٢.",
      "المنفذ عدد صحيح من ١ إلى ٦٥٥٣٥.",
      "المنفذ ٢٨٥٠٠ يستعمله برنامج آخر",
      "الترجمات: أُضيف ١٢، وتُرك ٣ لوجودها",
    ]);
    const en = strings.en;
    expect([en.welcomeStep(3, 3), en.number(18), en.pageMark("lisan", 8101), en.fontSizeRange(12, 32), en.portInUse(28500)]).toEqual([
      "3 of 3",
      "18",
      "lisan, page 8101",
      "The font size is a whole number from 12 to 32.",
      "Port 28500 is used by another program",
    ]);
  });

  it("has no digit 0-9 in the Arabic interface's text but its addresses, typed as they are in other programs", () => {
    const texts = (o: unknown, at: string): [string, string][] =>
      typeof o === "string"
        ? [[at, o]]
        : o && typeof o === "object"
          ? Object.entries(o).flatMap(([k, v]) => texts(v, `${at}.${k}`))
          : [];
    const ascii = texts(strings.ar, "ar").filter(([, s]) => /[0-9]/.test(s));
    expect(ascii).toEqual([["ar.loopback", "الواجهة البرمجية للبرامج الأخرى على 127.0.0.1"]]);
    expect(strings.ar.loopbackAt(28461)).toBe("تعمل على http://127.0.0.1:28461/v1، ووثائقها على /docs");
  });
});
