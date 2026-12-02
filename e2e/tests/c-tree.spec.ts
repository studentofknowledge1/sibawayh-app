import { expect, test, type APIRequestContext } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// GET /v1/items/{id}/words, opening a root, and a word's meanings in the lookup,
// on the test db through the loopback server. Forms are compared byte for byte: they are the
// db's. A test marked `test.fail` proves a bug still open, and loses its marker when it is fixed.

type Words = { item: string; words: { id: string; form: string; meanings: number }[] };
type Lookup = {
  stage: string;
  items: { kind: string; display: string; matched_words: Record<string, unknown>[] }[];
};

async function lookup(request: APIRequestContext, q: string): Promise<Lookup> {
  const res = await request.get("/v1/lookup", { params: { q } });
  expect(res.status(), q).toBe(200);
  return res.json();
}

test.beforeAll(async ({ request }) => untilReady(request));

test("opening كتب is one call: its 412 words with their counts and UUIDs, 273 greyed", async ({ request }) => {
  const res = await request.get(`/v1/items/${KTB}/words`);
  expect(res.status()).toBe(200);
  const body: Words = await res.json();
  expect(body.item).toBe(KTB);
  expect(body.words).toHaveLength(412);
  expect(body.words.filter((w) => w.meanings === 0)).toHaveLength(273);
  for (const w of body.words) {
    expect(Object.keys(w).sort()).toEqual(["attestations", "correct", "form", "id", "links", "meanings", "misprint", "row"]);
    expect(w.id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-5[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  }
  // the same call twice gives the same bytes
  expect(await (await request.get(`/v1/items/${KTB}/words`)).body()).toEqual(await res.body());
});

test("every row of كتب is a word as written: كتاب twice, كِتاب، كتابٌ، كِتابُ، الكتاب، كتب، كتبه، كتبها once", async ({
  request,
}) => {
  const { words }: Words = await (await request.get(`/v1/items/${KTB}/words`)).json();
  const count = (form: string) => words.filter((w) => w.form === form).length;
  for (const [form, n] of [
    ["كتاب", 2],
    ["كِتاب", 1],
    ["كتابٌ", 1],
    ["كِتابُ", 1],
    ["الكتاب", 1],
    ["كتب", 1],
    ["كتبه", 1],
    ["كتبها", 1],
  ] as const) {
    expect(count(form), form).toBe(n);
  }
});

test("a noun has no words; an unknown UUID is 404; not a UUID is 400", async ({ request }) => {
  const noun = (await lookup(request, "بصم")).items.find((i) => i.kind === "noun") as unknown as { id: string };
  expect((await (await request.get(`/v1/items/${noun.id}/words`)).json()).words).toEqual([]);
  expect((await request.get("/v1/items/00000000-0000-5000-8000-000000000000/words")).status()).toBe(404);
  expect((await request.get("/v1/items/9431/words")).status()).toBe(400);
});

// a row the db flags as a misprint shows the flag and the db's correction beside its form as written;
// under كتب, row 1763 والكبة (misprint: 1, correct: والكتبة).
test("a misprint row shows its flag and the db's correction beside its form", async ({ request }) => {
  const { words }: Words = await (await request.get(`/v1/items/${KTB}/words`)).json();
  const w = words.find((x) => x.form === "والكبة") as Record<string, unknown> | undefined;
  expect(w, "the row والكبة").toBeDefined();
  expect(w).toMatchObject({ misprint: true, correct: "والكتبة" });
});

// Persian ک/ی typed for ك/ي are cleaned to them, and single letters typed spaced (ك ت ب) are also
// looked up joined.
test("Persian ک typed for ك finds the root كتب; ی typed for ي finds ريح", async ({ request }) => {
  for (const [q, root] of [
    ["کتب", "كتب"],
    ["ریح", "ريح"],
  ]) {
    const r = await lookup(request, q);
    expect(r.stage, q).toBe("lexicon");
    expect(r.items.some((i) => i.kind === "root" && i.display === root), q).toBe(true);
  }
});

test("a used root typed as spaced letters (ك ت ب) finds the root كتب", async ({ request }) => {
  const r = await lookup(request, "ك ت ب");
  expect([r.stage, r.items[0]?.display]).toEqual(["lexicon", "كتب"]);
});

// a word's meanings, as the lookup returns them for the rows its query matched
type Branch = { head: string; weight: number; references: { quote: { book: { name: string }; text: string } }[] };
type Matched = { id: string; form: string; meanings: Branch[] };

async function rowsOf(request: APIRequestContext, form: string): Promise<Matched[]> {
  const ktb = (await lookup(request, form)).items.find((i) => i.kind === "root" && i.display === "كتب");
  expect(ktb, form).toBeDefined();
  return (ktb!.matched_words as unknown as Matched[]).filter((w) => w.form === form);
}
const heads = (ws: Matched[]) => ws.flatMap((w) => w.meanings.map((b) => b.head));

test("each word holds only its own row's meanings: كِتابُ، كتابٌ، and «هو القرآن العزيز» under الكتاب only", async ({
  request,
}) => {
  expect(heads(await rowsOf(request, "كِتابُ")).sort()).toEqual(
    ["فَرْضُ اللَّهِ عَلَى لسانِ نَبِيَّهُ", "فَرْضُ الله على لِسانِ نَبيّهِ"].sort(),
  );
  expect(heads(await rowsOf(request, "كتابٌ"))).toEqual(["ما قدره من الحكم"]);
  expect(heads(await rowsOf(request, "الكتاب"))).toContain("هو القرآن العزيز");
  for (const form of ["كتاب", "كِتاب"]) {
    const ws = await rowsOf(request, form);
    expect(ws.length, form).toBeGreaterThan(0);
    expect(heads(ws), form).not.toContain("هو القرآن العزيز");
  }
});

test("الكتاب: nine meanings, eight exact texts; «معروف» leads, weight 2 with both references (sihah, tajdid)", async ({
  request,
}) => {
  const [w] = (await rowsOf(request, "الكتاب")).filter((x) => x.meanings.some((b) => b.head === "معروف"));
  expect(w.meanings).toHaveLength(8);
  expect(w.meanings.flatMap((b) => b.references)).toHaveLength(9);
  expect(w.meanings[0].head).toBe("معروف");
  expect(w.meanings[0].weight).toBe(2);
  expect(w.meanings[0].references.map((r) => r.quote.book.name)).toEqual(["sihah", "tajdid"]);
  for (const b of w.meanings) {
    expect(b.references.every((r) => r.quote.text === b.head), b.head).toBe(true);
  }
  expect(w.meanings.slice(1).every((b) => b.weight === 1)).toBe(true);
});

test("two texts differing only by marks are two branches: كِتابُ's two «فرض الله…», weight 1 each", async ({
  request,
}) => {
  const [w] = await rowsOf(request, "كِتابُ");
  expect(w.meanings).toHaveLength(2);
  expect(w.meanings.map((b) => b.weight)).toEqual([1, 1]);
});
