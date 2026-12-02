import { expect, test, type APIRequestContext, type TestInfo } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// The preferred translation language, and a page's bookmark named by its place, through the loopback server. Serial:
// the preferred translation language is one setting of the server's one user.db, which every screen reads; each
// test leaves it as it found it.

test.beforeAll(async ({ request }) => untilReady(request));

/** A language code no other test, project or repeat uses. */
const own = (info: TestInfo, what: string) => `qa-${info.project.name}-${what}-${info.repeatEachIndex}`;

const translated = (request: APIRequestContext, ids: string[]) =>
  request.post("/v1/translations/translated", { data: { ids } });

const preferred = async (request: APIRequestContext, lang: string | number) =>
  request.post("/v1/settings", { data: { interface: { translation_language: lang } } });

test("the nodes translated in the preferred language, none while none is set; the lexicon's answer unchanged", async ({
  request,
}, info) => {
  const before = (await (await request.get("/v1/settings")).json()).interface;
  const lang = own(info, "f4");
  const { words } = await (await request.get(`/v1/items/${KTB}/words`)).json();
  const word: string = words[0].id;
  const shown = [KTB, word, "00000000-0000-0000-0000-000000000000"];
  const item = async () => (await request.get(`/v1/items/${KTB}`)).body();
  const itemBefore = await item();
  try {
    expect((await preferred(request, "")).status()).toBe(200);
    expect(await (await translated(request, shown)).json()).toEqual({ lang: "", translated: [] });

    const add = await request.post("/v1/translations", { data: { target: word, lang, text: "f4" } });
    expect(add.status()).toBe(201);
    expect(await (await translated(request, shown)).json(), "still none set").toEqual({ lang: "", translated: [] });

    const set = await preferred(request, ` ${lang.toUpperCase()} `);
    expect(set.status()).toBe(200);
    expect((await set.json()).interface.translation_language, "kept in lower case").toBe(lang);
    const res = await translated(request, shown);
    expect(res.status()).toBe(200);
    expect(await res.json()).toEqual({ lang, translated: [word] });

    // a refused change saves nothing of it (the theme with it included)
    const refused = await request.post("/v1/settings", {
      data: { interface: { theme: before.theme === "dark" ? "light" : "dark", translation_language: "e n" } },
    });
    expect(refused.status()).toBe(400);
    const now = (await (await request.get("/v1/settings")).json()).interface;
    expect([now.theme, now.translation_language]).toEqual([before.theme, lang]);

    // in the settings' export
    const exported = await (await request.get("/v1/export?settings=true")).json();
    expect(exported.settings.interface.translation_language).toBe(lang);

    for (const bad of [{ ids: ["x"] }, {}, [KTB], { ids: [KTB], lang }]) {
      expect((await request.post("/v1/translations/translated", { data: bad })).status(), JSON.stringify(bad)).toBe(
        400,
      );
    }
    const plain = await request.post("/v1/translations/translated", {
      headers: { "Content-Type": "text/plain" },
      data: JSON.stringify({ ids: shown }),
    });
    expect(plain.status()).toBe(415);

    expect(Buffer.compare(await item(), itemBefore), "the item's answer does not depend on user.db (5)").toBe(0);
    await request.post("/v1/translations/delete", { data: { target: word, lang, text: "f4" } });
  } finally {
    expect((await preferred(request, before.translation_language)).status()).toBe(200);
  }
});

test("a page's bookmark is named by its book, volume and page", async ({ request }) => {
  const mark = { kind: "page", book: "lisan", page: 1444746 };
  const place = {
    book: { name: "lisan", title: "لسان العرب", author: "ابن منظور" },
    volume: "15",
    page: "463",
  };
  const add = await request.post("/v1/bookmarks", { data: mark });
  const mine = add.status() === 201;
  expect([201, 409], "added, or there already").toContain(add.status());
  if (mine) expect(await add.json()).toMatchObject({ mark, label: null, place, found: true });
  try {
    const listed = await (await request.get("/v1/bookmarks")).json();
    const b = listed.find((b: { mark: typeof mark }) => b.mark.kind === "page" && b.mark.page === mark.page);
    expect(b).toMatchObject({ mark, label: null, place, found: true });
    expect(b.place.book.title.normalize("NFC")).toBe(place.book.title.normalize("NFC"));
    const items = listed.filter((b: { mark: { kind: string } }) => b.mark.kind !== "page");
    for (const i of items) expect(i.place, "no place for an item or a word").toBeNull();
  } finally {
    if (mine) {
      const gone = await request.post("/v1/bookmarks/delete", { data: mark });
      expect(await gone.json()).toMatchObject({ mark, place });
    }
  }
});

// a page can be bookmarked; a page of a book the lexicon does not cite (the library's 11
// with `lexicon: false`: الزجاج, الخطابي's and الحربي's غريب الحديث…) is bookmarked and named by its place as
// one of the lexicon's 27 is (it was refused as "nothing to bookmark", its book looked up among lexicon.db's only)
test(
  "a page of a book the lexicon does not cite (zajjaj-maani) can be bookmarked, named by its place",
  async ({ request }) => {
    const mark = { kind: "page", book: "zajjaj-maani", page: 842178 };
    expect((await request.get(`/v1/books/${mark.book}/pages/${mark.page}`)).status(), "the page is served").toBe(200);
    const add = await request.post("/v1/bookmarks", { data: mark });
    try {
      expect([201, 409], "added, or there already").toContain(add.status());
      const listed = await (await request.get("/v1/bookmarks")).json();
      const b = listed.find((b: { mark: typeof mark }) => b.mark.kind === "page" && b.mark.page === mark.page);
      expect(b).toMatchObject({ mark, found: true, place: { volume: "1", page: "381" } });
    } finally {
      await request.post("/v1/bookmarks/delete", { data: mark });
    }
  },
);
