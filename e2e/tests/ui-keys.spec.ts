import { expect, type Page, test } from "@playwright/test";
import { item, openRoot, search, start, turnTo } from "./ui";

// The keys and the focus: the fan's arc is one Tab stop; the menu folds when the focus leaves it, a
// panel opened takes the focus and gives it back when closed, Escape closes it, a tab closed gives it to its
// neighbour.

/** Where the focus is: in the arc, its item's index, and its accessible name. */
const focus = (page: Page) =>
  page.evaluate(() => {
    const a = document.activeElement as HTMLElement | null;
    return {
      arc: !!a?.closest(".arc"),
      index: a?.closest<HTMLElement>("[data-index]")?.dataset.index,
      name: a?.getAttribute("aria-label") ?? a?.textContent?.trim() ?? "",
    };
  });

test("4.3 the words' arc is one Tab stop: the arrows move along it, and across a word to its «+» and «☆»", async ({ page }) => {
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  // the root's last action, then the arc: one Tab in, one Tab out (كتب's 412 words: 1,239 Tabs before)
  await tree.locator(".orb .actions button").last().focus();
  await page.keyboard.press("Tab");
  const into = await focus(page);
  expect(into.arc).toBe(true);
  await expect(tree.locator(".arc [tabindex='0']")).toHaveCount(1);
  await page.keyboard.press("Tab");
  expect((await focus(page)).arc).toBe(false);
  await page.keyboard.press("Shift+Tab");
  expect(await focus(page)).toEqual(into);

  // along: the next word, the only one in the Tab order now
  await page.keyboard.press("ArrowDown");
  const next = await focus(page);
  expect(Number(next.index)).toBe(Number(into.index) + 1);
  await expect(tree.locator(".arc [tabindex='0']")).toHaveCount(1);
  // across, towards the line's end (the left, right-to-left): its «+», its «☆», and back
  const word = next.name;
  await page.keyboard.press("ArrowLeft");
  expect((await focus(page)).name).toMatch(/^ترجمات الكلمة «/);
  await page.keyboard.press("ArrowLeft");
  expect((await focus(page)).name).toMatch(/^ضع علامة على الكلمة «/);
  await page.keyboard.press("ArrowLeft"); // the row's last: stays
  expect((await focus(page)).name).toMatch(/^ضع علامة على الكلمة «/);
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  expect(await focus(page)).toEqual(next);
  expect(next.name).toBe(word);
  // Home and End: the arc's first and last
  await page.keyboard.press("End");
  expect(Number((await focus(page)).index)).toBe(411);
  await page.keyboard.press("Home");
  expect((await focus(page)).index).toBe("0");
});

test("4.3 Tab comes into the words' arc at its middle, turned or not; a word's cards are one Tab stop too, the arrows along them", async ({
  page,
}) => {
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  const arc = tree.locator(".arc");
  for (const to of [undefined, 10]) {
    if (to !== undefined) await turnTo(tree, to);
    await tree.locator(".orb .actions button").last().focus();
    await page.keyboard.press("Tab");
    expect((await focus(page)).index).toBe(await arc.getAttribute("data-at"));
  }

  await tree.locator(".arc button.word:enabled").first().click();
  const cards = tree.locator(".cards");
  await expect(cards.locator(".card").nth(1)).toBeVisible();
  await expect(cards.locator("[tabindex='0']")).toHaveCount(1);
  // from the word's orb and its actions: the first card, then out of the cards
  await tree.locator(".orb.small .actions button").last().focus();
  await page.keyboard.press("Tab");
  await expect(cards.locator(".card button.node").first()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  const second = cards.locator(".card button.node").nth(1);
  await expect(second).toBeFocused();
  await expect(cards.locator("[tabindex='0']")).toHaveCount(1);
  await page.keyboard.press("ArrowLeft"); // across: its copy
  await expect(cards.locator(".card").nth(1).locator(".extras button").first()).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(second).toBeFocused();
  await page.keyboard.press("End");
  await expect(cards.locator(".card button.node").last()).toBeFocused();
  await page.keyboard.press("Home");
  await expect(cards.locator(".card button.node").first()).toBeFocused();
  // opened, its references fan out: one Tab from it to them
  await page.keyboard.press("Enter");
  await expect(tree.locator(".arc button.ref").first()).toBeVisible();
  await page.keyboard.press("Tab");
  expect((await focus(page)).arc).toBe(true);
  await page.keyboard.press("Shift+Tab");
  await expect(cards.locator(".card button.node").first()).toBeFocused();
});

test("4.15 the menu folds when the focus leaves it, by Tab past its last entry or Shift+Tab before its button", async ({
  page,
}) => {
  await start(page);
  const gear = page.getByRole("button", { name: "القائمة", exact: true });
  const entries = page.locator(".menu button");
  await gear.focus();
  await page.keyboard.press("Enter");
  await expect(entries).toHaveCount(7);
  for (let i = 0; i < 7; i++) await page.keyboard.press("Tab");
  await expect(entries.last()).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(gear).toHaveAttribute("aria-expanded", "false");
  await expect(entries).toHaveCount(0);

  await gear.focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Shift+Tab");
  await expect(gear).toBeFocused();
  await expect(gear).toHaveAttribute("aria-expanded", "true"); // the gear is the menu's own
  await page.keyboard.press("Shift+Tab");
  await expect(gear).toHaveAttribute("aria-expanded", "false");
});

test("4.15 a panel opened takes the focus; Escape closes it and gives the focus back to the gear, or the «+» that opened it", async ({
  page,
}) => {
  await start(page);
  const gear = page.getByRole("button", { name: "القائمة", exact: true });
  for (const name of ["الإعدادات", "السجل", "العلامات", "الترجمات", "بياناتي", "أبلغ عن مشكلة"]) {
    await gear.focus();
    await page.keyboard.press("Enter");
    await page.locator(".menu").getByRole("button", { name, exact: true }).press("Enter");
    const panel = page.getByRole("complementary", { name });
    await expect(panel.getByRole("heading", { name })).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Escape");
    await expect(panel).toHaveCount(0);
    await expect(gear).toBeFocused();
  }
  // by its button too, the focus back where it was
  await search(page, "كتب");
  const plus = item(page, "كتب").getByRole("button", { name: "ترجمات «كتب»" });
  await plus.press("Enter");
  const panel = page.getByRole("complementary", { name: "ترجمات «كتب»" });
  await expect(panel.getByRole("heading")).toBeFocused();
  await panel.getByRole("button", { name: "أغلق" }).click();
  await expect(panel).toHaveCount(0);
  await expect(plus).toBeFocused();
});

test("4.15 a tab closed gives the focus to the tab shown in its place", async ({ page }) => {
  await start(page);
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  await expect(page.getByRole("tab", { name: "المكتبة", selected: true })).toBeVisible();
  await page.locator(".tab.on .close").press("Enter");
  await expect(page.getByRole("tab", { name: "المعجم", exact: true })).toBeFocused();
  await expect(page.getByRole("tab", { name: "المعجم", exact: true })).toHaveAttribute("aria-selected", "true");
});
