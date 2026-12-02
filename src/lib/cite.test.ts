import { describe, expect, it } from "vitest";
import { cite } from "./cite";
import { strings } from "./ui.svelte";

const book = { name: "lisan", title: "لسان العرب", author: "ابن منظور" };

describe("a copy with its citation", () => {
  it("puts the text, then each source's book, volume and page on a line of its own", () => {
    const text = cite(strings.ar, "الكِتابُ معروف", [
      { book, volume: "1", page: "698" },
      { book: { ...book, title: "تاج العروس" }, volume: null, page: "12" },
    ]);
    expect(text).toBe("الكِتابُ معروف\n— لسان العرب، ١/٦٩٨\n— تاج العروس، ص ١٢");
  });

  it("says the place in the interface's language, after the Arabic comma that follows an Arabic title", () => {
    expect(cite(strings.en, "نص", [{ book, page: "12" }])).toBe("نص\n— لسان العرب، p. 12");
  });

  it("writes the place in the interface's digits, as on the screen, the quoted text's own digits as stored", () => {
    const nihaya = { ...book, title: "النهاية في غريب الحديث والأثر" };
    const quote = "إِذَا لَمْ يَبْقَ لَهُ مَالٌ 12 ١٣";
    expect(cite(strings.ar, quote, [{ book: nihaya, volume: "3", page: "470" }])).toBe(
      `${quote}\n— النهاية في غريب الحديث والأثر، ٣/٤٧٠`,
    );
    expect(cite(strings.en, quote, [{ book: nihaya, volume: "3", page: "470" }])).toBe(
      `${quote}\n— النهاية في غريب الحديث والأثر، 3/470`,
    );
  });

  it("names the book alone when the source has no page", () => {
    expect(cite(strings.ar, "نص", [{ book }])).toBe("نص\n— لسان العرب");
  });
});
