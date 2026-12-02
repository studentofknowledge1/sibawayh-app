import { describe, expect, it } from "vitest";
import { closeAll, closeLibrary, closePage, LEXICON, LIBRARY, openLibrary, openPage, showing, tabName, tabs } from "./tabs.svelte";

describe("the tabs", () => {
  it("opens each page in a new tab and shows it, the lexicon's tab staying", () => {
    const a = openPage("lisan", "لسان العرب", 1);
    const b = openPage("lisan", "لسان العرب", 2, {
      quote_page: 2,
      start_b: 0,
      end_page: 2,
      end_b: 4,
    });
    expect(a).not.toBe(b);
    expect(tabs.active).toBe(b);
    expect(tabs.pages.map((p) => [p.id, p.opened])).toEqual([
      [a, 0],
      [b, 0],
    ]);
    expect(tabs.pages[1].at?.end_b).toBe(4);

    tabs.active = a;
    closePage(a); // the one shown: its neighbour shows
    expect(tabs.active).toBe(b);
    closePage(b);
    expect(tabs.active).toBe(LEXICON);
    closePage(LEXICON); // never closed
    expect(tabs.pages).toEqual([]);
  });

  it("keeps the shown tab when another closes", () => {
    const a = openPage("ayn", "العين", 2);
    const b = openPage("ayn", "العين", 3);
    closePage(a);
    expect(tabs.active).toBe(b);
    closePage(b);
  });

  it("names a tab after the book, volume and page it shows, as the book turns", () => {
    // a page opened from a bookmark knows only its book's stable name until the page comes
    const a = openPage("lisan", "lisan", 7);
    expect(tabs.pages[0].shown).toBeUndefined();
    const shown = (id: number, volume: string, page: string) => ({ id, volume, page, author: "ابن منظور" });
    showing(a, "لسان العرب", shown(7, "1", "208"));
    showing(a, "لسان العرب", shown(8, "1", "209"));
    showing(999, "x", shown(9, "9", "9")); // a closed tab: nothing
    expect(tabs.pages.map((p) => [p.title, p.shown])).toEqual([["لسان العرب", shown(8, "1", "209")]]);
    closePage(a);
  });

  it("shows the tab of a page open already instead of a second one, opened again with this reference's quote", () => {
    const at = { quote_page: 5, start_b: 0, end_page: 5, end_b: 4 };
    const other = { quote_page: 5, start_b: 90, end_page: 5, end_b: 98 };
    const a = openPage("ayn", "العين", 5, at);
    const tab = tabs.pages[0];
    tabs.active = LEXICON;
    // the same quote: its tab shown and opened again, the quote brought into view
    expect(openPage("ayn", "العين", 5, { ...at })).toBe(a);
    expect([tabs.active, tab.opened, tab.at]).toEqual([a, 1, at]);
    // another quote on that page: the same tab, with that quote; a reference with none, the page with none
    tabs.active = LEXICON;
    expect(openPage("ayn", "العين", 5, other)).toBe(a);
    expect([tabs.active, tab.opened, tab.at]).toEqual([a, 2, other]);
    expect(openPage("ayn", "العين", 5)).toBe(a);
    expect([tab.opened, tab.at]).toEqual([3, undefined]);
    // a tab turned on: the page it shows now is the one it has open, and opens again
    showing(a, "العين", { id: 6, volume: "", page: "6", author: "الخليل" });
    const c = openPage("ayn", "العين", 5);
    expect(c).not.toBe(a);
    expect(openPage("ayn", "العين", 6, other)).toBe(a);
    expect([tab.page, tab.at, tab.opened]).toEqual([6, other, 4]);
    // another book's page of that id: its own tab
    const d = openPage("lisan", "لسان العرب", 6);
    expect(tabs.pages.map((p) => p.id)).toEqual([a, c, d]);
    for (const id of [a, c, d]) closePage(id);
  });

  it("names a tab by its book's title, and its author too beside another open book of that title", () => {
    const by = (author: string) => ({ id: 1, volume: "", page: "1", author });
    const a = openPage("gharib-1", "غريب الحديث", 1);
    showing(a, "غريب الحديث", by("أبو عبيد"));
    expect(tabName(tabs.pages[0])).toBe("غريب الحديث");
    const b = openPage("gharib-2", "غريب الحديث", 1);
    showing(b, "غريب الحديث", by("ابن قتيبة"));
    const c = openPage("gharib-1", "غريب الحديث", 3); // its page not come yet: its author not known
    expect(tabs.pages.map(tabName)).toEqual(["غريب الحديث — أبو عبيد", "غريب الحديث — ابن قتيبة", "غريب الحديث"]);
    for (const id of [a, b, c]) closePage(id);
  });

  it("opens the library in one tab of its own, shown; closing it shows the lexicon's", () => {
    openLibrary();
    openLibrary();
    expect([tabs.library, tabs.active]).toEqual([true, LIBRARY]);
    closeLibrary();
    expect([tabs.library, tabs.active]).toEqual([false, LEXICON]);
  });

  it("closes every book's tab and the library's at once, the lexicon's staying", () => {
    openPage("lisan", "لسان العرب", 1);
    openPage("maqayis", "معجم مقاييس اللغة", 5);
    openLibrary();
    tabs.active = LEXICON;
    closeAll();
    expect([tabs.pages, tabs.library, tabs.active]).toEqual([[], false, LEXICON]);
  });
});
