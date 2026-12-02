import { expect, test, type Route } from "@playwright/test";
import { UI, unwelcomed } from "./ui";

// The first run's screens: the test server's build is over before the tests, so the build is
// played by answering `/v1/status` as the API does while it builds, until the test lets the real answer through; the
// first run's reader has not closed the welcome yet (`unwelcomed`).

test("the first run names each step and its progress, welcomes in a few screens, and ends with the search field ready", async ({
  page,
}) => {
  const closed = await unwelcomed(page);
  let progress: { step: string; done: number; total: number } | null = { step: "decompress", done: 1, total: 2 };
  await page.route("**/v1/status", (r: Route) =>
    progress
      ? r.fulfill({ json: { version: "0.1.0", state: "building", progress, error: null } })
      : r.continue(),
  );
  await page.goto(UI);
  const box = page.getByRole("searchbox");
  for (const [step, name] of [
    ["decompress", "فكّ الضغط"],
    ["indexes", "بناء الفهارس"],
    ["search", "بناء البحث"],
    ["ids", "بناء فهرس المواد والكلمات"],
  ]) {
    progress = { step, done: 1, total: 2 };
    const bar = page.getByRole("progressbar", { name });
    await expect(bar).toHaveAttribute("value", "1");
    await expect(bar).toHaveAttribute("max", "2");
    await expect(page.getByText(`يجهّز التطبيق بياناته: ${name} (١/٢)`)).toBeVisible();
    await expect(box).toBeDisabled();
  }

  // the welcome, a screen at a time, during the build and after it
  const welcome = page.getByRole("region", { name: "موسوعة سيبويه للعربية الفصحى" });
  await expect(welcome).toBeVisible();
  await expect(page).toHaveTitle("موسوعة سيبويه للعربية الفصحى");
  // its step, and its numbers, in Arabic digits
  const step = page.getByRole("navigation", { name: "الترحيب" }).locator(".step");
  await expect(step).toHaveText("١ من ٣");
  // the app's name, its line, then what it is for: the time it spares, then its faithfulness
  await expect(welcome.locator(".subtitle")).toHaveText("أمهات كتب اللغة بنصوص أصحابها، وكل معنى إلى صفحته");
  await expect(welcome.locator("p:not(.subtitle)").first()).toContainText("من الكلمة إلى معناها مباشرة");
  await expect(welcome).toContainText("حتى ما فيه تصحيف أو خطأ طباعي");
  await expect(welcome.getByRole("button", { name: "السابق" })).toBeDisabled();
  await welcome.getByRole("button", { name: "التالي" }).click();
  await expect(page.getByRole("heading", { name: "من الكلمة إلى الصفحة" })).toBeVisible();
  await expect(step).toHaveText("٢ من ٣");
  // the region is named by the screen's heading: the second's now
  await expect(page.getByRole("region", { name: "من الكلمة إلى الصفحة" })).toContainText("في ٨٥ ألف صفحة");

  progress = null;
  await expect(box).toBeEnabled();
  await expect(page.getByRole("progressbar")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "من الكلمة إلى الصفحة" })).toBeVisible();
  await page.getByRole("button", { name: "التالي" }).click();
  await expect(page.getByRole("heading", { name: "معجمك أنت" })).toBeVisible();
  await expect(step).toHaveText("٣ من ٣");
  await expect(page.getByRole("button", { name: "التالي" })).toHaveCount(0);
  await page.getByRole("button", { name: "ابدأ" }).click();
  await expect(page.getByRole("heading", { name: "معجمك أنت" })).toHaveCount(0);
  await expect(box).toBeFocused();
  // closed: kept in user.db
  expect(closed()).toBe(true);
});

// the release app showed the welcome on every start, as every launch answers `building` until
// it has checked and opened its data. Once closed, it never shows again, even on a launch that is building.
test("the welcome closed once never shows again: the next start, while the data is checked, shows none", async ({ page }) => {
  const closed = await unwelcomed(page);
  let building = true;
  await page.route("**/v1/status", (r: Route) =>
    building ? r.fulfill({ json: { version: "0.1.0", state: "building", progress: null, error: null } }) : r.continue(),
  );
  await page.goto(UI);
  // the welcome, whichever screen it shows (the region is named by its heading)
  const welcome = page.locator("section.welcome");
  await expect(page.getByRole("region", { name: "موسوعة سيبويه للعربية الفصحى" })).toBeVisible();
  for (let i = 0; i < 2; i++) await welcome.getByRole("button", { name: "التالي" }).click();
  await welcome.getByRole("button", { name: "ابدأ" }).click();
  await expect(welcome).toHaveCount(0);
  expect(closed()).toBe(true);

  // the second start: the settings as user.db keeps them, the launch still building
  const settings = page.waitForResponse((r) => r.url().endsWith("/v1/settings"));
  await page.reload();
  expect((await settings).ok()).toBe(true);
  expect((await (await page.request.get("/v1/settings")).json()).welcomed, "in user.db").toBe(true);
  await expect(page.getByText("يجهّز التطبيق بياناته")).toBeVisible();
  await expect(page.getByRole("button", { name: "ابحث" })).toBeDisabled();
  await expect(welcome).toHaveCount(0);
  building = false;
  await expect(page.getByRole("searchbox")).toBeFocused({ timeout: 10_000 });
  await expect(welcome).toHaveCount(0);
});

test("a launch on built data shows no welcome; the search field is ready at once", async ({ page }) => {
  await page.goto(UI);
  const box = page.getByRole("searchbox");
  await expect(box).toBeFocused({ timeout: 10_000 });
  await expect(page.getByRole("heading", { name: "موسوعة سيبويه للعربية الفصحى" })).toHaveCount(0);
  await expect(page.getByRole("progressbar")).toHaveCount(0);
});
