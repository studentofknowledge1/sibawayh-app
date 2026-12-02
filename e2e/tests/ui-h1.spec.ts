import { expect, test } from "@playwright/test";
import { fromMenu, clipboard, item, saidCopied, search, start } from "./ui";

// "report a problem" shows the trail as the API gives it, ready to copy, with how to report it.

test("«report a problem» shows the trail: the last calls with this lookup, the version and the dbs' sha256s; it copies; nothing from user.db, no GitHub button", async ({
  page,
}) => {
  const copied = await clipboard(page);
  await start(page);
  await search(page, "كتب");
  await expect(item(page, "كتب")).toBeVisible();
  await fromMenu(page, "أبلغ عن مشكلة");
  const panel = page.getByRole("complementary", { name: "أبلغ عن مشكلة" });
  await expect(panel).toContainText("GitHub");
  const shown = panel.getByLabel("السجل التقني");
  await expect(shown).toBeVisible();
  const trail = JSON.parse((await shown.textContent()) ?? "") as { version: string; dbs: { name: string; sha256: string }[]; calls: string[] };
  expect(trail.version).toMatch(/^\d+\.\d+\.\d+/);
  expect(trail.dbs.map((d) => d.name).sort()).toEqual(["books.db", "lexicon.db"]);
  for (const d of trail.dbs) expect(d.sha256).toMatch(/^[0-9a-f]{64}$/);
  expect(trail.calls).toContain(`/v1/lookup?q=${encodeURIComponent("كتب")}`);
  // the history save of that lookup, and every other route of user.db, are not in it
  for (const c of trail.calls) expect(c).not.toMatch(/^\/v1\/(history|bookmarks|translations|settings|export|import)/);

  const copy = panel.getByRole("button", { name: "انسخ السجل التقني" });
  await copy.click();
  await expect.poll(copied).toBe(await shown.textContent());
  await saidCopied(page, copy);
  await expect(panel.getByRole("link")).toHaveCount(0);
  await expect(panel.getByRole("button", { name: /github/i })).toHaveCount(0);
});
