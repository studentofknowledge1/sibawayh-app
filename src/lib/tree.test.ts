import { describe, expect, it } from "vitest";
import type { Branch, Link, Quote, Word } from "./api";
import {
  type Arc,
  cards,
  drawn,
  foundRefs,
  EDGE,
  edgeWidth,
  greyed,
  half,
  layout,
  linkRefs,
  marked,
  openable,
  opening,
  orbRadius,
  ordered,
  pageCardWidth,
  place,
  ROW_INSET,
  refs,
  searched,
  SPAN,
  stageBox,
  wordKey,
} from "./tree";

const quote = (text: string): Quote => ({
  book: { name: "lisan", title: "لسان العرب", author: "ابن منظور" },
  page_id: 1,
  end_page: 1,
  text,
  start_b: 0,
  end_b: 2,
  misprint: false,
});
const branch = (head: string, weight: number): Branch => ({
  head,
  weight,
  references: [{ quote: quote(head), cites: [] }],
});
const word = (id: string, form: string, meanings: number, row = 0, links = 0, attestations = 0): Word => ({
  id,
  row,
  form,
  meanings,
  links,
  attestations,
  misprint: false,
});

describe("the tree", () => {
  const m = { vowelled: false, misprint: false, meanings: [] };
  it("marks the words the search matched by UUID and row, rows sharing a UUID and a form apart", () => {
    const hit = searched({ matched_words: [{ ...m, id: "x", row: 1, form: "النُّور" }] });
    expect([word("x", "النُّور", 1), word("x", "النُّور", 2, 1), word("y", "النُّور", 2, 1)].map(hit)).toEqual([
      false,
      true,
      false,
    ]);
    expect(searched({ matched_words: [] })(word("x", "راح", 1))).toBe(false);
  });

  it("opens the item at its first matched word, unless the query is its name typed bare", () => {
    const words = [
      { ...m, id: "x", row: 1, form: "والقال" },
      { ...m, id: "y", row: 0, form: "وَالقال" },
    ];
    expect(opening({ named: false, matched_words: words })).toBe(words[0]);
    expect(opening({ named: true, matched_words: words })).toBeUndefined();
    expect(opening({ named: false, matched_words: [] })).toBeUndefined();
  });

  it("marks a noun's or particle's meanings that the search found it through, none for its name", () => {
    // the row it opens at, the first matched (7): not the others the search matched
    const words = [
      { ...m, id: "x", row: 0, form: "وَإِذَا", meanings: [branch("أ", 1), branch("ب", 2)] },
      { ...m, id: "y", row: 0, form: "وإذا", meanings: [branch("ج", 1)] },
    ];
    expect([...marked({ named: false, matched_words: words })]).toEqual(["أ", "ب"]);
    expect(marked({ named: false, matched_words: [] }).size).toBe(0);
    expect(marked({ named: true, matched_words: words }).size).toBe(0);
  });

  it("greys a word with no meaning; it opens if it has attestations or links", () => {
    expect([greyed(word("a", "كتاب", 0)), openable(word("a", "كتاب", 0))]).toEqual([true, false]);
    expect([greyed(word("a", "كتاب", 0, 0, 0, 2)), openable(word("a", "كتاب", 0, 0, 0, 2))]).toEqual([true, true]);
    expect([greyed(word("a", "اكْتَتَبَه", 0, 0, 1)), openable(word("a", "اكْتَتَبَه", 0, 0, 1))]).toEqual([true, true]);
    expect([greyed(word("a", "كتاب", 1)), openable(word("a", "كتاب", 1))]).toEqual([false, true]);
  });

  it("puts the words with the most meanings first, down to none, equal counts in the API's order", () => {
    const ws = [
      word("a", "أ", 0),
      word("e", "ه", 1),
      word("b", "ب", 2),
      word("c", "ج", 0, 0, 1),
      word("d", "د", 1),
      word("f", "و", 2),
    ];
    expect(ordered(ws).map((w) => w.id)).toEqual(["b", "f", "e", "d", "a", "c"]);
  });

  it("puts the searched words first, each group by its meanings", () => {
    const ws = [word("a", "أ", 0), word("e", "ه", 1), word("b", "ب", 5), word("d", "د", 3), word("f", "و", 2)];
    const hit = (w: { id: string }) => w.id === "a" || w.id === "d";
    expect(ordered(ws, hit).map((w) => w.id)).toEqual(["d", "a", "b", "f", "e"]);
  });

  it("keys rows sharing a UUID apart by the API's row, never by order", () => {
    expect([word("x", "بِأَبَاهُ", 1, 1), word("x", "بِأَبَاهُ", 1, 0)].map(wordKey)).toEqual(["w:x:1", "w:x:0"]);
  });

  it("puts a row's meanings in the API's order, then its links", () => {
    const cs = cards({
      meanings: [branch("معروف", 3), branch("أي لانت", 1)],
      links: [{ kind: "plural", head: "كتب", misprint: false, references: [] }],
    });
    expect(cs.map((c) => c.type)).toEqual(["meaning", "meaning", "link"]);
    expect(cs[0].type === "meaning" && cs[0].branch.head).toBe("معروف");
  });

  it("shows a row with no meaning its links, then its attestations, as references at the db's place", () => {
    const book = quote("").book;
    const found = [
      { book, page_id: 7, volume: "1", page: "9", form: "اكْتَتَبَ", span: { start_b: 4, end_b: 20 } },
      { book, page_id: 8, form: "اكتتب", span: null },
    ];
    const link: Link = { kind: "synonym", head: "استملاه", misprint: false, references: [] };
    const cs = cards({ meanings: [], links: [link], attestations: found });
    expect(cs.map((c) => c.type)).toEqual(["link", "found"]);
    expect(cards({ meanings: [branch("م", 1)], links: [], attestations: found }).map((c) => c.type)).toEqual(["meaning"]);
    const rs = foundRefs(found);
    expect(rs.map((r) => [r.text, r.quote.page_id, r.quote.volume, r.at])).toEqual([
      ["اكْتَتَبَ", 7, "1", { quote_page: 7, start_b: 4, end_page: 7, end_b: 20 }],
      ["اكتتب", 8, undefined, undefined],
    ]);
  });

  it("lists a meaning's references with the quotes they cite, and a link's", () => {
    const rs = refs([
      { quote: quote("أ"), cites: [quote("ب")] },
      { quote: quote("ج"), cites: [] },
    ]);
    expect(rs.map((r) => [r.text, r.cite])).toEqual([
      ["أ", false],
      ["ب", true],
      ["ج", false],
    ]);
    expect(linkRefs([{ of: "x", text: "د", quote: quote("ه") }]).map((r) => [r.text, r.cite])).toEqual([["د", false]]);
  });

  it("makes a meaning's line thicker with its weight, within bounds", () => {
    const m = (w: number) => ({ type: "meaning", key: "m", branch: branch("م", w) }) as const;
    expect(edgeWidth(m(1))).toBe(EDGE.min);
    expect(edgeWidth(m(3))).toBeGreaterThan(edgeWidth(m(2)));
    expect(edgeWidth(m(2))).toBeGreaterThan(edgeWidth(m(1)));
    expect(edgeWidth(m(1000))).toBe(EDGE.max);
    expect(edgeWidth({ type: "link", key: "l", link: { kind: "synonym", head: "س", misprint: false, references: [] } })).toBe(
      EDGE.min,
    );
  });

  const arc = (at: number): Arc => ({ cx: 0, cy: 0, r: 100, step: 20, at });

  it("puts the item at the scroll in the arc's middle, the others along it, fading at its ends", () => {
    expect(place(arc(3), 3)).toEqual({ x: 100, y: 0, opacity: 1 });
    const below = place(arc(3), 4);
    expect(below.y).toBeGreaterThan(0);
    expect(Math.hypot(below.x, below.y)).toBeCloseTo(100);
    expect(place(arc(3), 2).y).toBeCloseTo(-below.y);
    // past the end: out of sight, far beyond
    const out = place(arc(0), 1000);
    expect([out.opacity, out.y > 100]).toEqual([0, true]);
    // at the edge: fading
    const edge = place(arc(0), (Math.sin(SPAN) * 100) / 20 - 0.3);
    expect(edge.opacity).toBeGreaterThan(0);
    expect(edge.opacity).toBeLessThan(1);
  });

  it("draws only the items on the arc, and the focused one wherever it is", () => {
    const h = half(arc(0));
    expect(drawn(arc(0), 1662)).toEqual([...Array(h + 1).keys()]);
    expect(drawn(arc(800), 1662)).toHaveLength(2 * h + 1);
    expect(drawn(arc(1661), 1662).at(-1)).toBe(1661);
    expect(drawn(arc(0), 3)).toEqual([0, 1, 2]);
    // the focused one, in order
    expect(drawn(arc(800), 1662, 2)[0]).toBe(2);
    expect(drawn(arc(0), 1662, 1500).at(-1)).toBe(1500);
    expect(drawn(arc(0), 1662, 1)).toHaveLength(h + 1);
  });

  it("puts a page card beside the fan from the default window, leaving each reference its room; under it near the least", () => {
    // the stage of the default window (1100 px: tauri.conf.json), with a scrollbar or not, and of the least (900 px)
    expect(pageCardWidth(1056, 18)).toBeGreaterThan(18 * 14);
    expect(pageCardWidth(1041, 18)).toBeDefined();
    expect(pageCardWidth(856, 18)).toBeUndefined();
    for (const f of [12, 18, 24, 32])
      for (let w = 600; w <= 3000; w += 10) {
        const card = pageCardWidth(w, f);
        if (card === undefined) continue;
        expect(card).toBeLessThanOrEqual(Math.min(f * 26, w * 0.3));
        // the fan ends a font size before the card, the card a font size before the stage's end
        const end = w - card - f * 2;
        expect(layout(end + f, f, true, true).refs + ROW_INSET + f * 8).toBeLessThanOrEqual(end + 1e-6);
      }
  });
});

// shut (nothing fanned out), the stage is only the orb's; open, the fan's
describe("the stage", () => {
  const f = 18;
  it("is only the orb's while shut: its faint disc under the heading, and room under it for its name and counts", () => {
    const shut = stageBox(900, f, false);
    const disc = orbRadius(f) * 3.3 + f * 0.4;
    expect(shut).toEqual({ h: Math.round(2 * disc), y: disc });
    // a taller name and counts under the orb take their room, with a margin; the orb stays where it is
    expect(stageBox(900, f, false, disc * 2)).toEqual({ h: Math.round(disc * 3 + f * 0.6), y: disc });
    // the window's height does not change it
    expect(stageBox(500, f, false)).toEqual(stageBox(2000, f, false));
  });
  it("is the fan's once open: 72 % of the window within 24 and 44 font sizes, the orb in its middle", () => {
    expect(stageBox(900, f, true)).toEqual({ h: 648, y: 324 });
    expect(stageBox(300, f, true)).toEqual({ h: f * 24, y: f * 12 });
    expect(stageBox(3000, f, true)).toEqual({ h: f * 44, y: f * 22 });
  });
  it("grows on opening, at every font size and window: the shut stage is smaller than the open one", () => {
    for (const size of [12, 18, 24, 32])
      for (const vh of [500, 700, 900, 1400]) {
        const [shut, open] = [stageBox(vh, size, false, size * 4), stageBox(vh, size, true)];
        expect(shut.h, `${size} ${vh}`).toBeLessThan(open.h);
        expect(shut.y).toBeLessThan(open.y);
      }
  });
});
