import { expect, test } from "@playwright/test";
import { item, search, start } from "./ui";

// on the test db: a word typed with its attached particles that the lexicon
// does not have as typed answers as the word without them, the screen saying so; found as typed, or in no form, it
// says nothing of the kind (the English text: ui-settings.serial.spec.ts).

test.beforeEach(async ({ page }) => start(page));

/** The first matched word of `q`'s first item, as the API answers `q` typed. */
async function opening(request: import("@playwright/test").APIRequestContext, q: string): Promise<string> {
  const { items } = await (await request.get("/v1/lookup", { params: { q } })).json();
  return items[0].matched_words[0].form;
}

for (const [q, found] of [
  ["والمكتب", "المكتب"],
  ["للمكتب", "المكتب"],
  ["وبالكتاب", "الكتاب"],
]) {
  test(`${q}: not in the lexicon as typed, it says so and opens ${found} as if it had been typed`, async ({
    page,
    request,
  }) => {
    const form = await opening(request, found);
    await search(page, q);
    await expect(page.getByText(`لا توجد «${q}» في المعجم؛ هذه «${found}».`, { exact: true })).toBeVisible();
    // from there the word found opens as any search's: كتب's fan opened at its first matched word
    const card = item(page, "كتب");
    await expect(card.locator(".tree .orb.small button.word")).toHaveAccessibleName(
      new RegExp(`^${form} بحثك `),
    );
  });
}

test("والد and وَإِذَا, found as typed, say nothing of the kind; وززززز, in no form, is not found as typed", async ({
  page,
}) => {
  await search(page, "والد");
  await expect(item(page, "ولد")).toBeVisible();
  await expect(page.getByText(/في المعجم؛ هذه/)).toHaveCount(0);
  await search(page, "وَإِذَا");
  await expect(item(page, "إذا")).toBeVisible();
  await expect(page.getByText(/في المعجم؛ هذه/)).toHaveCount(0);
  await search(page, "وززززز");
  await expect(page.getByText("لا توجد «وززززز» في المعجم ولا في الكتب.", { exact: true })).toBeVisible();
});
