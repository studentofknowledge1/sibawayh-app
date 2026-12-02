import { expect, type Locator, type Page, test } from "@playwright/test";
import { ar, arabic, item, search, settled, start } from "./ui";

// on the test db: a word searched opens
// its item's fan at it, with no click; a noun's or particle's tree marks the meanings it was found through.

test.beforeEach(async ({ page }) => start(page));

/** The item's opened word: the small orb. */
const opened = (card: Locator): Locator => card.locator(".tree .orb.small button.word");
/** The references' arc of the card that is open. */
const refsArc = (card: Locator): Locator => card.getByRole("list", { name: /^مراجع «/ });
/** The skip button right after the search field, while an answer is open: a button, which WebKit on macOS reaches by
 * Tab (a link it leaves out by default). */
const skip = (page: Page): Locator => page.getByRole("button", { name: "إلى الكلمة" });

/** From the search field: Tab reaches the skip button, Enter takes the focus to the answer. */
async function toAnswer(page: Page): Promise<void> {
  await page.getByRole("searchbox").focus();
  await page.keyboard.press("Tab");
  await expect(skip(page)).toBeFocused();
  await page.keyboard.press("Enter");
}

test("الكتاب: the fan opens at الكِتابُ, its row so spelled with the most meanings, shown with no click", async ({
  page,
}) => {
  await search(page, "الكتاب");
  const card = item(page, "كتب");
  await expect(card.getByRole("list", { name: /«الكِتابُ»/ })).toBeVisible({ timeout: 3_000 });
  await expect(card.locator(".cards").getByText(ar("اسْمٌ لِمَا كُتب مَجْمُوعاً"), { exact: true })).toBeVisible();
  // as if clicked: the first meaning's references on the arc, so root, word and book show at once
  const first = card.locator(".cards [data-card='0'] button.node");
  await expect(first).toHaveAttribute("aria-expanded", "true");
  await expect(refsArc(card).locator("button.ref").first()).toBeVisible();
  // the focus stays in the search field; Tab, then Enter on the skip button, reaches the opened word
  await expect(page.getByRole("searchbox")).toBeFocused();
  await toAnswer(page);
  await expect(opened(card)).toBeFocused();
  await expect(opened(card)).toHaveAccessibleName(/^الكِتابُ بحثك /);
});

test("اكتتبه (no meaning, synonyms): the fan opens at اكْتَتَبَه, its synonym first and open, before its pages", async ({
  page,
}) => {
  await search(page, "اكتتبه");
  const card = item(page, "كتب");
  await expect(card.getByRole("list", { name: /«اكْتَتَبَه»/ })).toBeVisible({ timeout: 3_000 });
  const cards = card.locator(".cards > li");
  await expect(cards.first().getByRole("button", { name: "اسْتَمْلَاهُ" })).toHaveAttribute("aria-expanded", "true");
  await expect(cards.last()).toContainText(arabic.found);
  await expect(refsArc(card).getByRole("button", { name: /لسان العرب ١\/٦٩٨/ })).toBeVisible();
});

test("نُورٌ (no meaning, no link): typed with harakat, the item's own letters are a word, opened to its 10 places", async ({
  page,
}) => {
  await search(page, "نُورٌ");
  const card = item(page, "نور");
  // the row written so with the most meanings, then the first in the db: row 0, none, its 10 places (two of them its
  // merged rows' ونُورٌ), counted as places, not pages: they fall on fewer pages
  await expect(opened(card)).toHaveAccessibleName(`نُورٌ بحثك ${arabic.count.meanings(0)}`);
  const found = card.locator(".cards [data-card='0'] button.node");
  await expect(found).toContainText(arabic.found);
  await expect(found).toContainText(/١٠\s*مواضع/);
  await expect(found).toHaveAttribute("aria-expanded", "true");
  await expect(refsArc(card).locator("button.ref").first()).toBeVisible();
});

test("كثعاء (nothing at all): the word alone, saying it has no meaning, reached by the skip button", async ({ page }) => {
  await search(page, "كثعاء");
  const card = item(page, "كثع");
  await expect(opened(card)).toHaveAccessibleName(`كَثْعَاءُ بحثك ${arabic.count.meanings(0)}`);
  await expect(card.getByText(arabic.noMeaning, { exact: true })).toBeVisible();
  await expect(card.locator(".cards")).toHaveCount(0);
  await toAnswer(page);
  await expect(opened(card)).toBeFocused();
  // its root's orb goes back to the words: the searched word opens there too, alone again
  await card.locator(".tree button.root").click();
  const hit = card.locator(".arc button.word.hit").first();
  await expect(hit).toBeEnabled();
  await hit.click();
  await expect(card.getByText(arabic.noMeaning, { exact: true })).toBeVisible();
});

// a root typed as its letters is found by its own name, though the API says `via: derivative` for it
// (13 rows of كتب fold to كتب): the root's centre, no word opened
for (const [q, root] of [
  ["كتب", "كتب"],
  ["ك ت ب", "كتب"],
  ["نور", "نور"],
]) {
  test(`${q} typed bare, the item's name: the root's centre, no word opened`, async ({ page }) => {
    // a word opened asks for the root's words as the tree is drawn (Tree.svelte `start`): none is asked
    const asked: string[] = [];
    page.on("request", (r) => r.url().endsWith("/words") && asked.push(r.url()));
    await search(page, q);
    const card = item(page, root);
    await expect(card.locator(".tree button.root")).toBeVisible();
    await expect(card.locator(".tree .cards")).toHaveCount(0);
    await expect(card.locator(".tree button.word")).toHaveCount(0);
    expect(asked).toEqual([]);
  });
}

for (const [q, root, name] of [
  // typed with harakat: the row written so, of two sharing a UUID and a form, 2 meanings each, the first in the db (7)
  ["النُّور", "نور", `النُّور بحثك ${arabic.count.meanings(2)}`],
  // bare: the first in the fan's order, the most meanings (7): القال's row of 3, not its first row (none)
  ["القال", "قول", `القال بحثك ${arabic.count.meanings(3)}`],
]) {
  test(`${q}: of several matching rows, the first matched one opens`, async ({ page }) => {
    await search(page, q);
    await expect(opened(item(page, root))).toHaveAccessibleName(name);
  });
}

test("والكبة: a misprint opened shows its flag and the db's correction", async ({ page }) => {
  await search(page, "والكبة");
  const orb = item(page, "كتب").locator(".tree .orb.small");
  await expect(orb.locator("button.word")).toHaveAccessibleName(/^والكبة بحثك /);
  await expect(orb.getByText(ar("والكتبة"))).toBeVisible();
});

test("the item's heading stays in view when its root is opened (1100×800)", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 800 });
  await search(page, "كتب");
  const card = item(page, "كتب");
  await card.locator(".tree button.root").click();
  await expect(card.locator(".arc button.word").first()).toBeVisible();
  await expect(card.getByRole("heading", { name: "كتب" })).toBeInViewport();
  // and back from an opened word (a search's), the same
  await search(page, "الكتاب");
  await expect(opened(item(page, "كتب"))).toBeVisible();
  await settled(item(page, "كتب"));
  await item(page, "كتب").locator(".tree button.root").click();
  await expect(item(page, "كتب").getByRole("heading", { name: "كتب" })).toBeInViewport();
});

/** Milliseconds from Enter to the opened word's branches on screen: the lookup, the root's words, the word. */
async function enterToBranches(page: Page, q: string): Promise<number> {
  await page.getByRole("searchbox").fill(q);
  return page.evaluate(
    () =>
      new Promise<number>((done) => {
        const t0 = performance.now();
        document.querySelector<HTMLFormElement>("form[role=search]")!.requestSubmit();
        const poll = () =>
          document.querySelector("main article .tree .orb.small button.word") &&
          document.querySelector("main article .tree .cards li")
            ? done(performance.now() - t0)
            : requestAnimationFrame(poll);
        requestAnimationFrame(poll);
      }),
  );
}

// the opening on screen, the lookup included, on the test db (its largest root, روح, opens in ui-c-budget); the full
// data's العرض is measured on the release build
test("الكتاب searched shows the word's branches in < 300 ms from Enter", async ({ page }) => {
  await enterToBranches(page, "اكتتبه");
  expect(await enterToBranches(page, "الكتاب")).toBeLessThan(300);
});

test("لا (no meaning, no link): says so, its entries as references opening their pages; no words count", async ({
  page,
}) => {
  await search(page, "لا");
  const card = item(page, "لا");
  await expect(card.getByText(arabic.noMeaningItem, { exact: true })).toBeVisible();
  await expect(card.locator(".counts")).not.toContainText("كلمة");
  const refs = card.locator(".notes button.ref");
  expect(await refs.count()).toBeGreaterThan(1);
  await refs.first().click();
  await expect(page.getByRole("tab", { selected: true })).not.toHaveText(arabic.lexicon);
});

test("إِذَا: إذا's meanings of the row so written are marked, the first in view; إذا bare marks none", async ({
  page,
}) => {
  await search(page, "إذا");
  const card = item(page, "إذا");
  await expect(card.locator(".cards > li").first()).toBeVisible();
  await expect(card.locator(".counts")).not.toContainText("كلمة");
  await expect(card.locator(".cards button.hit")).toHaveCount(0);
  await search(page, "إِذَا");
  // the row written so with meanings (7): its nine meanings, of إذا's 28
  const hit = item(page, "إذا").locator(".cards button.meaning.hit");
  await expect(hit).toHaveCount(9);
  await expect(hit.first()).toBeInViewport();
  await expect(hit.first()).toHaveAccessibleName(new RegExp(arabic.ofSearched));
  await toAnswer(page);
  await expect(hit.first()).toBeFocused();
});

test("the skip button: none before an answer, Tab going on to the keyboard; for a root typed bare, to its orb", async ({
  page,
}) => {
  await page.getByRole("searchbox").fill("كتب");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "لوحة المفاتيح العربية" })).toBeFocused();
  await expect(skip(page)).toHaveCount(0);
  await search(page, "كتب");
  const card = item(page, "كتب");
  await expect(card.locator(".tree button.root")).toBeVisible();
  // out of sight (a pixel) until it has the focus, then a pill under the field
  const width = async () => (await skip(page).boundingBox())?.width ?? 0;
  expect(await width()).toBeLessThanOrEqual(1);
  await page.getByRole("searchbox").focus();
  await page.keyboard.press("Tab");
  await expect(skip(page)).toBeFocused();
  await expect.poll(width).toBeGreaterThan(20);
  await page.keyboard.press("Enter");
  await expect(card.locator(".tree button.root")).toBeFocused();
});
