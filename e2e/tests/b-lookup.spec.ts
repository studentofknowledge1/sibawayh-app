import { expect, test, type APIRequestContext } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// GET /v1/lookup, the normal search, on the test db. Arabic is compared
// NFC-normalized.

type Quote = { book: { name: string }; volume: string | null; page: string | null; page_id: number; text: string };
type Branch = { references: { quote: Quote }[] };
type Item = {
  id: string;
  kind: string;
  display: string;
  via: string;
  forms: string[];
  has_words: boolean;
  named: boolean;
  counts: { words: number; meanings: number; books: number };
  root_meanings: Branch[];
  meanings: Branch[];
  matched_words: {
    id: string;
    row: number;
    form: string;
    vowelled: boolean;
    misprint: boolean;
    correct: string | null;
    meanings: Branch[];
  }[];
  variants: { spelling: string; books: string[] }[];
  exception: boolean;
  exceptions: {
    form: string;
    root: string;
    root_id: string;
    book: { name: string };
    page_id: number;
    volume: string | null;
    page: string | null;
    quote: string | null;
    end_page: number | null;
    start_b: number | null;
    end_b: number | null;
  }[];
  entries: { book: { name: string }; heading: string; page_id: number }[];
};
type Lookup = { query: string; folded: string; stage: string; items: Item[]; books: { book: string; pages: number }[] };

const nfc = (s: string) => s.normalize("NFC");

async function lookup(request: APIRequestContext, q: string): Promise<Lookup> {
  const res = await request.get("/v1/lookup", { params: { q } });
  expect(res.status(), q).toBe(200);
  return res.json();
}

function item(r: Lookup, display: string): Item {
  const i = r.items.find((x) => nfc(x.display) === nfc(display));
  expect(i, `${display} in ${r.items.map((x) => x.display)}`).toBeDefined();
  return i!;
}

test.beforeAll(async ({ request }) => untilReady(request));

test("lookup كتب returns the root كتب, its Maqāyīs meaning first with volume and page, and its counts", async ({
  request,
}) => {
  const r = await lookup(request, "كتب");
  expect(r.stage).toBe("lexicon");
  const ktb = r.items[0];
  expect([ktb.id, ktb.kind, nfc(ktb.display)]).toEqual([KTB, "root", nfc("كتب")]);
  const lead = ktb.root_meanings[0].references[0].quote;
  expect(nfc(lead.text)).toBe(nfc("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"));
  expect([lead.book.name, lead.volume, lead.page]).toEqual(["maqayis", "5", "158"]);
  expect(ktb.counts.books).toBe(21);
  expect(ktb.counts.words, "its words are its derivative rows").toBe(412);
  expect(ktb.counts.meanings).toBeGreaterThan(0);
});

test("a root meaning from the review (فتح) leads; a root with none (ريح) shows none, only its counts", async ({
  request,
}) => {
  const q = item(await lookup(request, "فتح"), "فتح").root_meanings[0].references[0].quote;
  expect(nfc(q.text)).toBe(nfc("الفاء والتاء والحاء أصلٌ صحيح يدلُّ على خلافِ الإغلاق."));
  expect(q.book.name).toBe("maqayis");
  expect(q.volume && q.page).toBeTruthy();
  const rih = item(await lookup(request, "ريح"), "ريح");
  expect(rih.kind).toBe("root");
  expect([rih.root_meanings, rih.meanings]).toEqual([[], []]);
  expect(rih.counts.words * rih.counts.meanings * rih.counts.books).toBeGreaterThan(0);
});

test("كُتُبٌ and كتب find the root كتب; with marks, the word written exactly so ranks first", async ({ request }) => {
  for (const [q, exact] of [
    ["كُتُبٌ", "كُتُبٌ"],
    ["كِتَابٌ", "كِتَابٌ"],
    ["الْكِتَابُ", "الْكِتَابُ"],
  ]) {
    const r = await lookup(request, q);
    expect(nfc(r.items[0].display), q).toBe(nfc("كتب"));
    expect(r.items[0].via, q).toBe("word_roots");
    expect(nfc(r.items[0].matched_words[0].form), q).toBe(nfc(exact));
  }
  expect(nfc((await lookup(request, "كتب")).items[0].display)).toBe(nfc("كتب"));
  // NFD input (marks decomposed) is the same query
  expect(nfc((await lookup(request, "كُتُبٌ".normalize("NFD"))).items[0].display)).toBe(nfc("كتب"));
});

// the item spelled exactly as typed (harakat aside) comes first; the others keep their
// order, before the item whose rows write the form more often
for (const [q, before] of [
  ["ريح", "روح"],
  ["قلت", "قول"],
  ["أذن", "إذا"],
] as const) {
  test(`${q} finds the item ${q} first, then ${before} (it writes the form more often)`, async ({ request }) => {
    const r = await lookup(request, q);
    expect(r.items.map((i) => i.display).slice(0, 2)).toEqual([q, before]);
  });
}

test("راح shows روح and ريح, each with the word's meanings there and both roots with their proofs", async ({
  request,
}) => {
  const r = await lookup(request, "راح");
  const [ruh, rih] = [item(r, "روح").id, item(r, "ريح").id];
  for (const root of ["روح", "ريح"]) {
    const i = item(r, root);
    expect(i.exception, root).toBe(true);
    // the same list under each: every item راح is listed under, named with its UUID, with its own proof and the
    // quote's place on its page
    const proofs = i.exceptions.filter((e) => e.form === "راح");
    expect(proofs.map((e) => [e.root, e.root_id, e.book.name]), root).toEqual([
      ["روح", ruh, "sihah"],
      ["ريح", rih, "ayn"],
    ]);
    const highlighted: string[] = [];
    for (const p of proofs) {
      expect(p.quote!.length * p.page_id, root).toBeGreaterThan(0);
      expect(p.volume && p.page, root).toBeTruthy();
      expect(p.end_page, root).toBe(p.page_id);
      const at = { quote_page: p.page_id, start_b: p.start_b!, end_page: p.end_page!, end_b: p.end_b! };
      const page = await (await request.get(`/v1/books/${p.book.name}/pages/${p.page_id}`, { params: at })).json();
      expect(page.highlight, root).toEqual({ start_b: p.start_b, end_b: p.end_b });
      highlighted.push(new TextDecoder().decode(new TextEncoder().encode(page.text).slice(p.start_b!, p.end_b!)));
    }
    // the quote as written, then the harakat its page writes right after it: «راح» is «راحُ» and «راحٌ» there
    expect(highlighted.map(nfc), root).toEqual(["راحُ", "راحٌ"].map(nfc));
    expect(i.matched_words.some((w) => w.meanings.length > 0), root).toBe(true);
  }
});

test("أبو shows its other spelling ءبو; ءبو leads to أبو", async ({ request }) => {
  const abw = item(await lookup(request, "أبو"), "أبو");
  expect(abw.variants.map((v) => nfc(v.spelling))).toContain(nfc("ءبو"));
  const r = await lookup(request, "ءبو");
  expect([nfc(r.items[0].display), r.items[0].via]).toEqual([nfc("أبو"), "variant"]);
});

test("a noun (بصم) and a particle (إذا): a meanings tree, no words branch", async ({ request }) => {
  for (const [q, kind] of [
    ["بصم", "noun"],
    ["إذا", "particle"],
  ]) {
    const i = item(await lookup(request, q), q);
    expect(i.kind).toBe(kind);
    // typed bare, its name: no row opens or is marked
    expect([i.has_words, i.counts.words, i.named, i.root_meanings.length], q).toEqual([false, 0, true, 0]);
    expect(i.meanings.length, q).toBeGreaterThan(0);
    expect(i.counts.meanings, q).toBe(i.meanings.length);
  }
});

// of several matching rows, the one that opens is the first matched word, for now:
// typed bare, the first in the fan's order, the most meanings (والقال's rows, the example before, are merged since
// the attached-particles fix)
test("القال typed bare: the first matched word is its row of 3 meanings, not its first row (none, first in the db)", async ({
  request,
}) => {
  const r = await lookup(request, "القال");
  const first = r.items[0].matched_words[0];
  expect([r.items[0].display, first.form, first.row, first.meanings.length, r.items[0].named]).toEqual([
    "قول",
    "القال",
    1,
    3,
    false,
  ]);
  const none = r.items[0].matched_words.find((w) => w.id === first.id && w.row === 0);
  expect([none?.form, none?.meanings.length]).toEqual(["القال", 0]);
});

// a tatweel is not a haraka: كـتب, ـكتب, كتبـ and نـور are the item's name typed
// bare, `named` as كتب and نور (`text::has_harakat`)
test("كـتب with a tatweel and no haraka is the item's name typed bare: named, as كتب", async ({ request }) => {
  for (const [q, name] of [
    ["كـتب", "كتب"],
    ["ـكتب", "كتب"],
    ["كتبـ", "كتب"],
    ["نـور", "نور"],
  ]) {
    const r = await lookup(request, q);
    expect([r.items[0].display, r.items[0].named], q).toEqual([name, true]);
  }
});

// a tatweel only draws a letter longer (no haraka, no letter; no row of lexicon.db holds one), so a
// vowelled word drawn with one opens the row the word without it opens (the tatweel cleaned from the
// query; typed with harakat, the row written exactly so). It was compared with the tatweel in: النُّـور opened
// النُّورُ (4 meanings on the full data), not النُّور (2), and كَـتَبَ opened كتب, not كَتَبَ.
test(
  "a vowelled word drawn with a tatweel opens the row it opens without: النُّـور as النُّور, كَـتَبَ as كَتَبَ",
  async ({ request }) => {
    for (const [drawn, typed] of [
      ["النُّـور", "النُّور"],
      ["كَـتَبَ", "كَتَبَ"],
    ]) {
      const [a, b] = [await lookup(request, drawn), await lookup(request, typed)];
      const opens = (r: Lookup) =>
        r.items.map((i) => [i.display, i.named, i.matched_words[0]?.form, i.matched_words[0]?.row]);
      expect(opens(a), drawn).toEqual(opens(b));
    }
  },
);

test("an unused root (ج ف ق): shown as unused, with its reference, nothing else", async ({ request }) => {
  const i = item(await lookup(request, "ج ف ق"), "ج ف ق");
  expect(i.kind).toBe("unused");
  expect(i.entries.map((e) => [e.book.name, e.page_id])).toEqual([["jamhara", 2_328_320]]);
  expect([i.has_words, i.root_meanings, i.meanings, i.matched_words, i.variants]).toEqual([false, [], [], [], []]);
  // typed as its letters, unspaced, it is found too
  const r = await lookup(request, "جفق");
  expect(r.items.map((x) => [x.kind, nfc(x.display)])).toEqual([["unused", nfc("ج ف ق")]]);
});

test("ززززز: stage one and stage two find nothing, not found; a word only the books use is stage two", async ({
  request,
}) => {
  const r = await lookup(request, "ززززز");
  expect([r.stage, r.items, r.books]).toEqual(["not_found", [], []]);
  const t = await lookup(request, "تحتاج");
  expect([t.stage, t.items.length]).toEqual(["books", 0]);
  // the test db's pages that use it (one of نور's among them)
  expect(t.books.reduce((n, b) => n + b.pages, 0)).toBe(8);
  expect((await lookup(request, "زز")).stage).toBe("too_short");
});

// FTS syntax inside the word reaches the books search as text (an unbalanced quote there is an FTS error unless the
// phrase is quoted); around the word it is punctuation the query cleaning trims, so the root is found
test("FTS syntax and quotes in the query are text: never an error", async ({ request }) => {
  for (const q of ['كت"ب', 'ك"تب', "كت*ب", "كتب OR علم", "NEAR(كتب علم)", "كتب -علم", "كت{ب}ب", "كت'ب --x", 'كت""ب']) {
    const r = await lookup(request, q);
    expect(["books", "not_found"], q).toContain(r.stage);
  }
  for (const q of ['كتب"', '"كتب', "كتب*", "{كتب}", "(كتب)", "كتب' --"]) {
    const r = await lookup(request, q);
    expect([r.stage, nfc(r.items[0]?.display ?? "")], q).toEqual(["lexicon", nfc("كتب")]);
  }
});

test("B lookup without q is 400 bad_request", async ({ request }) => {
  const res = await request.get("/v1/lookup");
  expect(res.status()).toBe(400);
  expect((await res.json()).error).toBe("bad_request");
});

// a word pasted with an invisible mark, in presentation forms (a mark's too, U+FE70 ﹰ: a PDF's tanwīn), or with
// punctuation is the word
test("a pasted word with an invisible mark, presentation forms or punctuation finds the same root", async ({
  request,
}) => {
  for (const q of ["‏كتب", "كت‍ب", "‌كتب", "﻿كتب", "ﻛﺘﺐ", "كتب.", "كتب؟", "«كتب»", "كتبﹰ", "كتبﹼ", "ﻛﺘﺐﹸ"]) {
    const r = await lookup(request, q);
    expect([r.stage, nfc(r.items[0]?.display ?? "")], JSON.stringify(q)).toEqual(["lexicon", nfc("كتب")]);
  }
});

// the app draws U+200C after a word-final mark (U+034F up to 1.0.2); a word taken from the screen without the copy
// event (X11's middle-click paste, a drag into the field) carries it: it is invisible too
test("a word pasted from the screen with the joiner finds the same root", async ({ request }) => {
  for (const q of ["كَتَبَ\u200C", "كَ\u200Cتَبَ\u200C", "كَتَبَ\u034F", "كَ\u034Fتَبَ\u034F"]) {
    const r = await lookup(request, q);
    expect([r.stage, nfc(r.items[0]?.display ?? "")], JSON.stringify(q)).toEqual(["lexicon", nfc("كتب")]);
  }
});
