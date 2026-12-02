import { expect, test } from "@playwright/test";
import { untilReady } from "./ready";

// The first-run build of the test db, waited for once before every other project (playwright.config.ts); then
// the welcome marked as closed, as a reader past the first run has it: the tests of the welcome play
// a reader who has not closed it (`unwelcomed`, ui.ts).
test("the test db is built", async ({ request }) => {
  test.setTimeout(150_000);
  await untilReady(request);
  const welcomed = await request.post("/v1/settings", { data: { welcomed: true } });
  expect((await welcomed.json()).welcomed).toBe(true);
});
