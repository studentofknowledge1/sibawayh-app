import { expect, type Locator, type Page, test } from "@playwright/test";
import { ar, arabic, everyRow, item, search, start, turnTo } from "./ui";

/** Clicks a root in the page (no scrolling by Playwright first) and gives the milliseconds from the click to its
 * words on screen: the call and the drawing, up to the frame that shows them, and the window's scroll before. */
const opening = (card: Locator): Promise<{ ms: number; before: number }> =>
  card.locator(".tree").evaluate(
    (tree) =>
      new Promise((done) => {
        const before = window.scrollY;
        const t0 = performance.now();
        tree.querySelector<HTMLButtonElement>(".root")!.click();
        const poll = () =>
          tree.querySelector("button.word")
            ? done({ ms: performance.now() - t0, before })
            : requestAnimationFrame(poll);
        requestAnimationFrame(poll);
      }),
  );

async function card(page: Page, q: string, root: string): Promise<Locator> {
  await search(page, q);
  const c = item(page, root);
  await expect(c.locator(".tree .root")).toBeVisible();
  return c;
}

test.beforeEach(async ({ page }) => start(page));

// روح is the test db's largest root (1,098 rows); عرض is not in it, and the full data is not served to the tests
test("12.3 opening روح, the largest root, shows its branches in < 300 ms; its last row is reached by scrolling", async ({
  page,
  request,
}) => {
  const roh = await card(page, "روح", "روح");
  const { ms } = await opening(roh);
  const call = await page.evaluate(() =>
    performance
      .getEntriesByType("resource")
      .filter((e) => e.name.endsWith("/words"))
      .map((e) => e.duration),
  );
  console.log(`opening روح: ${ms.toFixed(0)} ms, the call ${call.map((d) => d.toFixed(0))} ms`);
  expect(ms).toBeLessThan(300);
  // every row stays reachable: the root's last word, drawn once the window is scrolled to the tree's end
  const { items } = await (await request.get("/v1/lookup", { params: { q: "روح" } })).json();
  const id = items.find((i: { display: string }) => i.display === "روح").id;
  const { words } = await (await request.get(`/v1/items/${id}/words`)).json();
  expect(words.length).toBe(1098);
  const tree = roh.locator(".tree");
  // only the words on the arc are drawn
  expect(await tree.locator(".arc .row").count()).toBeLessThan(60);
  await turnTo(tree, 1097);
  await expect(tree.locator(".arc")).toHaveAttribute("data-at", "1097");
  const last = tree.locator(".arc button.word").last();
  await last.scrollIntoViewIfNeeded();
  await expect(last).toBeInViewport();
  await expect(last.locator(".ar")).toHaveText(ar(words.filter((w: { meanings: number }) => w.meanings === 0).at(-1).form));
});

/** The arc's middle: the item there sits at the stage's middle. */
const middle = async (card: Locator, target: Locator): Promise<number> => {
  const stage = (await card.locator(".stage").boundingBox())!;
  const box = (await target.boundingBox())!;
  return Math.abs(box.y + box.height / 2 - (stage.y + stage.height / 2));
};

test("4.3 a root opens scrolled to its first searched word that opens", async ({
  page,
}) => {
  // أبا: in أبو, the rows it matches open (to their meanings, or with none to their attestations); the shut
  // rows of أبب, below, are not turned to
  const abu = await card(page, "أبا", "أبو");
  await opening(abu);
  const hits = abu.locator("button.word:has(.searched)");
  const target = hits.and(page.locator(":enabled")).first();
  await expect(target).toBeInViewport();
  // in the middle of the arc
  await expect.poll(() => middle(abu, target)).toBeLessThan(18);
  const at = Number(await abu.locator(".arc").getAttribute("data-at"));
  // it is the first searched row that opens; the shut ones are not turned to
  const hit = (
    await everyRow(abu.locator(".tree"), (r) =>
      r.querySelector("button.word .searched") ? [Number(r.dataset.index), r.querySelector("button")!.disabled] : null,
    )
  ).filter((s) => s !== null) as [number, boolean][];
  expect(hit.find(([, shut]) => !shut)?.[0]).toBe(at);
});

test("a searched word with nothing opens alone; back to its root's words, nothing scrolls", async ({ page }) => {
  // أبا: in أبب, every row it matches has no meaning, no attestation and no link: the first opens alone
  const abb = await card(page, "أبا", "أبب");
  await expect(abb.locator(".orb.small button.word.hit")).toBeVisible();
  await expect(abb.getByText(arabic.noMeaning, { exact: true })).toBeVisible();
  // its orb in view, as a reader clicks it (going back, the opened word takes the focus: an orb out of view would come)
  await abb.locator(".tree button.root").scrollIntoViewIfNeeded();
  const { before } = await opening(abb);
  // the searched words open on the arc, the opened one in its middle
  await expect(abb.locator(".arc button.word:has(.searched)").first()).toBeEnabled();
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  expect(await page.evaluate(() => window.scrollY)).toBe(before);
  const at = await abb.locator(".arc").getAttribute("data-at");
  await expect(abb.locator(`.arc [data-index="${at}"] button.word.hit`)).toBeVisible();
});
