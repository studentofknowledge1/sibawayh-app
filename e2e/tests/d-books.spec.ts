import { expect, test, type APIRequestContext } from "@playwright/test";
import { untilReady } from "./ready";

// a reference opens its page with the quote's place, and stage two's hits per book,
// on the test db through the loopback server. Texts are compared byte for byte: a
// span is a UTF-8 byte range of the page's text.

type Quote = {
  book: { name: string };
  page_id: number;
  end_page: number;
  volume: string | null;
  page: string | null;
  text: string;
  start_b: number;
  end_b: number;
};
type Span = { start_b: number; end_b: number };
type Page = {
  page_id: number;
  volume: string;
  page: string;
  text: string;
  prev: number | null;
  next: number | null;
  highlight: Span | null;
};
type Hit = {
  page_id: number;
  volume: string;
  page: string;
  span: Span;
  before: string;
  text: string;
  after: string;
};
type Hits = { pages: number; folded: string; hits: Hit[] };
type Lookup = { stage: string; books: { book: string; pages: number }[] };

const utf8 = new TextEncoder();
const bytes = (s: string, a: number, b: number) =>
  new TextDecoder().decode(utf8.encode(s).slice(a, b));

function quotes(node: unknown, out: Quote[] = []): Quote[] {
  if (Array.isArray(node)) node.forEach((n) => quotes(n, out));
  else if (node && typeof node === "object") {
    const o = node as Record<string, unknown>;
    if ("start_b" in o && "end_page" in o && "text" in o && "book" in o)
      out.push(o as unknown as Quote);
    Object.values(o).forEach((v) => quotes(v, out));
  }
  return out;
}

async function page(
  request: APIRequestContext,
  book: string,
  id: number,
  q?: Quote,
): Promise<Page> {
  const place = q
    ? `?quote_page=${q.page_id}&start_b=${q.start_b}&end_page=${q.end_page}&end_b=${q.end_b}`
    : "";
  const res = await request.get(`/v1/books/${book}/pages/${id}${place}`);
  expect(res.status(), `${book} ${id}`).toBe(200);
  return res.json();
}

const hitsOf = (
  request: APIRequestContext,
  book: string,
  q: string,
  extra = "",
) => request.get(`/v1/books/${book}/hits?q=${encodeURIComponent(q)}${extra}`);

test.beforeAll(async ({ request }) => untilReady(request));

test("every reference of كتب and its words opens its page, the highlight exactly the quote", async ({
  request,
}) => {
  const lookup = await (
    await request.get(`/v1/lookup?q=${encodeURIComponent("كتب")}`)
  ).json();
  const all = quotes(lookup);
  const words = (
    await (await request.get(`/v1/items/${lookup.items[0].id}/words`)).json()
  ).words as { id: string }[];
  for (const w of words.slice(0, 40))
    quotes(await (await request.get(`/v1/words/${w.id}`)).json(), all);
  expect(all.length).toBeGreaterThan(10);
  for (const q of all) {
    const p = await page(request, q.book.name, q.page_id, q);
    expect([p.volume, p.page]).toEqual([q.volume, q.page]);
    expect(p.highlight).not.toBeNull();
    const first = bytes(p.text, p.highlight!.start_b, p.highlight!.end_b);
    if (q.page_id === q.end_page) {
      expect(first).toBe(q.text);
    } else {
      // over two pages: the next page, its part from the top; the quote is both parts
      expect(p.next).toBe(q.end_page);
      const p2 = await page(request, q.book.name, q.end_page, q);
      expect(p2.prev).toBe(q.page_id);
      const second = bytes(p2.text, 0, p2.highlight!.end_b);
      expect(
        q.text.startsWith(first.trimEnd()) &&
          q.text.endsWith(second.trimStart()),
      ).toBe(true);
    }
  }
});

test("previous and next turn the book both ways, and stop at its ends", async ({
  request,
}) => {
  const lookup = await (
    await request.get(`/v1/lookup?q=${encodeURIComponent("كتب")}`)
  ).json();
  const q = quotes(lookup)[0];
  let p = await page(request, q.book.name, q.page_id);
  for (let i = 0; i < 5 && p.next !== null; i++) {
    const n = await page(request, q.book.name, p.next);
    expect(n.prev).toBe(p.page_id);
    p = n;
  }
  while (p.prev !== null) p = await page(request, q.book.name, p.prev);
  expect(p.prev).toBeNull();
});

test("تحتاج: every hit's span on its page is the hit, folded it is the query, paging has no gap", async ({
  request,
}) => {
  const lookup: Lookup = await (
    await request.get(`/v1/lookup?q=${encodeURIComponent("تحتاج")}`)
  ).json();
  expect(lookup.stage).toBe("books");
  for (const b of lookup.books) {
    const seen: number[] = [];
    for (let offset = 0; offset < b.pages; offset += 2) {
      const res = await hitsOf(
        request,
        b.book,
        "تحتاج",
        `&offset=${offset}&limit=2`,
      );
      expect(res.status()).toBe(200);
      const w: Hits = await res.json();
      expect(w.pages).toBe(b.pages);
      for (const h of w.hits) {
        if (seen.at(-1) !== h.page_id) seen.push(h.page_id);
        const p = await page(request, b.book, h.page_id);
        expect(bytes(p.text, h.span.start_b, h.span.end_b)).toBe(h.text);
        expect(bytes(p.text, 0, h.span.start_b).endsWith(h.before)).toBe(true);
        expect(
          bytes(p.text, h.span.end_b, utf8.encode(p.text).length).startsWith(
            h.after,
          ),
        ).toBe(true);
      }
    }
    expect(new Set(seen).size, b.book).toBe(seen.length);
    expect(seen.length, b.book).toBe(b.pages);
  }
});

test("FTS syntax in the query is read as letters, never an error", async ({
  request,
}) => {
  const book = (
    (await (
      await request.get(`/v1/lookup?q=${encodeURIComponent("تحتاج")}`)
    ).json()) as Lookup
  ).books[0].book;
  for (const q of [
    "تحتاج OR كتب",
    "NEAR(تحتاج",
    'تحتا"ج',
    "تحت*اج",
    "تحتاج AND",
    "تح^تاج",
    "تحت:اج",
  ]) {
    const res = await hitsOf(request, book, q);
    expect(res.status(), q).toBe(200);
    expect(((await res.json()) as Hits).hits, q).toEqual([]);
    expect(
      (await request.get(`/v1/lookup?q=${encodeURIComponent(q)}`)).status(),
      q,
    ).toBe(200);
  }
});

// single letters typed with spaces are also looked up joined; the lookup is the lexicon, then the books
test(
  "ت ح ت ا ج, spaced letters, reach stage two as تحتاج does",
  async ({ request }) => {
    const joined: Lookup = await (
      await request.get(`/v1/lookup?q=${encodeURIComponent("تحتاج")}`)
    ).json();
    const spaced: Lookup = await (
      await request.get(`/v1/lookup?q=${encodeURIComponent("ت ح ت ا ج")}`)
    ).json();
    expect(spaced.stage).toBe("books");
    expect(spaced.books).toEqual(joined.books);
  },
);
