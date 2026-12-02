import { expect, type Locator, type Page, test } from "@playwright/test";
import { KTB } from "./ready";
import { fromMenu, item, openRoot, search, start } from "./ui";

// bugs found and fixed: each a test.

/** Opens a reference's page card from the first word's first meaning of كتب. */
async function pageCard(page: Page): Promise<{ tree: Locator; card: Locator }> {
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await tree.locator(".arc button.word:enabled").first().click();
  await tree.locator(".cards button.meaning").first().click();
  await tree.locator(".arc button.ref").first().click();
  const card = tree.locator(".page-card");
  await expect(card.locator(".text")).toBeVisible();
  return { tree, card };
}

test("at 900 × 600 Escape closes the page card under the fan, as beside it", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 600 });
  await start(page);
  const { card } = await pageCard(page);
  await expect(card.getByRole("button", { name: "أغلق البطاقة" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(card).toHaveCount(0);
});

test("the page card closed by its × or Escape gives the focus back to the reference that opened it (not to the page's body)", async ({
  page,
}) => {
  await start(page);
  const { tree, card } = await pageCard(page);
  await card.getByRole("button", { name: "أغلق البطاقة" }).click();
  await expect(card).toHaveCount(0);
  const ref = tree.locator(".arc button.ref").first();
  await expect(ref).toBeFocused();
  await ref.click();
  await expect(card.locator(".text")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(card).toHaveCount(0);
  await expect(ref).toBeFocused();
});

test("at the window's size (1100 × 800) a side panel open leaves the top bar's buttons reachable", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 800 });
  await start(page);
  await fromMenu(page, "السجل");
  await expect(page.getByRole("complementary", { name: "السجل" })).toBeVisible();
  const covered = await page.locator("header.bar button").evaluateAll((buttons) =>
    buttons.flatMap((b) => {
      const r = b.getBoundingClientRect();
      return b.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)) ? [] : [b.getAttribute("aria-label")];
    }),
  );
  expect(covered).toEqual([]);
});

test("4.15 a panel opened while a page card is open keeps the focus (the card is not drawn again to take it)", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await start(page);
  await pageCard(page);
  await item(page, "كتب").getByRole("button", { name: "ترجمات «كتب»" }).click();
  // the stage narrowed by the panel beside it: the card moves under the fan (pageCardWidth)
  await expect(page.locator(".page-card.below .text")).toBeVisible();
  await expect(page.getByRole("complementary", { name: "ترجمات «كتب»" }).getByRole("heading")).toBeFocused();
});

test("a page card moved under the fan by a panel opened stays in the window, the focus left in the panel", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await start(page);
  const { card } = await pageCard(page);
  await item(page, "كتب").getByRole("button", { name: "ترجمات «كتب»" }).click();
  await expect(page.locator(".page-card.below .text")).toBeVisible();
  await expect(card.locator(".text")).toBeInViewport();
  await expect(page.getByRole("complementary", { name: "ترجمات «كتب»" }).getByRole("heading")).toBeFocused();
});

test("in Arabic the page card's volume and page sit under the start of its title (the right)", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await start(page);
  const { card } = await pageCard(page);
  const [title, place] = await card.locator("h3 bdi").evaluateAll((bdis) =>
    // the text's own extent, not its box's
    bdis.map((b) => {
      const run = document.createRange();
      run.selectNodeContents(b);
      return run.getBoundingClientRect().right;
    }),
  );
  expect(Math.abs(title - place)).toBeLessThan(1);
});

// a tatweel is not a haraka: كـتب is the item's name typed bare, its centre shown and no
// word opened, as كتب. A word opened asks for its rows as the tree is drawn (Tree.svelte `found`), so the fetches made
// by then tell, with no wait.
test("كـتب, with a tatweel and no haraka, shows the root's centre: no word opened", async ({
  page,
}) => {
  await page.addInitScript(() => {
    const w = window as unknown as { asked: string[] };
    w.asked = [];
    const fetched = window.fetch.bind(window);
    window.fetch = (input, init) => {
      w.asked.push(String(input instanceof Request ? input.url : input));
      return fetched(input, init);
    };
  });
  await start(page);
  await search(page, "كـتب");
  await expect(item(page, "كتب").locator(".tree button.root")).toBeVisible();
  const asked = await page.evaluate(() => (window as unknown as { asked: string[] }).asked);
  expect(asked.filter((u) => /\/v1\/words\//.test(u))).toEqual([]);
});

/** The accessible names the focus walks through, `n` presses of Tab from the search field. */
async function tabsFromField(page: Page, n: number): Promise<string[]> {
  await page.getByRole("searchbox").focus();
  const names: string[] = [];
  for (let i = 0; i < n; i++) {
    await page.keyboard.press("Tab");
    names.push(
      await page.evaluate(() => {
        const e = document.activeElement;
        return e?.getAttribute("aria-label") ?? e?.textContent?.trim() ?? "";
      }),
    );
  }
  return names;
}

// Tab is the page's order (WCAG 2.4.3): after a search the field's own buttons and the top bar's, which
// follow it, are still reached by Tab (the keyboard, the menu), not skipped to the answer; the skip button to it is
// one stop among them
test("(WCAG 2.4.3) after a search, Tab from the field still reaches the keyboard, the menu and the theme", async ({
  page,
}) => {
  await start(page);
  await search(page, "الكتاب");
  await expect(item(page, "كتب").locator(".tree .orb.small button.word")).toBeVisible();
  expect(await tabsFromField(page, 8)).toEqual(
    expect.arrayContaining(["لوحة المفاتيح العربية", "القائمة", "وضع القراءة"]),
  );
});

// a word typed and not yet searched is not the answer shown: Tab from it does not go into the last answer
test("a new word typed, not searched: Tab from the field does not go into the last answer", async ({
  page,
}) => {
  await start(page);
  await search(page, "الكتاب");
  const opened = item(page, "كتب").locator(".tree .orb.small button.word");
  await expect(opened).toBeVisible();
  await page.getByRole("searchbox").fill("قول");
  await page.keyboard.press("Tab");
  await expect(opened).not.toBeFocused();
});

/** "My data" opened, a file of this body chosen to import. */
async function chooseToImport(page: Page, body: string): Promise<Locator> {
  await start(page);
  await fromMenu(page, "بياناتي");
  const panel = page.getByRole("complementary", { name: "بياناتي" });
  const buffer = Buffer.from(body);
  await panel.getByLabel("ملف بيانات").setInputFiles({ name: "data.json", mimeType: "application/json", buffer });
  return panel;
}

// nothing skipped is no reason to give: the summary says what was added, not «وتُرك 0 لوجودها»
test("an import that skipped nothing gives no «0 skipped because already there»", async ({ page }, info) => {
  const lang = `qa33-${info.project.name}-${info.repeatEachIndex}`;
  const translations = [{ target: KTB, kind: "item", label: "كتب", lang, text: "to write" }];
  const panel = await chooseToImport(page, JSON.stringify({ format: "sibawayh-user-data", version: 1, translations }));
  await panel.getByRole("button", { name: "استورد" }).click();
  await expect(panel.getByRole("status")).toContainText("الترجمات: أُضيف ١");
  await expect(panel.getByRole("status")).not.toContainText("وتُرك");
});

// a file chosen that is JSON but holds none of the parts ticks none, as one that is not JSON, and says so:
// the import's button is not left disabled with no word; a part of another form is not held
test("a JSON file holding none of the parts says so", async ({ page }) => {
  const panel = await chooseToImport(page, "{}");
  const importButton = panel.getByRole("button", { name: "استورد" });
  const said = async (body: string) => {
    await expect(importButton, body).toBeDisabled();
    await expect(panel.getByRole("alert"), body).toHaveText("خطأ: لا يحمل الملف شيئًا يُستورد");
  };
  await said("{}");
  const choose = (body: string) =>
    panel.getByLabel("ملف بيانات").setInputFiles({ name: "data.json", mimeType: "application/json", buffer: Buffer.from(body) });
  // each after a file that holds a part, so that each says it anew
  for (const body of ["[]", "null", '{"translations":"x"}']) {
    await choose(JSON.stringify({ format: "sibawayh-user-data", version: 1, history: [] }));
    await expect(importButton).toBeEnabled();
    await expect(panel.getByRole("alert")).toHaveCount(0);
    await choose(body);
    await said(body);
  }
});

// a file the API refuses is said in the interface's language, never with the parser's English
test("an import the app refuses is said in the interface's language, without the parser's words", async ({ page }) => {
  const panel = await chooseToImport(page, JSON.stringify({ format: "sibawayh-user-data", version: 1, translations: [{ x: 1 }] }));
  await panel.getByRole("button", { name: "استورد" }).click();
  await expect(panel.getByRole("alert")).toHaveText("خطأ: لم يقبل التطبيق الاستيراد");
});

// a file made by hand, holding a part but no `format`, is no export of this app: none of its parts ticked,
// the import disabled, and said so (not left for the API to refuse)
test("a file without the app's format ({\"history\":[]}) ticks none and says it is not an export of this app", async ({
  page,
}) => {
  const panel = await chooseToImport(page, JSON.stringify({ history: [] }));
  await expect(panel.getByRole("alert")).toHaveText("خطأ: ليس الملف من تصدير هذا التطبيق");
  await expect(panel.getByRole("button", { name: "استورد" })).toBeDisabled();
  for (const part of ["الترجمات", "العلامات", "السجل", "الإعدادات"])
    await expect(panel.getByRole("checkbox", { name: part })).not.toBeChecked();
});
