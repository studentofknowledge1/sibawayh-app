import { expect, test } from "@playwright/test";
import { item, openRoot, search, start, UI } from "./ui";

const fail = { status: 500, contentType: "application/json", body: '{"error":"down","message":"down"}' };

test("a failed status check is cleared once the API answers again", async ({ page }) => {
  let failures = 2;
  await page.route("**/v1/status", (r) => (failures-- > 0 ? r.fulfill(fail) : r.continue()));
  await page.goto(UI);
  await expect(page.getByRole("alert")).toContainText("down");
  await expect(page.getByRole("searchbox")).toBeEnabled({ timeout: 10_000 });
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a late failure of an earlier search does not overwrite the current one", async ({ page }) => {
  await start(page);
  let landed!: () => void;
  const late = new Promise<void>((res) => (landed = res));
  let release!: () => void;
  const held = new Promise<void>((res) => (release = res));
  const fattah = /\/v1\/lookup\?q=%D9%81%D8%AA%D8%AD/;
  await page.route(fattah, async (r) => {
    await held;
    await r.fulfill(fail);
    landed();
  });
  await search(page, "فتح");
  await search(page, "كتب");
  await expect(item(page, "كتب")).toBeVisible();
  const failed = page.waitForResponse(fattah);
  release();
  await late;
  // the page has read the whole late answer
  await (await failed).finished();
  await expect(item(page, "كتب")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a late failure of an earlier search's history save is dropped", async ({ page }) => {
  await start(page);
  let release!: () => void;
  const held = new Promise<void>((res) => (release = res));
  await page.route("**/v1/history", async (r) => {
    if (r.request().method() !== "POST" || r.request().postDataJSON().query !== "فتح") return r.continue();
    await held;
    await r.fulfill(fail);
  });
  await search(page, "فتح");
  await expect(item(page, "فتح")).toBeVisible();
  await search(page, "كتب");
  await expect(item(page, "كتب")).toBeVisible();
  const failed = page.waitForResponse((r) => r.url().endsWith("/v1/history") && r.status() === 500);
  release();
  await (await failed).finished();
  await expect(item(page, "كتب")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a failed history save is said apart; the lookup still shows", async ({ page }) => {
  await start(page);
  await page.route("**/v1/history", (r) => r.fulfill(fail));
  await search(page, "كتب");
  await expect(item(page, "كتب")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveText("لم يُحفظ البحث في السجل: down");
});

test("a page's tab names its book, volume and page, and follows the book as it turns", async ({ page }) => {
  await start(page);
  await search(page, "كتب");
  await item(page, "كتب").getByRole("button", { name: "معجم مقاييس اللغة ٥/١٥٨" }).click();
  const tab = page.getByRole("tab", { name: "معجم مقاييس اللغة ٥/١٥٨" });
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await page.getByRole("button", { name: "الصفحة التالية" }).click();
  await expect(page.getByRole("tab", { name: "معجم مقاييس اللغة ٥/١٥٩" })).toHaveAttribute("aria-selected", "true");
});

test("a misprint matched by the search is marked in the tree with its flag and the db's correction", async ({
  page,
}) => {
  await start(page);
  await search(page, "والكبة");
  const tree = await openRoot(item(page, "كتب"));
  const hit = tree.locator(".row", { has: page.getByRole("button", { name: /^والكبة بحثك/ }) });
  await expect(hit.locator(".flag")).toHaveText("تصحيف، صوابه: والكتبة");
});
