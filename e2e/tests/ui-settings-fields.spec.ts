import { expect, type Page, type Route, test } from "@playwright/test";
import { fromMenu, start } from "./ui";

// The loopback API in the settings: its switch and its port, in both languages; a
// port out of its bounds said in the field, not sent; a failed load of the settings said as such. Nothing here
// writes user.db: the e2e server is the loopback server itself (playwright.config.ts), so a change is answered here.

const api = `127.0.0.1:${process.env.E2E_PORT ?? 28471}`;
const port = Number(api.split(":")[1]);

/** The settings as the API holds them, with `change` applied over them. */
async function settings(page: Page, change: object = {}): Promise<object> {
  const now = await (await page.request.get(`http://${api}/v1/settings`)).json();
  return { ...now, ...change };
}

test("the settings show the loopback API's switch and port, as the API holds them, in Arabic and in English", async ({
  page,
}) => {
  await start(page);
  await fromMenu(page, "الإعدادات");
  const panel = page.getByRole("complementary", { name: "الإعدادات" });
  const group = panel.getByRole("group", { name: "الواجهة البرمجية للبرامج الأخرى على 127.0.0.1" });
  // the test's server is the loopback server, on
  await expect(group.getByRole("checkbox", { name: "مشغّلة" })).toBeChecked();
  await expect(group.getByRole("spinbutton", { name: "المنفذ" })).toHaveValue(String(port));
  await expect(group).toContainText(`http://127.0.0.1:${port}/v1`);

  // the English interface (the language answered here, user.db untouched)
  const english = await settings(page);
  (english as { interface: { language: string } }).interface.language = "en";
  await page.route("**/v1/settings", (r) => r.fulfill({ json: english }));
  await start(page);
  await fromMenu(page, "Settings");
  const en = page.getByRole("complementary", { name: "Settings" }).getByRole("group", {
    name: "The API for other programs on 127.0.0.1",
  });
  await expect(en.getByRole("checkbox", { name: "On" })).toBeChecked();
  await expect(en.getByRole("spinbutton", { name: "Port" })).toHaveValue(String(port));
});

test("switched off or moved in the settings, the change is sent as such and shown as the API answers", async ({
  page,
}) => {
  await start(page);
  await fromMenu(page, "الإعدادات");
  const group = page.getByRole("group", { name: /^الواجهة البرمجية/ });
  const sent: unknown[] = [];
  const answer = async (r: Route, loopback: object) => {
    sent.push(r.request().postDataJSON());
    await r.fulfill({ json: await settings(page, { loopback }) });
  };
  await page.route("**/v1/settings", (r) =>
    r.request().method() === "POST" ? answer(r, { enabled: false, port }) : r.continue(),
  );
  await group.getByRole("checkbox", { name: "مشغّلة" }).uncheck();
  await expect(group.getByRole("checkbox", { name: "مشغّلة" })).not.toBeChecked();
  await expect(group).not.toContainText("http://127.0.0.1");
  expect(sent).toEqual([{ loopback: { enabled: false } }]);

  // a port the API cannot take (in use: its 409) is said as such, without the API's English, and the field shows the
  // port as it stays
  await page.unroute("**/v1/settings");
  await page.route("**/v1/settings", (r) => {
    sent.push(r.request().postDataJSON());
    return r.fulfill({ status: 409, json: { error: "conflict", message: "port 28500 is in use" } });
  });
  const field = group.getByRole("spinbutton", { name: "المنفذ" });
  await field.fill("28500");
  await field.press("Enter");
  await expect(page.getByRole("alert")).toHaveText("لم تُحفظ الإعدادات: المنفذ ٢٨٥٠٠ يستعمله برنامج آخر");
  await expect(field).toHaveValue(String(port));
  expect(sent.at(-1)).toEqual({ loopback: { port: 28500 } });
});

test("a port out of 1-65535, or not whole, is said in the field and not sent", async ({ page }) => {
  await start(page);
  await fromMenu(page, "الإعدادات");
  const field = page.getByRole("spinbutton", { name: "المنفذ" });
  const posts: string[] = [];
  page.on("request", (r) => r.method() === "POST" && posts.push(r.url()));
  for (const bad of ["0", "65536", "80.5", ""]) {
    await field.fill(bad);
    await field.press("Enter");
    await expect(page.getByRole("alert")).toHaveText("المنفذ عدد صحيح من ١ إلى ٦٥٥٣٥.");
    await expect(field).toHaveValue(String(port));
    await expect(field).toHaveAttribute("aria-invalid", "true");
  }
  expect(posts).toEqual([]);
});

test("settings that fail to load are said so, in the interface's language", async ({ page }) => {
  await page.route("**/v1/settings", (r) => r.fulfill({ status: 500, contentType: "text/plain", body: "" }));
  await start(page);
  await expect(page.getByRole("alert")).toHaveText("تعذّر تحميل الإعدادات: أجاب التطبيق بخطأ (Internal Server Error)");
});

test("settings that get no answer at all are said so, without the browser's English («Failed to fetch»)", async ({ page }) => {
  await page.route("**/v1/settings", (r) => r.abort("connectionrefused"));
  await start(page);
  await expect(page.getByRole("alert")).toHaveText("تعذّر تحميل الإعدادات: لم يُجب التطبيق");
});
