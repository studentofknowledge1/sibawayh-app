import { readFile } from "node:fs/promises";
import { expect, test, type APIRequestContext, type Page, type TestInfo } from "@playwright/test";
import { KTB } from "./ready";
import { arabicDigits, fromMenu, ar, everyRow, item, openRoot, reach, search, start, ticked, turnTo } from "./ui";

// The translations and the user's data on screen. Every project shares the test server's one
// user.db: each test writes in a language, a word or a query of its own project and repeat, or takes away first the
// bookmarks it makes (so --repeat-each runs them again).

test.beforeEach(async ({ page }) => start(page));

/** A language code no other test, project or repeat uses. */
const own = (info: TestInfo, what: string) => `ui-${info.project.name}-${what}-${info.repeatEachIndex}`;

/** The start of a query no other test, project or repeat looks up (a lookup that finds nothing is a lookup too). */
const query = (info: TestInfo) =>
  (info.project.name.startsWith("webkit") ? "ذذذ" : "ثثث") + "ابتجحدرسشصطعفقلمنهوي"[info.repeatEachIndex];

type Listed = { mark: Record<string, unknown>; label?: string | null };
/** Takes away the bookmarks a test is about to make (left by an earlier repeat, or a failed run). */
async function unmark(request: APIRequestContext, which: (b: Listed) => boolean): Promise<void> {
  for (const b of ((await (await request.get("/v1/bookmarks")).json()) as Listed[]).filter(which)) {
    expect((await request.post("/v1/bookmarks/delete", { data: b.mark })).ok()).toBe(true);
  }
}

const side = (page: Page, name: string | RegExp) => page.getByRole("complementary", { name });

test("every item and word has a «+»; it opens the side panel with the node's translations and a field to add one, kept after a restart", async ({
  page,
}, info) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  // the root, the orb, and its 412 words, the arc turned over them all (it draws the words on it)
  await expect(tree.locator(".orb").getByRole("button", { name: "ترجمات «كتب»" })).toBeVisible();
  const plus = await everyRow(tree, (r) => r.querySelector("button.act")?.getAttribute("aria-label") ?? "");
  expect(plus.filter((l) => l.startsWith("ترجمات الكلمة «"))).toHaveLength(412);
  await page.evaluate(() => window.scrollTo({ top: 0 }));

  await tree.getByRole("button", { name: "ترجمات «كتب»" }).first().click();
  const panel = side(page, "ترجمات «كتب»");
  await expect(panel).toBeVisible();
  const lang = own(info, "f1");
  await panel.getByLabel("رمز اللغة").fill(lang);
  await panel.getByLabel("الترجمة", { exact: true }).fill("to write");
  await panel.getByRole("button", { name: "أضف" }).click();
  await expect(panel.getByRole("listitem").filter({ hasText: lang })).toHaveText(`${lang} to write`);

  // a restart: the translation is read again from user.db
  await start(page);
  await search(page, "كتب");
  await item(page, "كتب").getByRole("button", { name: "ترجمات «كتب»" }).click();
  await expect(side(page, "ترجمات «كتب»").getByRole("listitem").filter({ hasText: lang })).toHaveText(
    `${lang} to write`,
  );
});

test("a duplicate is refused with a clear message, also as «Book» or « book »; «writing» is added", async ({
  page,
}, info) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "كِتاب", tree.getByRole("button", { name: "ترجمات الكلمة «كِتاب»" }))).first().click();
  const panel = side(page, "ترجمات «كِتاب»");
  const lang = own(info, "f2");
  const add = async (text: string) => {
    await panel.getByLabel("رمز اللغة").fill(lang);
    await panel.getByLabel("الترجمة", { exact: true }).fill(text);
    await panel.getByRole("button", { name: "أضف" }).click();
  };
  await add("book");
  await expect(panel.getByRole("listitem").filter({ hasText: lang })).toHaveCount(1);
  for (const again of ["Book", " book "]) {
    await add(again);
    await expect(panel.getByRole("alert")).toHaveText("هذه الترجمة موجودة بهذه اللغة من قبل؛ لم تُضف.");
  }
  await add("writing");
  await expect(panel.getByRole("alert")).toHaveCount(0);
  await expect(panel.getByRole("listitem").filter({ hasText: lang })).toHaveText([`${lang} book`, `${lang} writing`]);
});

test("a translation whose UUID the lexicon no longer has is listed, named, and kept; one still found opens its node", async ({
  page,
  request,
}, info) => {
  const lang = own(info, "f3");
  const gone = { target: "00000000-0000-5000-8000-0000000000f3", kind: "word", label: "كلمة قديمة", lang, text: "old" };
  const kept = { target: KTB, kind: "item", label: "كتب", lang, text: "write" };
  const file = { format: "sibawayh-user-data", version: 1, translations: [gone, kept] };
  expect((await request.post(`/v1/import?translations=${lang}`, { data: file })).ok()).toBe(true);

  await fromMenu(page, "الترجمات");
  const panel = side(page, "الترجمات");
  const old = panel.getByRole("listitem").filter({ hasText: lang }).filter({ hasText: "كلمة قديمة" });
  await expect(old).toContainText("(لم تعد في هذا المعجم)");
  await expect(old.getByRole("button")).toHaveCount(0);
  await panel.getByRole("listitem").filter({ hasText: lang }).getByRole("button", { name: "كتب" }).click();
  await expect(item(page, "كتب")).toBeVisible();
  await expect(page.getByRole("searchbox")).toHaveValue("كتب");
});

test("the history lists the lookups, the latest first; picking one looks it up again", async ({
  page,
  request,
}, info) => {
  const [first, second] = [`${query(info)}ا`, `${query(info)}ب`];
  for (const q of [first, second]) {
    await search(page, q);
    await expect(page.getByText(`لا توجد «${q}»`)).toBeVisible();
  }
  await fromMenu(page, "السجل");
  const panel = side(page, "السجل");
  // as the API lists them, the latest first (other tests' lookups may come between)
  await expect(panel.getByRole("button", { name: second, exact: true })).toBeVisible();
  const listed = await panel.getByRole("listitem").allTextContents();
  expect(listed.indexOf(second)).toBeGreaterThanOrEqual(0);
  expect(listed.indexOf(second)).toBeLessThan(listed.indexOf(first));
  await panel.getByRole("button", { name: first, exact: true }).click();
  await expect(page.getByText(`لا توجد «${first}»`)).toBeVisible();
  await expect(page.getByRole("searchbox")).toHaveValue(first);
});

test("an item, a word and a page are bookmarked, open from the bookmarks, and are removed; a page is named by its book, volume and page", async ({
  page,
  request,
}, info) => {
  const root = info.project.name.startsWith("webkit") ? "ورد" : "فتح";
  await unmark(request, (b) => b.label === root);
  await search(page, root);
  const card = item(page, root);
  // the item
  // its star fills when bookmarked, and a second press removes the bookmark
  const star = card.getByRole("button", { name: `ضع علامة على «${root}»` });
  await expect(star).toHaveAttribute("aria-pressed", "false");
  await star.click();
  await expect(page.getByRole("status")).toHaveText("وُضعت العلامة.");
  await expect(star).toHaveAttribute("aria-pressed", "true");
  await expect(star).toHaveText("★");
  await star.click();
  await expect(page.getByRole("status")).toHaveText("أُزيلت العلامة.");
  await expect(star).toHaveAttribute("aria-pressed", "false");
  await expect(star).toHaveText("☆");
  await star.click();
  await expect(star).toHaveAttribute("aria-pressed", "true");
  // a word
  const tree = await openRoot(card);
  // the root's first word that opens and was not searched (a searched one can be named as the root is: ورد), the
  // arc turned to it
  const enabled = await everyRow(tree, (r) =>
    r.querySelector("button.word:enabled:not(:has(.searched))") ? Number(r.dataset.index) : -1,
  );
  await turnTo(tree, enabled.find((i) => i >= 0)!);
  const word = tree.locator(".row", { has: page.locator("button.word:enabled:not(:has(.searched))") }).first();
  const form = (await word.locator("button.word .ar").textContent())!.replaceAll("\u034F", "");
  await unmark(request, (b) => b.label === form);
  await word.getByRole("button", { name: `ضع علامة على الكلمة «${form}»` }).click();
  await expect(page.getByRole("status")).toHaveText("وُضعت العلامة.");
  // a page
  const shown = page.waitForResponse((r) => /\/v1\/books\/[^/]+\/pages\/\d+/.test(r.url()));
  await card.locator("button.ref").first().click();
  const { book, page_id, volume, page: printed } = await (await shown).json();
  // named by its book, volume and page, in Arabic digits
  const named = `${book.title}، ${arabicDigits(volume ? `${volume}/${printed}` : `ص ${printed}`)}`;
  await unmark(request, (b) => b.mark.kind === "page" && b.mark.book === book.name && b.mark.page === page_id);
  await page.getByRole("button", { name: "ضع علامة على هذه الصفحة" }).click();
  await expect(page.getByRole("status")).toHaveText("وُضعت العلامة.");
  const title = (await page.getByRole("tab", { selected: true }).locator("bdi").first().textContent())!;

  await search(page, "بصم");
  await fromMenu(page, "العلامات");
  const panel = side(page, "العلامات");
  // the item opens
  await panel.getByRole("button", { name: root, exact: true }).click();
  await expect(item(page, root)).toBeVisible();
  // the word opens in its item's tree
  await panel.getByRole("button", { name: form, exact: true }).click();
  await expect(item(page, root).locator('button.word[aria-expanded="true"] .ar')).toHaveText(ar(form));
  // the page, named by its book, volume and page, opens in its tab, named by its book: the one open on it already,
  // else a new one
  const pageMark = panel.getByRole("listitem").filter({ has: page.getByRole("button", { name: named, exact: true }) });
  const tabs = await page.getByRole("tab").count();
  await pageMark.getByRole("button").first().click();
  await expect(page.getByRole("tab")).toHaveCount(tabs);
  await expect(page.getByRole("tab", { selected: true })).toContainText(title);
  await page.locator(".tab.on .close").click();
  await expect(page.getByRole("tab")).toHaveCount(tabs - 1);
  await pageMark.getByRole("button").first().click();
  await expect(page.getByRole("tab")).toHaveCount(tabs);
  await expect(page.getByRole("tab", { selected: true })).toContainText(title);
  await expect(page.getByRole("tab", { selected: true })).toContainText(book.title);

  for (const name of [root, form]) {
    await panel.getByRole("button", { name: `احذف علامة «${name}»` }).click();
    await expect(panel.getByRole("button", { name, exact: true })).toHaveCount(0);
  }
});

test("the export holds only the parts picked; importing it again adds nothing and says what it skipped", async ({
  page,
  request,
}, info) => {
  const lang = own(info, "j1");
  expect((await request.post("/v1/translations", { data: { target: KTB, lang, text: "to write" } })).status()).toBe(
    201,
  );
  await fromMenu(page, "بياناتي");
  const panel = side(page, "بياناتي");
  // the translations alone are ticked to export
  await ticked(panel, ["الترجمات"]);
  await panel.getByLabel("لغات الترجمات").fill(lang);
  const download = page.waitForEvent("download");
  await panel.getByRole("button", { name: "صدّر" }).click();
  const saved = await (await download).path();
  const file = JSON.parse(await readFile(saved, "utf8"));
  expect(Object.keys(file).sort()).toEqual(["format", "translations", "version"]);
  expect(file.translations).toEqual([{ target: KTB, kind: "item", label: "كتب", lang, text: "to write" }]);

  await panel.getByLabel("ملف بيانات").setInputFiles(saved);
  await ticked(panel, ["الترجمات"]);
  await panel.getByRole("button", { name: "استورد" }).click();
  await expect(panel.getByRole("status")).toHaveText("الترجمات: لم يُضف شيء، وتُرك ١ لوجوده");
});

test("a file chosen to import ticks the parts it holds, and no others; a file that is not JSON ticks none", async ({
  page,
}) => {
  await fromMenu(page, "بياناتي");
  const panel = side(page, "بياناتي");
  const choose = (body: string) =>
    panel.getByLabel("ملف بيانات").setInputFiles({ name: "data.json", mimeType: "application/json", buffer: Buffer.from(body) });
  await choose(JSON.stringify({ format: "sibawayh-user-data", version: 1, bookmarks: [], history: [] }));
  await ticked(panel, ["العلامات", "السجل"]);
  await expect(panel.getByRole("button", { name: "استورد" })).toBeEnabled();
  await choose("not json");
  await ticked(panel, []);
  await expect(panel.getByRole("alert")).toHaveText("خطأ: ليس الملف ملف بيانات (JSON)");
  await expect(panel.getByRole("button", { name: "استورد" })).toBeDisabled();
});

test("an open history or bookmarks panel shows a new lookup or bookmark at once; the notice goes with the next lookup or panel", async ({
  page,
  request,
}, info) => {
  const q = `${query(info)}ع`;
  await fromMenu(page, "السجل");
  await expect(side(page, "السجل").getByRole("button", { name: q, exact: true })).toHaveCount(0);
  await search(page, q);
  await expect(side(page, "السجل").getByRole("button", { name: q, exact: true })).toBeVisible();

  const root = info.project.name.startsWith("webkit") ? "روح" : "ريح";
  await unmark(request, (b) => b.label === root);
  await search(page, root);
  await fromMenu(page, "العلامات");
  const panel = side(page, "العلامات");
  await expect(panel.getByRole("button", { name: root, exact: true })).toHaveCount(0);
  await item(page, root)
    .getByRole("button", { name: `ضع علامة على «${root}»` })
    .click();
  await expect(page.getByRole("status")).toHaveText("وُضعت العلامة.");
  await expect(panel.getByRole("button", { name: root, exact: true })).toBeVisible();
  // the notice goes when a panel opens, and with the next lookup
  await fromMenu(page, "السجل");
  await expect(page.getByRole("status")).toHaveCount(0);
  await item(page, root)
    .getByRole("button", { name: `ضع علامة على «${root}»` })
    .click();
  await expect(page.getByRole("status")).toHaveText("أُزيلت العلامة.");
  await search(page, q);
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("a bookmark whose word or page the data no longer has is listed, said so, and does not open", async ({
  page,
  request,
}, info) => {
  const at = "2026-11-24T00:00:00.000Z";
  const n = info.project.name.startsWith("webkit") ? 2 : 1;
  const file = {
    format: "sibawayh-user-data",
    version: 1,
    bookmarks: [
      { mark: { kind: "word", id: `00000000-0000-5000-8000-00000000b00${n}` }, label: `كلمة زالت ${n}`, at },
      { mark: { kind: "page", book: `gone${n}`, page: 7 }, at },
    ],
  };
  expect((await request.post("/v1/import?bookmarks=true", { data: file })).ok()).toBe(true);
  await fromMenu(page, "العلامات");
  const panel = side(page, "العلامات");
  const word = panel.getByRole("listitem").filter({ hasText: `كلمة زالت ${n}` });
  await expect(word).toContainText("(لم تعد في هذا المعجم)");
  await expect(word.getByRole("button")).toHaveText(["×"]);
  const pageMark = panel.getByRole("listitem").filter({ hasText: `gone${n}، الصفحة ٧` });
  await expect(pageMark).toContainText("(لم تعد في الكتب)");
  await expect(pageMark.getByRole("button")).toHaveText(["×"]);
});
