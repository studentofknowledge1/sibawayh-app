import { expect, test } from "@playwright/test";
import { item, search, start } from "./ui";

test("typing shows no list and looks nothing up; Enter looks up what was typed and records it in the history", async ({
  page,
  request,
}) => {
  await start(page);
  const lookups: string[] = [];
  page.on("request", (r) => {
    if (r.url().includes("/v1/lookup")) lookups.push(r.url());
  });
  const box = page.getByRole("searchbox");
  await box.pressSequentially("بصم", { delay: 50 });
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(box).not.toHaveAttribute("list");
  expect(lookups).toEqual([]);
  await box.press("Enter");
  await expect(item(page, "بصم")).toBeVisible();
  expect(lookups).toHaveLength(1);
  await expect
    .poll(async () => ((await (await request.get("/v1/history")).json()) as { query: string }[]).map((h) => h.query))
    .toContain("بصم");
});
