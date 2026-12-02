import { expect, test, type APIRequestContext, type TestInfo } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// Translations, export and import through the loopback server. Both projects share the one user.db of the test
// server: each test writes in a language (or a query) of its own project and repeat, so no run sees another's.

test.beforeAll(async ({ request }) => untilReady(request));

/** A language code no other test, project or repeat uses. */
const own = (info: TestInfo, what: string) => `qa-${info.project.name}-${what}-${info.repeatEachIndex}`;

/** The UUID of the word كِتاب under كتب. */
async function kitab(request: APIRequestContext): Promise<string> {
  const { words } = await (await request.get(`/v1/items/${KTB}/words`)).json();
  const w = words.find((w: { form: string }) => w.form.normalize("NFC") === "كِتاب".normalize("NFC"));
  expect(w, "كِتاب under كتب").toBeTruthy();
  return w.id;
}

test("book twice is refused, also as Book or ' book '; writing is accepted", async ({ request }, info) => {
  const target = await kitab(request);
  const lang = own(info, "f2");
  const add = (text: string) => request.post("/v1/translations", { data: { target, lang, text } });
  expect((await add("book")).status()).toBe(201);
  for (const again of ["book", "Book", " book "]) {
    const res = await add(again);
    expect(res.status(), again).toBe(409);
    expect((await res.json()).error).toBe("conflict");
  }
  expect((await add("writing")).status()).toBe(201);
  const listed = await (await request.get(`/v1/translations?target=${target}&lang=${lang}`)).json();
  expect(listed.map((t: { text: string }) => t.text)).toEqual(["book", "writing"]);
});

// the invisible format characters a web page or a PDF leaves in pasted text (RLM, ZWJ: the ones the search
// drops) are ignored, so "book" pasted with one is the same "book".
test("book pasted with an invisible mark (RLM, ZWJ) is the same book", async ({ request }, info) => {
  const target = await kitab(request);
  const lang = own(info, "f2i");
  const add = (text: string) => request.post("/v1/translations", { data: { target, lang, text } });
  expect((await add("book")).status()).toBe(201);
  for (const again of ["book\u200f", "\u200fbook", "book\u200d"]) {
    expect((await add(again)).status(), JSON.stringify(again)).toBe(409);
  }
});

// an imported history entry's `at` must be a time as user.db writes it (ISO 8601, UTC), else the file is
// refused whole (POST /v1/import): unchecked, "not a time" would sort above every later lookup.
test("an imported history entry whose time is not a time is refused", async ({ request }, info) => {
  const file = { format: "sibawayh-user-data", version: 1, history: [{ query: own(info, "j1"), at: "not a time" }] };
  expect((await request.post("/v1/import?history=true", { data: file })).status()).toBe(400);
});
