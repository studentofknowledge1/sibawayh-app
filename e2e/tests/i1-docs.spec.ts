import { expect, test, type Page } from "@playwright/test";
import { KTB, untilReady } from "./ready";

// /docs shows the Swagger page of every route, with no network, and its Execute runs the
// request against the API (a repeated operationId would leave Execute spinning)

/** Every request the page makes that leaves 127.0.0.1 is aborted and kept. */
async function offline(page: Page): Promise<string[]> {
  const outside: string[] = [];
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === "127.0.0.1" || url.protocol === "data:" || url.protocol === "blob:") {
      return route.continue();
    }
    outside.push(route.request().url());
    return route.abort();
  });
  return outside;
}

test.beforeAll(async ({ request }) => untilReady(request));

test("/docs lists every route, with no request outside 127.0.0.1", async ({ page }) => {
  const outside = await offline(page);
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/docs/");
  for (const [method, path] of [
    ["GET", "/v1/status"],
    ["GET", "/v1/trail"],
    ["GET", "/v1/items/{id}"],
    ["GET", "/v1/items/{id}/words"],
    ["GET", "/v1/words/{id}"],
    ["GET", "/v1/books"],
    ["GET", "/v1/books/{book}/pages/{page}"],
    ["GET", "/v1/books/{book}/hits"],
    ["GET", "/v1/lookup"],
    ["GET", "/v1/settings"],
    ["POST", "/v1/settings"],
    ["GET", "/v1/translations"],
    ["POST", "/v1/translations"],
    ["POST", "/v1/translations/delete"],
    ["POST", "/v1/translations/translated"],
    ["GET", "/v1/history"],
    ["POST", "/v1/history"],
    ["POST", "/v1/history/clear"],
    ["GET", "/v1/bookmarks"],
    ["POST", "/v1/bookmarks"],
    ["POST", "/v1/bookmarks/delete"],
    ["GET", "/v1/export"],
    ["POST", "/v1/import"],
  ]) {
    await expect(page.locator(".opblock", { hasText: method }).filter({ hasText: path }).first()).toBeVisible();
  }
  await expect(page.locator(".opblock")).toHaveCount(23);
  expect(outside).toEqual([]);
  expect(errors).toEqual([]);
});

/** Opens an operation of the Swagger page, presses "Try it out", lets `fill` set its inputs, presses Execute, and
 * returns the operation's block. */
async function execute(page: Page, operationId: string, fill: (op: ReturnType<Page["locator"]>) => Promise<void>) {
  const op = page.locator(`[id$="-${operationId}"]`);
  await op.locator(".opblock-summary-control").click();
  await op.getByRole("button", { name: "Try it out" }).click();
  await fill(op);
  await op.getByRole("button", { name: "Execute" }).click();
  return op;
}

test("Swagger's Execute runs GET /v1/status, GET /v1/items/{id} and POST /v1/settings", async ({ page }) => {
  const outside = await offline(page);
  await page.goto("/docs/");

  let op = await execute(page, "get_status", async () => {});
  await expect(op.locator(".live-responses-table tbody .response-col_status")).toHaveText("200");
  await expect(op.locator(".live-responses-table tbody .response-col_description")).toContainText('"state": "ready"');

  op = await execute(page, "get_item", async (op) => {
    await op.getByPlaceholder("id").fill(KTB);
  });
  await expect(op.locator(".live-responses-table tbody .response-col_status")).toHaveText("200");
  const body = op.locator(".live-responses-table tbody .response-col_description");
  await expect(body).toContainText(`"id": "${KTB}"`);
  // Arabic compared NFC
  expect((await body.innerText()).normalize("NFC")).toContain('"display": "كتب"'.normalize("NFC"));

  // an empty change: nothing changes (the server under test stays where it is), and the write is answered
  op = await execute(page, "set_settings", async (op) => {
    await op.locator("textarea.body-param__text").fill("{}");
  });
  await expect(op.locator(".live-responses-table tbody .response-col_status")).toHaveText("200");
  await expect(op.locator(".live-responses-table tbody .response-col_description")).toContainText('"enabled": true');

  expect(outside).toEqual([]);
});
