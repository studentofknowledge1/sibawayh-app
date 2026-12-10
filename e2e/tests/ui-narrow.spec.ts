import { expect, type Locator, type Page, test } from "@playwright/test";
import { everyRow, item, openRoot, search, start, turnTo } from "./ui";

// The screens at the smallest window (900 × 600: src-tauri/tauri.conf.json), the cards' text whole, a
// book page opened read from its top, names without the joiner drawn on screen, and the top bar's look.

/** What of the fan falls outside its stage or the window, or under the page card: none. */
async function outside(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const stage = document.querySelector(".tree .stage")!.getBoundingClientRect();
    const card = document.querySelector(".tree .page-card")?.getBoundingClientRect();
    const out: string[] = [];
    const parts = ".tree .orb .node, .tree .orb .count, .tree .orb .actions, .tree .cards .card, .tree .arc .row button";
    for (const el of document.querySelectorAll<HTMLElement>(parts)) {
      const b = el.getBoundingClientRect();
      const row = el.closest<HTMLElement>(".arc .row");
      // not drawn: a word faded at the arc's ends, a card scrolled out of the stage
      const gone = b.bottom <= stage.top || b.top >= stage.bottom;
      if (!b.width || gone || (row && Number(getComputedStyle(row).opacity) < 0.5)) continue;
      const off = b.left < stage.left - 1 || b.right > stage.right + 1 || b.left < 0 || b.right > innerWidth;
      // its part drawn: the stage clips it
      const [top, bottom] = [Math.max(b.top, stage.top), Math.min(b.bottom, stage.bottom)];
      const under = card && b.right > card.left && b.left < card.right && bottom > card.top && top < card.bottom;
      if (off || under) out.push(`${el.className}: ${el.textContent?.trim().slice(0, 30)}`);
    }
    if (card && (card.left < 0 || card.right > innerWidth)) out.push("the page card");
    return out;
  });
}

test("11.4 at 900 × 600 the orb, the words, the cards, the references and the page card are whole, none under another", async ({
  page,
}) => {
  await page.setViewportSize({ width: 900, height: 600 });
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  expect(await outside(page)).toEqual([]);
  await tree.locator(".arc button.word:enabled").first().click();
  await expect(tree.locator(".cards .card").first()).toBeVisible();
  expect(await outside(page)).toEqual([]);
  await tree.locator(".cards button.meaning").first().click();
  await expect(tree.locator(".arc button.ref").first()).toBeVisible();
  await page.waitForTimeout(600); // the references fanning out
  expect(await outside(page)).toEqual([]);
  const ref = tree.locator(".arc button.ref").first();
  await ref.click();
  const card = tree.locator(".page-card");
  await expect(card.locator(".text")).toBeVisible();
  // under the fan (no room beside it), the window scrolled only as far as leaves the reference in it
  await expect(card).toHaveClass(/below/);
  await expect(card).toBeInViewport();
  await expect(ref).toBeInViewport();
  expect(await outside(page)).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(900);
});

// the default window (tauri.conf.json), Playwright's, and a wide one: the card beside the fan
for (const [width, height] of [
  [1100, 800],
  [1280, 720],
  [1700, 950],
] as const)
  test(`4.9 at ${width} × ${height} a reference's page card is beside the fan, nothing of the fan under it, the window not scrolled`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await start(page);
    await search(page, "كتب");
    const tree = await openRoot(item(page, "كتب"));
    await tree.locator(".arc button.word:enabled").first().click();
    await tree.locator(".cards button.meaning").first().click();
    const ref = tree.locator(".arc button.ref").first();
    await expect(ref).toBeVisible();
    const before = await page.evaluate(() => scrollY);
    await ref.click();
    const card = tree.locator(".page-card");
    await expect(card.locator(".text")).toBeVisible();
    await expect(card).not.toHaveClass(/below/);
    await page.waitForTimeout(600); // the references fanning out again in the room left
    expect(await outside(page)).toEqual([]);
    // each reference on the arc shows its volume and page whole (its title may give way)
    const cut = await tree.locator(".arc .row").evaluateAll((rows) =>
      rows.flatMap((r) => {
        const page = r.querySelector("button.ref bdi:last-child")!.getBoundingClientRect();
        const row = r.getBoundingClientRect();
        return page.left >= row.left - 0.5 && page.right <= row.right + 0.5 ? [] : [r.textContent];
      }),
    );
    expect(cut).toEqual([]);
    expect(await page.evaluate(() => scrollY)).toBe(before);
  });

test("4.3 a card's text is shown whole, however long, each line joined to its card's middle", async ({ page }) => {
  // a meaning six times as long as the db's first (the test db's are two lines at most), as the API would answer it
  await page.route("**/v1/words/*", async (r) => {
    const res = await r.fetch();
    const body = (await res.text()).replace(/"head":"([^"]*)"/, (_, h: string) => `"head":"${`${h} `.repeat(6).trim()}"`);
    await r.fulfill({ response: res, body });
  });
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  // the first word not searched (the searched ones, first on the arc, have shorter meanings), the arc turned to it
  const plain = await everyRow(tree, (r) =>
    r.querySelector("button.word:enabled:not(:has(.searched))") ? Number(r.dataset.index) : -1,
  );
  await turnTo(tree, plain.find((i) => i >= 0)!);
  await tree.locator(".arc button.word:enabled:not(:has(.searched))").first().click();
  await expect(tree.locator(".cards .card").first()).toBeVisible();
  const cut = await tree.locator(".cards .head").evaluateAll((heads) =>
    heads.flatMap((h) => {
      const box = h.getBoundingClientRect();
      const card = h.closest("li")!.getBoundingClientRect();
      const whole = h.scrollHeight <= h.clientHeight + 1 && box.bottom <= card.bottom + 0.5 && box.top >= card.top - 0.5;
      return whole ? [] : [h.textContent];
    }),
  );
  expect(cut).toEqual([]);
  // a card of two lines or more is taller than the least height, and its tip is at its middle
  const tall = await tree.locator(".cards .card").evaluateAll((cards) =>
    cards.map((c) => c.getBoundingClientRect().height).filter((h, _, all) => h > Math.min(...all) + 1),
  );
  expect(tall.length).toBeGreaterThan(0);
  const lines = await tree.locator(".cards .head").evaluateAll((heads) =>
    Math.max(...heads.map((h) => h.getBoundingClientRect().height / parseFloat(getComputedStyle(h).lineHeight))),
  );
  expect(lines).toBeGreaterThan(3.9);
  await expect
    .poll(() =>
      tree.evaluate((t) => {
        const tips = [...t.querySelectorAll("svg.fan circle.tip")].map((c) => c.getBoundingClientRect());
        const cards = [...t.querySelectorAll(".cards .card")].map((c) => c.getBoundingClientRect());
        const off = cards.map((m, i) => Math.abs(tips[i].top + tips[i].height / 2 - (m.top + m.height / 2)));
        return tips.length === cards.length ? Math.max(...off) : Infinity;
      }),
    )
    .toBeLessThan(2);
});

test("4.15 a book page without a quote opens and turns with its title, its actions and the search bar in view", async ({
  page,
  request,
}) => {
  // a book whose next page the test db holds, and whose page is taller than the window
  const books = (await (await request.get(`/v1/books`)).json()) as { book: { name: string; title: string }; first_page: number | null }[];
  let found: { title: string; author: string } | undefined;
  for (const b of books) {
    if (b.first_page == null) continue;
    const p = await (await request.get(`/v1/books/${b.book.name}/pages/${b.first_page}`)).json();
    if (p.next == null || p.text.length < 1500 || !(await request.get(`/v1/books/${b.book.name}/pages/${p.next}`)).ok()) continue;
    found = p.book;
    break;
  }
  expect(found).toBeDefined();
  await page.setViewportSize({ width: 1280, height: 600 });
  await start(page);
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  // its button, named by its title and author, then the author's year of death
  await page.getByRole("button", { name: new RegExp(`^${found!.title} ${found!.author}`) }).click();
  const shown = page.locator("section.page:visible");
  await expect(shown.locator(".text")).toBeVisible();
  // the page is taller than the window: a scroll to its text would hide its title
  expect(await page.evaluate(() => document.documentElement.scrollHeight)).toBeGreaterThan(600);
  const inView = async () => {
    expect(await page.evaluate(() => scrollY)).toBe(0);
    await expect(page.getByRole("searchbox")).toBeInViewport();
    await expect(shown.getByRole("heading")).toBeInViewport();
    await expect(shown.getByRole("button", { name: "الصفحة التالية" })).toBeInViewport();
  };
  await inView();
  const heading = await shown.getByRole("heading").textContent();
  await shown.getByRole("button", { name: "الصفحة التالية" }).click();
  await expect(shown.getByRole("heading")).not.toHaveText(heading!);
  await inView();
});

/** The names of a role's elements holding U+200C: none (the joiner is drawn on screen only). */
const joined = (scope: Page | Locator, role: "button" | "tab" | "article" | "complementary") =>
  scope.getByRole(role, { name: /\u200C/ });

test("11.3 no accessible name nor title holds the joiner drawn on screen, the words ending in a haraka among them", async ({
  page,
}) => {
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  // a word ending in a haraka, drawn with the joiner
  await expect(tree.locator(".arc button.word .ar").filter({ hasText: /\u200C/ }).first()).toBeAttached();
  await tree.locator(".arc button.word:enabled").first().click();
  await tree.locator(".cards button.meaning").first().click();
  await tree.locator(".arc button.ref").first().click();
  await expect(tree.locator(".page-card .text")).toBeVisible();
  await tree.locator(".page-card").getByRole("button", { name: "افتح الصفحة في تبويب" }).click();
  await expect(page.locator("section.page:visible .text")).toBeVisible();
  await page.getByRole("tab", { name: "المعجم", exact: true }).click();
  for (const role of ["button", "tab", "article", "complementary"] as const) await expect(joined(page, role)).toHaveCount(0);
  const attrs = await page.evaluate(() =>
    [...document.querySelectorAll("[aria-label], [title]")].flatMap((e) =>
      [e.getAttribute("aria-label"), e.getAttribute("title")].filter((v) => v?.includes("\u200C")),
    ),
  );
  expect(attrs).toEqual([]);
});

test("4.15 the top bar: the gear as tall as the library and the theme buttons; the search field draws no clearing cross; the root's counts on one line", async ({
  page,
}) => {
  await start(page);
  const bar = page.getByRole("banner").getByRole("navigation").getByRole("button");
  const heights = await bar.evaluateAll((b) => b.map((e) => Math.round(e.getBoundingClientRect().height)));
  expect(new Set(heights).size, `${heights}`).toBe(1);
  // the field's end (its left, right-to-left), where the browser draws its cross, the same with a word typed as empty
  const box = page.getByRole("searchbox");
  const end = async () => {
    const b = (await box.boundingBox())!;
    return page.screenshot({ clip: { x: b.x + 4, y: b.y + 4, width: 40, height: b.height - 8 } });
  };
  await box.focus();
  const empty = await end();
  await box.fill("كتب");
  const typed = await end();
  expect(typed.equals(empty)).toBe(true);
  await box.fill("");
  await search(page, "كتب");
  const counts = item(page, "كتب").locator(".tree .orb .root .count");
  const lines = await counts.evaluate((c) => {
    const r = document.createRange();
    r.selectNodeContents(c);
    return new Set([...r.getClientRects()].map((b) => Math.round(b.top))).size;
  });
  expect(lines).toBe(1);
});
