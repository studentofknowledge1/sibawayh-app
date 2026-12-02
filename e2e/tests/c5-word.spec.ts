import { expect, test, type APIRequestContext } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// GET /v1/words/{id}, a word by its UUID with every row of its key, each with its links,
// on the test db through the loopback server. Forms and texts are the db's, compared
// byte for byte.

type Target = { kind: "word" | "item"; id: string } | null;
type Link = {
  kind: string;
  head: string;
  target: Target;
  references: { text: string; quote: { book: { name: string } } }[];
};
type Row = {
  form: string;
  misprint: boolean;
  correct: string | null;
  meanings: { head: string }[];
  links: Link[];
};
type Word = {
  id: string;
  item: { id: string; kind: string; display: string };
  rows: Row[];
};
type Words = { words: { id: string; form: string }[] };

let ktb: Words["words"];
test.beforeAll(async ({ request }) => {
  await untilReady(request);
  ktb = ((await (await request.get(`/v1/items/${KTB}/words`)).json()) as Words).words;
});

async function word(request: APIRequestContext, id: string): Promise<Word> {
  const res = await request.get(`/v1/words/${id}`);
  expect(res.status(), id).toBe(200);
  return res.json();
}
/** The word of كتب with this form (the only row of its key). */
async function ktbWord(request: APIRequestContext, form: string): Promise<Row> {
  const w = ktb.find((x) => x.form === form);
  expect(w, form).toBeDefined();
  const got = await word(request, w!.id);
  expect(got.rows.map((r) => r.form)).toEqual([form]);
  return got.rows[0];
}
const shape = (links: Link[]) => links.map((l) => [l.kind, l.head, l.references.map((r) => r.quote.book.name)]);

test("اكْتَتَبَ has the synonyms أمْسَكَ (linked to nothing) and كَتَبَ (a word, which opens)", async ({ request }) => {
  const row = await ktbWord(request, "اكْتَتَبَ");
  expect(shape(row.links)).toEqual([
    ["synonym", "أمْسَكَ", ["takmila"]],
    ["synonym", "كَتَبَ", ["mukhtar"]],
  ]);
  expect(row.links[0].target).toBeNull();
  expect(row.links[1].target?.kind).toBe("word");
  const opened = await word(request, row.links[1].target!.id);
  expect([opened.item.display, opened.rows[0].form]).toEqual(["كتب", "كَتَبَ"]);
});

test("the row اكْتَتَبَه has اسْتَمْلَاهُ, which opens its word under ملو", async ({ request }) => {
  const row = await ktbWord(request, "اكْتَتَبَه");
  expect(row.links[0]).toMatchObject({
    kind: "synonym",
    head: "اسْتَمْلَاهُ",
    target: { kind: "word" },
  });
  expect(row.links[0].references.map((r) => r.text)).toEqual(["اسْتَمْلاه"]);
  const opened = await word(request, row.links[0].target!.id);
  expect([opened.item.display, opened.rows[0].form]).toEqual(["ملو", "اسْتَمْلَاهُ"]);
});

test("a synonym recorded by two books shows once with both references: اكْتَتَبَها → اسْتَكْتَبَها", async ({ request }) => {
  expect(shape((await ktbWord(request, "اكْتَتَبَها")).links)).toEqual([["synonym", "اسْتَكْتَبَها", ["lisan", "takmila"]]]);
});

test("الكاتبِ's plurals carry the tag; the item كتب opens; كِتابُ, with no link, has none", async ({ request }) => {
  const row = await ktbWord(request, "الكاتبِ");
  expect(shape(row.links)).toEqual([
    ["plural", "كُتَّابٌ", ["tahdhib"]],
    ["plural", "كَتَبَةٌ", ["tahdhib"]],
  ]);
  expect(row.links[0].target).toEqual({ kind: "item", id: KTB });
  expect((await request.get(`/v1/items/${KTB}`)).status()).toBe(200);
  expect((await ktbWord(request, "كِتابُ")).links).toEqual([]);
});

// two rows sharing a key are one UUID, both shown, each with its own links where the book
// put them: under أبو, أَبٌ (rows 4399 and 4633), the link «أَبَوِيّ» (Lisān) on the second row only
test("two rows of one UUID both come back, each with its own links: أَبٌ", async ({ request }) => {
  const abu = "c9b35eff-74c7-5b09-bd46-188c41af01d0";
  const ab = ((await (await request.get(`/v1/items/${abu}/words`)).json()) as Words).words.filter(
    (w) => w.form === "أَبٌ",
  );
  expect(ab).toHaveLength(2);
  expect(ab[0].id).toBe(ab[1].id);
  const w = await word(request, ab[0].id);
  expect(w.rows.map((r) => r.form)).toEqual(["أَبٌ", "أَبٌ"]);
  expect(w.rows[0].links).toEqual([]);
  expect(shape(w.rows[1].links)).toEqual([["other", "أَبَوِيّ", ["lisan"]]]);
});

test("the word's bytes are the same twice; an unknown UUID is 404, an item's UUID is 404, not a UUID is 400", async ({
  request,
}) => {
  const id = ktb.find((x) => x.form === "اكْتَتَبَ")!.id;
  expect(await (await request.get(`/v1/words/${id}`)).body()).toEqual(
    await (await request.get(`/v1/words/${id}`)).body(),
  );
  expect((await request.get("/v1/words/00000000-0000-5000-8000-000000000000")).status()).toBe(404);
  expect((await request.get(`/v1/words/${KTB}`)).status()).toBe(404);
  expect((await request.get("/v1/words/667078")).status()).toBe(400);
});

// a noun's links are its own and its rows', one list in the lookup's item: أدف's الذَّكَرُ
// (three rows, one item) is one link with three references; a root's are its own (أبك: السِّمَن); كتب has none
test("a noun's links come with its lookup (أدف); a root's own (أبك); كتب none", async ({ request }) => {
  type Item = { kind: string; display: string; links: Link[] };
  const item = async (q: string, kind: string) =>
    ((await (await request.get("/v1/lookup", { params: { q } })).json()).items as Item[]).find(
      (i) => i.kind === kind && i.display === q,
    )!;
  const noun = await item("أدف", "noun");
  expect(noun.links.map((l) => [l.head, l.references.length, l.target !== null])).toEqual([
    ["الأذُنُ", 1, false],
    ["الذَّكَرُ", 3, true],
    ["الذكر", 1, true],
    ["الذَّكر", 1, true],
  ]);
  expect((await item("أبك", "root")).links.map((l) => l.head)).toEqual(["السِّمَن"]);
  expect((await item("كتب", "root")).links).toEqual([]);
});

// a link to a word the db flags as a misprint carries the flag and the correction: الأثاث → «آثه» (آثّة)
test("a link to a misprinted word carries its flag and correction: الأثاث → آثه", async ({ request }) => {
  type Item = { matched_words: { id: string; form: string }[] };
  const items: Item[] = (await (await request.get("/v1/lookup", { params: { q: "الأثاث" } })).json()).items;
  const id = items.flatMap((i) => i.matched_words).find((w) => w.form === "الأثاث")!.id;
  const links = (await word(request, id)).rows.flatMap((r) => r.links) as (Link & { misprint: boolean; correct: string | null })[];
  expect(links.find((l) => l.head === "آثه")).toMatchObject({ kind: "plural", misprint: true, correct: "آثّة" });
});
