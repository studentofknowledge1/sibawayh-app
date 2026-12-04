import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";
import { KTB } from "./ready";
import type { Item, Word } from "../../src/lib/api";
import { ordered, searched } from "../../src/lib/tree";
import { ar, arabic, everyRow, item, openRoot, reach, search, start, turnTo, wordNamed } from "./ui";

test.beforeEach(async ({ page }) => start(page));

const json = async <T>(request: APIRequestContext, path: string): Promise<T> => (await request.get(path)).json();

test("clicking the root opens its 412 words, the searched first, then the most meanings, each with its count; the 273 with none greyed, all still opening (each has attestations)", async ({
  page,
  request,
}) => {
  const api = await json<{ words: Word[] }>(request, `/v1/items/${KTB}/words`);
  const found = await json<{ items: Item[] }>(request, "/v1/lookup?q=كتب");
  // greyed: no meaning (273); shut: no meaning, no attestation and no link: none under كتب
  const shut = api.words.filter((w) => w.meanings === 0 && w.links === 0 && w.attestations === 0).length;
  expect(shut).toBe(0);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await expect(tree.locator(".root")).toHaveAttribute("aria-expanded", "true");
  // every row, scrolled to (the tree draws the rows in the window)
  const words = (
    await everyRow(tree, (r) => {
      const b = r.querySelector<HTMLButtonElement>("button.word");
      return (
        b && {
          form: b.querySelector(".ar")!.textContent!.replaceAll("\u034F", ""),
          count: b.querySelector(".count")!.textContent,
          grey: b.classList.contains("grey"),
          disabled: b.disabled,
        }
      );
    })
  ).filter((w) => w !== null);
  expect(words).toHaveLength(412);
  // the searched words first, then the others, each group with the most meanings first (the app's own order)
  const shown = ordered(api.words, searched(found.items.find((i) => i.id === KTB)!));
  expect(words.map((w) => w.form)).toEqual(shown.map((w) => w.form));
  expect(words.map((w) => w.count)).toEqual(shown.map((w) => ar(arabic.count.meanings(w.meanings))));
  expect(words.filter((w) => w.grey)).toHaveLength(273);
  expect(words.filter((w) => w.disabled)).toHaveLength(shut);
  expect(words.filter((w) => w.grey && !w.disabled)).toHaveLength(273 - shut);
});

test("اكْتَتَبَه, with no meaning, is greyed but opens to the pages where the db finds it and its synonym اسْتَمْلَاهُ, which opens its word under ملو", async ({
  page,
}) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  const word = await reach(
    tree,
    "اكْتَتَبَه",
    tree.locator("button.word", { has: page.getByText("اكْتَتَبَه", { exact: true }) }),
  );
  await expect(word).toHaveClass(/grey/);
  await expect(word).toHaveAttribute("aria-expanded", "false");
  await word.click();
  // it grows into an orb beside the root's
  await expect(tree.locator(".orb button.word")).toHaveAttribute("aria-expanded", "true");
  // its attestations as references: one opens its page in the card, the form highlighted at the db's place (two
  // on that page: its own and its merged row's واكْتَتَبَه)
  await tree.getByRole("button", { name: /^مواضعها في الكتب/ }).click();
  await expect(tree.getByRole("button", { name: "لسان العرب ١/٦٩٨" })).toHaveCount(2);
  await tree.getByRole("button", { name: "لسان العرب ١/٦٩٨" }).first().click();
  const card = tree.locator(".page-card");
  await expect(card.getByRole("heading")).toContainText("١/٦٩٨");
  await expect(card.locator("mark")).toHaveText(ar("اكْتَتَبَه"));
  await page.keyboard.press("Escape");
  await expect(card).toHaveCount(0);
  const row = tree.locator(".row", { has: page.getByRole("button", { name: "اسْتَمْلَاهُ", exact: true }) });
  await expect(row.locator(".tag")).toHaveText("مرادف");
  await row.getByRole("button", { name: "افتحها" }).click();
  const target = item(page, "ملو");
  await expect(target).toBeVisible();
  // its root opened, the word shown in it (opened too, if it opens)
  await expect(target.locator(".root")).toHaveAttribute("aria-expanded", "true");
  await expect(target.locator("button.word", { has: page.getByText(ar("اسْتَمْلَاهُ"), { exact: true }) })).toBeInViewport();
  // with the item's heading
  await expect(target.getByRole("heading", { name: "ملو" })).toBeInViewport();
});

test("a misprint row shows its flag and correction; two rows sharing a UUID are two words, each with its meaning", async ({
  page,
}) => {
  await search(page, "كتب");
  const ktb = await openRoot(item(page, "كتب"));
  await expect((await reach(ktb, "والكبة", ktb.locator(".row", { hasText: "والكبة" }))).locator(".flag")).toHaveText(
    "تصحيف، صوابه: والكتبة",
  );

  await search(page, "أبو");
  const abu = await openRoot(item(page, "أبو"));
  // the twins يَأْبُوه are rows apart: each reached in turn (the arc draws the words on it)
  const twins = (await everyRow(abu, (r) => (r.querySelector(".ar")?.textContent?.replaceAll("\u034F", "") === "يَأْبُوه" ? r.dataset.index : "")))
    .filter((i) => i !== "")
    .map(Number);
  expect(twins).toHaveLength(2);
  const refs: string[] = [];
  for (const [i, head] of twins.map((i, k) => [i, ["يَغْذوه ويُربِّيه", "يَغْذوه ويُرَبِّيه"][k]] as const)) {
    await turnTo(abu, i);
    await abu.locator(`.arc [data-index="${i}"]`).getByRole("button", { name: "يَأْبُوه معنى واحد", exact: true }).click();
    // each twin holds its own row's meaning, matched by the API's `row`, never by order: its own text and reference
    await abu.getByRole("button", { name: new RegExp(`^${head}`) }).click();
    refs.push((await abu.locator(".arc button.ref").textContent())!);
    // back to the root's words by the root's orb, which stays in place
    await abu.locator(".orb .root").click();
  }
  expect(refs[0]).toMatch(/^تهذيب اللغة ١٥\/٤٣١$/);
  expect(refs[1]).toMatch(/^لسان العرب ١٤\/٨$/);
});

test("opening الكتاب: «معروف» leads, weight 2, its branch thicker; it opens to both references", async ({
  page,
}) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "الكتاب", tree.getByRole("button", { name: wordNamed("الكتاب") }))).first().click();
  const meanings = tree.locator("button.meaning");
  await expect(meanings.first()).toHaveText(/^معروف\s*مؤلفان$/);
  const widths = await tree
    .locator("svg path")
    .evaluateAll((ps) => ps.map((p) => Number(p.getAttribute("stroke-width"))));
  expect(Math.max(...widths)).toBeGreaterThan(Math.min(...widths));
  await meanings.first().click();
  await expect(tree.locator(".row .quote", { hasText: "معروف" })).toHaveCount(2);
});

test("اكْتَتَبَ has the synonyms أمْسَكَ and كَتَبَ; كَتَبَ opens; الكَتيبةُ's plural carries the tag, كِتابُ none", async ({
  page,
}) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "اكْتَتَبَ", tree.getByRole("button", { name: "اكْتَتَبَ ١٠ معانٍ", exact: true }))).click();
  for (const s of ["أمْسَكَ", "كَتَبَ"]) {
    const row = tree.locator(".row", {
      has: page.getByRole("button", { name: s, exact: true }),
    });
    await expect(row.locator(".tag")).toHaveText("مرادف");
  }
  const katab = tree.locator(".row", {
    has: page.getByRole("button", { name: "كَتَبَ", exact: true }),
  });
  // the target is opened by its UUID (`GET /v1/words/{id}`, then its item's), never looked up by its name
  const calls: string[] = [];
  page.on("request", (r) => calls.push(new URL(r.url()).pathname));
  const opened = page.waitForResponse((r) => /\/v1\/items\/[^/]+$/.test(new URL(r.url()).pathname));
  await katab.getByRole("button", { name: "افتحها" }).click();
  await opened;
  await expect(item(page, "كتب").locator('button.word[aria-expanded="true"] .ar')).toHaveText(ar("كَتَبَ"));
  expect(calls.filter((c) => c === "/v1/lookup")).toEqual([]);
  await expect(item(page, "كتب").locator('button.word[aria-expanded="true"] .ar')).toHaveText(ar("كَتَبَ"));

  await search(page, "كتب");
  const again = await openRoot(item(page, "كتب"));
  await (await reach(again, "الكَتيبةُ", again.getByRole("button", { name: "الكَتيبةُ ٣ معانٍ", exact: true }))).click();
  const plural = again.locator(".row", { has: page.getByRole("button", { name: "الكَتائِبَ", exact: true }) });
  await expect(plural.locator(".tag")).toHaveText("جمع");
  await plural.getByRole("button", { name: "الكَتائِبَ", exact: true }).click();
  await expect(again.locator(".row button.ref")).not.toHaveCount(0); // the tag with its reference
  // a word with no such link shows no tag: back to the words by the root's orb
  await again.locator(".orb .root").click();
  await (await reach(again, "كِتابُ", again.getByRole("button", { name: wordNamed("كِتابُ") }))).first().click();
  await expect(again.locator(".tag")).toHaveCount(0);
});

test("a reference opens its page in a new tab, the quote highlighted in view; the lookup stays; the book turns", async ({
  page,
}) => {
  await search(page, "كتب");
  const card = item(page, "كتب");
  await card.getByRole("button", { name: "معجم مقاييس اللغة ٥/١٥٨" }).click();
  const tab = page.getByRole("tab", { name: "معجم مقاييس اللغة" });
  await expect(tab).toHaveAttribute("aria-selected", "true");
  const shown = page.locator("section.page");
  await expect(shown.locator("mark")).toHaveText(ar("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"));
  await expect(shown.locator("mark")).toBeInViewport();
  await expect(shown.locator(".text")).toHaveAttribute("dir", "rtl");
  await expect(shown.getByRole("heading")).toContainText("٥/١٥٨");
  await shown.getByRole("button", { name: "الصفحة التالية" }).click();
  await expect(shown.getByRole("heading")).toContainText("٥/١٥٩");
  await expect(shown.locator("mark")).toHaveCount(0);
  await shown.getByRole("button", { name: "الصفحة السابقة" }).click();
  await expect(shown.locator("mark")).toHaveText(ar("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"));

  await page.getByRole("tab", { name: "المعجم" }).click();
  await expect(card).toBeVisible();
  await expect(shown).toBeHidden();
  await page.getByRole("button", { name: "أغلق" }).click();
  await expect(tab).toHaveCount(0);
});

test("under ورد, «إذا كان فيها طولٌ» shows under وارد and under وارِدُ, the rows the db attaches it to", async ({
  page,
}) => {
  await search(page, "ورد");
  const tree = await openRoot(item(page, "ورد"));
  // the rows of each form that open, each opened in turn (the arc draws the words on it): the meaning shows
  // under one of each form's rows, and is gone once it closes
  const under = tree.locator(".row", { has: page.getByRole("button", { name: /^إذا كان فيها طولٌ/ }) });
  const rows = await everyRow(tree, (r) =>
    r.querySelector("button.word:enabled") ? [r.querySelector(".ar")!.textContent!.replaceAll("\u034F", ""), Number(r.dataset.index)] : null,
  );
  for (const form of ["وارد", "وارِدُ"]) {
    let found = false;
    for (const [, i] of rows.filter((r) => r !== null && r[0] === form) as [string, number][]) {
      await turnTo(tree, i);
      await tree.locator(`.arc [data-index="${i}"] button.word`).click();
      await expect(tree.locator("button.word[aria-expanded='true']")).toBeVisible();
      found ||= (await under.count()) > 0;
      // closed again, its meaning gone: the next word shows its own
      await tree.locator("button.word[aria-expanded='true']").click();
      await expect(under).toHaveCount(0);
    }
    expect(found).toBe(true);
  }
});

test("a reference on the fan shows its page in a card, the quote highlighted; its button opens the tab; Escape closes it", async ({
  page,
}) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  // الكُتَّابُ: the row والكُتَّابُ, its particle taken off
  await (await reach(tree, "الكُتَّابُ", tree.getByRole("button", { name: "الكُتَّابُ ٣ معانٍ", exact: true }))).click();
  const arrow = tree.getByRole("button", { name: new RegExp(`^سهمٌ صغير مُدوَّر الرأس`) }); // two texts: two cards
  await expect(arrow).toHaveCount(2);
  const ref = tree.getByRole("button", { name: "الصحاح تاج اللغة وصحاح العربية ١/٢٠٨" });
  await arrow.nth(0).click();
  await expect(arrow.nth(0)).toHaveAttribute("aria-expanded", "true");
  // the meaning holding it: each card fans its own references out on the arc
  if ((await ref.count()) === 0) await arrow.nth(1).click();
  await ref.first().click();
  // the card beside the fan: book, volume and page, the quote highlighted in view; no tab yet
  const card = tree.locator(".page-card");
  await expect(card.getByRole("heading")).toContainText("١/٢٠٨");
  await expect(card.locator("mark")).toContainText(ar("سهمٌ صغير"));
  await expect(card.locator("mark")).toBeInViewport();
  await expect(page.locator("section.page")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(card).toHaveCount(0);
  await ref.first().click();
  await card.getByRole("button", { name: "افتح الصفحة في تبويب" }).click();
  const shown = page.locator("section.page");
  await expect(shown.getByRole("heading")).toContainText("١/٢٠٨");
  await expect(shown.locator("mark")).toContainText(ar("سهمٌ صغير"));
  await expect(shown.locator("mark")).toBeInViewport();
  await shown.getByRole("button", { name: "الصفحة التالية" }).click();
  await expect(shown.getByRole("heading")).toContainText("١/٢٠٩");
  await expect(shown.locator("mark")).toContainText("الرمى");
  await shown.getByRole("button", { name: "الصفحة السابقة" }).click();
  await expect(shown.locator("mark")).toContainText(ar("سهمٌ صغير"));
});

test("a quote low on its page, the card reaching under the window's edge: the window scrolls just enough to show it whole", async ({
  page,
}) => {
  // Playwright's window (1280 × 720): the card beside the fan is as tall as the stage, which ends under the window's
  // edge; الصحاح ١/٢٠٨ is short, its quote on its last lines (the card's text cannot scroll it up)
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "الكُتَّابُ", tree.getByRole("button", { name: "الكُتَّابُ ٣ معانٍ", exact: true }))).click();
  const arrow = tree.getByRole("button", { name: /^سهمٌ صغير مُدوَّر الرأس/ });
  await arrow.nth(0).click();
  const ref = tree.getByRole("button", { name: "الصحاح تاج اللغة وصحاح العربية ١/٢٠٨" });
  if ((await ref.count()) === 0) await arrow.nth(1).click();
  await expect(ref.first()).toBeInViewport();
  const card = tree.locator(".page-card");
  const before = await page.evaluate(() => scrollY);
  await ref.first().click();
  const mark = card.locator("mark");
  await expect(mark).toBeVisible();
  await expect(card).not.toHaveClass(/below/);
  // it was under the edge: the window scrolled until the quote's last line is the window's last, no further (within
  // the pixel the scroll rounds to), its first line in the window too; the reference that opened it still in it
  await expect.poll(() => mark.evaluate((m) => Math.abs(m.getBoundingClientRect().bottom - innerHeight))).toBeLessThanOrEqual(1);
  const [after, top] = await mark.evaluate((m) => [scrollY, m.getBoundingClientRect().top]);
  expect(after).toBeGreaterThan(before);
  expect(top).toBeGreaterThanOrEqual(0);
  await expect(ref.first()).toBeInViewport();
});

/** The page shown in its tab, and its quote highlighted there. */
const shownPage = (page: Page) => page.locator("section.page").filter({ visible: true });

test("a page card's button shows the tab open on its page already, with the card's own quote highlighted in view, another on that page included", async ({
  page,
}) => {
  // أكتب under كتب, no meaning: two of its places on مجمع بحار الأنوار ٤/٣٦٥ (on the full data too)
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "أكتب", tree.getByRole("button", { name: wordNamed("أكتب") }))).first().click();
  await tree.getByRole("button", { name: /^مواضعها في الكتب/ }).click();
  const refs = tree.getByRole("button", { name: "مجمع بحار الأنوار ٤/٣٦٥" });
  await expect(refs).toHaveCount(2);
  const card = tree.locator(".page-card");
  const tab = page.getByRole("tab", { name: "مجمع بحار الأنوار" });
  const marks: string[] = [];
  for (const i of [0, 1, 0]) {
    await refs.nth(i).click();
    const quote = (await card.locator("mark").textContent())!;
    await card.getByRole("button", { name: "افتح الصفحة في تبويب" }).click();
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(tab).toHaveCount(1);
    await expect(shownPage(page).locator("mark")).toHaveText(quote);
    await expect(shownPage(page).locator("mark")).toBeInViewport();
    marks.push(quote);
    await page.getByRole("tab", { name: "المعجم" }).click();
  }
  // two places on the page: each its own highlight, the first again at the end
  expect(new Set(marks).size).toBe(2);
  expect(marks[2]).toBe(marks[0]);
});

test("a library book whose first page is open in a tab with a quote shows that tab, the page with no highlight; a reference again highlights its quote", async ({
  page,
}) => {
  // آبَاءٌ under أبو, no meaning: a place on المصباح المنير ١/٢, the book's first page on the test db
  await search(page, "آبَاءٌ");
  const tree = item(page, "أبو").locator(".tree");
  const places = tree.getByRole("button", { name: /^مواضعها في الكتب/ });
  if ((await places.getAttribute("aria-expanded")) !== "true") await places.click();
  const ref = tree.getByRole("button", { name: "المصباح المنير في غريب الشرح الكبير ١/٢" });
  const card = tree.locator(".page-card");
  const tab = page.getByRole("tab", { name: "المصباح المنير في غريب الشرح الكبير" });
  const open = async () => {
    await ref.click();
    await expect(card.locator("mark")).toBeVisible();
    await card.getByRole("button", { name: "افتح الصفحة في تبويب" }).click();
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(shownPage(page).locator("mark")).toHaveText(ar("آبَاءٌ"));
    await expect(shownPage(page).locator("mark")).toBeInViewport();
  };
  await open();
  // the library's book, at its first page: the same tab, no highlight (a reference with no quote, as a page's bookmark)
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  await page
    .getByRole("region", { name: "المكتبة" })
    .getByRole("button", { name: /^المصباح المنير في غريب الشرح الكبير/ })
    .click();
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await expect(tab).toHaveCount(1);
  await expect(shownPage(page).getByRole("heading")).toContainText("١/٢");
  await expect(shownPage(page).locator(".text")).not.toBeEmpty();
  await expect(shownPage(page).locator("mark")).toHaveCount(0);
  // the reference again: its quote back, in view
  await page.getByRole("tab", { name: "المعجم" }).click();
  await open();
  await expect(tab).toHaveCount(1);
});

test("a focused word scrolled far out of the window keeps the focus; the arrow across continues from it", async ({
  page,
}) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  const word = tree.locator("button.word:not([disabled])").first();
  const form = await word.locator(".ar").textContent();
  await word.focus();
  await turnTo(tree, 411);
  await expect(tree.locator(".arc")).toHaveAttribute("data-at", "411");
  await expect(word).toBeFocused();
  await expect(word).not.toBeInViewport();
  // the next control in its row, the arc being one Tab stop: its translations button, towards the line's end (the left)
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator(":focus")).toHaveAttribute("aria-label", new RegExp(`«${form!.replaceAll("\u034F", "")}»`));
});

test("a word clicked at the arc's end opens, the arc not moving under the pointer", async ({ page }) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  const at = await tree.locator(".arc").getAttribute("data-at");
  // the last word drawn that opens: at the arc's bottom end, far from its middle
  const edge = tree.locator(".arc .row").filter({ has: page.locator("button.word:enabled") }).last();
  expect(Number(await edge.getAttribute("data-index"))).toBeGreaterThan(Number(at) + 3);
  await edge.locator("button.word").click();
  await expect(tree.locator(".cards .node").first()).toBeVisible();
});

test("a clicked word grows into an orb half the root's, joined to it; the other words go; the root's orb goes back", async ({
  page,
}) => {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "الكتاب", tree.getByRole("button", { name: wordNamed("الكتاب") }))).first().click();
  // the root's orb stays, and the word's beside it, half its size once grown
  const root = tree.locator(".orb .root");
  await expect(root).toHaveAttribute("aria-expanded", "true");
  await expect(tree.locator(".orb button.word[aria-expanded='true'] .ar")).toHaveText("الكتاب");
  const cores = tree.locator("svg circle.core");
  await expect(cores).toHaveCount(2);
  await expect
    .poll(async () => {
      const [r, w] = await cores.evaluateAll((cs) => cs.map((c) => Number(c.getAttribute("r"))));
      return Math.round((w / r) * 100) / 100;
    })
    .toBe(0.5);
  // the other words are gone, the word's meanings shown as cards
  await expect(tree.locator(".arc button.word")).toHaveCount(0);
  await expect(tree.locator(".cards button.meaning").first()).toBeVisible();
  // the root's orb goes back to the words, the word focused on the arc; Escape too
  await root.click();
  await expect(tree.locator(".cards")).toHaveCount(0);
  await expect(tree.locator(".arc button.word:focus .ar")).toHaveText("الكتاب");
  await tree.locator(".arc button.word:focus").click();
  await expect(tree.locator(".arc button.word")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(tree.locator(".arc button.word:focus .ar")).toHaveText("الكتاب");
});

/** The stage at each frame for a second after `act`: ms since the first frame, its height, and whether its words
 * are drawn (the root open: they load on demand). */
async function frames(stage: Locator, act: () => Promise<void>): Promise<[number, number, boolean][]> {
  const seen = stage.evaluate(
    (el) =>
      new Promise<[number, number, boolean][]>((done) => {
        const out: [number, number, boolean][] = [];
        const start = performance.now();
        const step = (now: number) => {
          out.push([now - start, el.getBoundingClientRect().height, !!el.querySelector("button.word")]);
          if (now - start < 1000) requestAnimationFrame(step);
          else done(out);
        };
        requestAnimationFrame(step);
      }),
  );
  await act();
  return seen;
}

test("the stage is only the orb's until the root opens, then grows to the fan's over 300 ms; at once with reduced motion", async ({
  page,
}) => {
  const f = 18;
  // the fan's stage: 72 % of the window within 24 and 44 font sizes
  const open = Math.round(Math.min(Math.max(page.viewportSize()!.height * 0.72, f * 24), f * 44));
  for (const motion of ["no-preference", "reduce"] as const) {
    await page.emulateMedia({ reducedMotion: motion });
    await start(page);
    await search(page, "كتب");
    const card = item(page, "كتب");
    const stage = card.locator(".stage");
    await expect(card.locator(".tree .root")).toBeVisible();
    // shut: the orb's faint disc just under the item's heading, the stage ending within a font size under it and
    // under the orb's name, counts and buttons
    const [s, disc, label] = await Promise.all(
      [stage, card.locator("circle.disc"), card.locator(".row.orb")].map(async (l) => (await l.boundingBox())!),
    );
    expect(disc.y - s.y).toBeGreaterThanOrEqual(0);
    expect(disc.y - s.y).toBeLessThanOrEqual(f);
    expect(s.y + s.height - Math.max(disc.y + disc.height, label.y + label.height)).toBeLessThanOrEqual(f);
    expect(s.height).toBeLessThan(open * 0.6);
    // open: from the frame its words are drawn, it grows to the fan's over 300 ms, never shrinking; with reduced
    // motion, the fan's at once
    const seen = await frames(stage, () => card.locator(".tree .root").click());
    await expect(card.locator(".tree button.word").first()).toBeVisible();
    const log = JSON.stringify(seen);
    expect(seen.at(-1)![1], log).toBeCloseTo(open, 0);
    for (const [i, [, h]] of seen.entries()) expect(h, log).toBeGreaterThanOrEqual((seen[i - 1]?.[1] ?? 0) - 0.5);
    const fanned = seen.filter(([, , words]) => words);
    const growing = fanned.filter(([, h]) => h < open - 1);
    if (motion === "reduce") expect(growing, log).toEqual([]);
    else {
      expect(growing.length, log).toBeGreaterThanOrEqual(2);
      const took = fanned.find(([, h]) => h >= open - 1)![0] - fanned[0][0];
      expect(took, log).toBeGreaterThan(100);
      expect(took, log).toBeLessThan(800);
    }
  }
});
