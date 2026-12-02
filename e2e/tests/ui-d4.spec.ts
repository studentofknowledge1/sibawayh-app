import { expect, test } from "@playwright/test";
import { arabicDigits, clipboard, item, openRoot, reach, saidCopied, search, start, wordNamed } from "./ui";

// a copy puts the text, then its book, volume and page on a line of their own, on the clipboard;
// from the Arabic interface, the volume and page in Arabic digits, as on the screen, the text as stored.

type Quote = { book: { title: string }; volume?: string | null; page?: string | null };
type Branch = { head: string; references: { quote: Quote }[] };
const at = (q: Quote) => arabicDigits(q.volume && q.page ? `${q.volume}/${q.page}` : q.page ? `ص ${q.page}` : "");
const cited = (text: string, quotes: Quote[]) =>
  [text, ...quotes.map((q) => `— ${q.book.title}${at(q) ? `، ${at(q)}` : ""}`)].join("\n");
/** A citation's place as the Arabic interface writes it: a volume and page, or a page, in Arabic digits only. */
const PLACE = /^([٠-٩]+\/[٠-٩]+|ص [٠-٩]+)$/;

test("copying a root's meaning on its card puts the meaning and each reference's book, volume and page on the clipboard", async ({
  page,
  request,
}) => {
  const copied = await clipboard(page);
  await start(page);
  const lookup = await (await request.get("/v1/lookup", { params: { q: "كتب" } })).json();
  const m: Branch = lookup.items[0].root_meanings[0];
  expect(m.references.length).toBeGreaterThan(0);
  await search(page, "كتب");
  const button = item(page, "كتب").getByRole("button", { name: `انسخ «${m.head}» مع مراجعه` });
  await button.click();
  await expect.poll(copied).toBe(
    cited(
      m.head,
      m.references.map((r) => r.quote),
    ),
  );
  // Maqāyīs' 5/158, as its reference button shows it
  expect(await copied()).toContain("\n— معجم مقاييس اللغة، ٥/١٥٨");
  await expect(item(page, "كتب").getByRole("button", { name: "معجم مقاييس اللغة ٥/١٥٨" })).toBeVisible();
  await saidCopied(page, button);
});

test("copying a meaning in the tree puts it with the book, volume and page of each of its references", async ({
  page,
}) => {
  const copied = await clipboard(page);
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "الكتاب", tree.getByRole("button", { name: wordNamed("الكتاب") }))).first().click();
  // معروف, from two books
  await tree.getByRole("button", { name: "انسخ «معروف» مع مراجعه" }).first().click();
  const lines = ((await expect.poll(copied).toBeTruthy(), await copied()) ?? "").split("\n");
  expect(lines[0]).toBe("معروف");
  expect(lines).toHaveLength(3);
  for (const l of lines.slice(1)) {
    expect(l).toMatch(/^— \S.*، /);
    expect(l.split("، ").at(-1)).toMatch(PLACE);
  }
});

test("a selection on a book page is copied with the page's book, volume and page; nothing selected, or a selection outside the page, is said", async ({
  page,
}) => {
  const copied = await clipboard(page);
  await start(page);
  await search(page, "كتب");
  const card = item(page, "كتب");
  await card.locator("button.ref").first().click();
  const tab = page.getByRole("tabpanel").filter({ has: page.locator(".page") });
  const title = await tab.locator("h2 bdi").first().textContent();
  const place = await tab.locator("h2 bdi").nth(2).textContent();
  expect(place).toMatch(PLACE);
  const copy = tab.getByRole("button", { name: "انسخ النص المحدّد مع مرجعه" });

  await copy.click();
  await expect(page.getByRole("status")).toHaveText("حدّد نصًا من الصفحة أولًا، ثم انسخه.");
  // a selection outside the page's text and footnotes (its heading) is not the page's quote
  await tab.locator("h2").evaluate((h) => getSelection()!.selectAllChildren(h));
  await copy.click();
  await expect(page.getByRole("status")).toHaveText("حدّد نصًا من الصفحة أولًا، ثم انسخه.");
  expect(await copied()).toBeUndefined();

  // the first words of the page's text, selected: drawn with the joiner, copied as the db has them
  const drawn = await tab.locator(".text").evaluate((el) => {
    const node = el.firstChild!;
    const range = document.createRange();
    range.setStart(node, 0);
    range.setEnd(node, Math.min(60, node.textContent!.length));
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(range);
    return range.toString().trim();
  });
  expect(drawn).toContain("\u034F");
  const quote = drawn.replaceAll("\u034F", "");
  await copy.click();
  await expect.poll(copied).toBe(`${quote}\n— ${title}، ${place}`);
  await saidCopied(page, copy);
});

test("the copy reaches the browser's own clipboard through the web Clipboard API", async ({
  page,
  context,
  browserName,
  request,
}) => {
  test.skip(browserName !== "chromium", "Playwright grants reading the clipboard in Chromium only");
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await start(page);
  const lookup = await (await request.get("/v1/lookup", { params: { q: "كتب" } })).json();
  const m: Branch = lookup.items[0].root_meanings[0];
  await search(page, "كتب");
  await item(page, "كتب")
    .getByRole("button", { name: `انسخ «${m.head}» مع مراجعه` })
    .click();
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe(
      cited(
        m.head,
        m.references.map((r) => r.quote),
      ),
    );
});

test("a right click on text selected on a book page, in its tab or its card, copies it, or with the page's citation; the keyboard opens it too, Escape closes it", async ({
  page,
}) => {
  const copied = await clipboard(page);
  await start(page);
  await search(page, "كتب");
  // the first words of a page's text, selected; their middle on screen; the quote as the db has it
  const select = (text: import("@playwright/test").Locator) =>
    text.evaluate((el) => {
      const node = el.firstChild!;
      const range = document.createRange();
      range.setStart(node, 0);
      range.setEnd(node, Math.min(60, node.textContent!.length));
      getSelection()!.removeAllRanges();
      getSelection()!.addRange(range);
      // in view: the card's text scrolled to its start, the window to the selection
      el.scrollTop = 0;
      scrollBy(0, range.getBoundingClientRect().top - innerHeight / 2);
      const r = range.getBoundingClientRect();
      return { quote: range.toString().trim().replaceAll("\u034F", ""), x: r.x + r.width / 2, y: r.y + r.height / 2 };
    });
  const menu = page.getByRole("menu", { name: "النص المحدّد" });

  // the tab
  await item(page, "كتب").locator("button.ref").first().click();
  const tab = page.getByRole("tabpanel").filter({ has: page.locator(".page") });
  const place = await tab.locator("h2 bdi").nth(2).textContent();
  expect(place).toMatch(PLACE);
  const cite = `— ${await tab.locator("h2 bdi").first().textContent()}، ${place}`;
  let s = await select(tab.locator(".text"));
  await page.mouse.click(s.x, s.y, { button: "right" });
  await expect(menu.getByRole("menuitem")).toHaveText(["نسخ", "نسخ مع المرجع"]);
  await expect(menu.getByRole("menuitem", { name: "نسخ", exact: true })).toBeFocused();
  const entry = (await menu.getByRole("menuitem", { name: "نسخ مع المرجع" }).boundingBox())!;
  await menu.getByRole("menuitem", { name: "نسخ مع المرجع" }).click();
  await expect.poll(copied).toBe(`${s.quote}\n${cite}`);
  await expect(menu).toHaveCount(0);
  // «نُسخ.» where the entry was, the menu gone
  const bubble = (await page.locator(".copied").boundingBox())!;
  expect(Math.min(Math.abs(bubble.y + bubble.height - entry.y), Math.abs(bubble.y - entry.y - entry.height))).toBeLessThan(12);
  await saidCopied(page);
  // by the keyboard: Shift+F10, the arrows, Enter; Escape closes it, nothing copied
  // selected again (WebKit clears the selection as the focus goes back)
  s = await select(tab.locator(".text"));
  await page.keyboard.press("Shift+F10");
  await expect(menu).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await page.keyboard.press("Shift+F10");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(menu.getByRole("menuitem", { name: "نسخ", exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(copied).toBe(s.quote);
  // nothing selected: the browser's own menu, not this one
  await page.evaluate(() => getSelection()!.removeAllRanges());
  await page.keyboard.press("Shift+F10");
  await expect(menu).toHaveCount(0);

  // the card beside the fan: its page's citation; Escape closes the menu, the card stays
  await page.getByRole("tab", { name: "المعجم", exact: true }).click();
  const tree = await openRoot(item(page, "كتب"));
  // الكُتَّابُ: the row والكُتَّابُ, its particle taken off
  await (await reach(tree, "الكُتَّابُ", tree.getByRole("button", { name: "الكُتَّابُ ٣ معانٍ", exact: true }))).click();
  await tree.getByRole("button", { name: new RegExp(`^سهمٌ صغير مُدوَّر الرأس`) }).first().click();
  await tree.locator(".arc button.ref").first().click();
  const card = tree.locator(".page-card");
  await expect(card.locator(".text")).toBeVisible();
  const at = (await card.locator("h3").innerText()).split("\n");
  expect(at[1]).toMatch(PLACE);
  s = await select(card.locator(".text"));
  await page.mouse.click(s.x, s.y, { button: "right" });
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(card).toBeVisible();
  s = await select(card.locator(".text"));
  await page.mouse.click(s.x, s.y, { button: "right" });
  await menu.getByRole("menuitem", { name: "نسخ مع المرجع" }).click();
  await expect.poll(copied).toBe(`${s.quote}\n— ${at[0]}، ${at[1]}`);
});

// «نُسخ.» fades out at the end of its time; where motion is reduced it is shown,
// then hidden, unfaded.
test("«نُسخ.» fades out, and only shows and hides where motion is reduced", async ({ page }) => {
  await clipboard(page);
  await start(page);
  await search(page, "كتب");
  const button = item(page, "كتب").getByRole("button", { name: /^انسخ «.*» مع مراجعه$/ }).first();
  const animation = () => page.locator(".copied").evaluate((b) => getComputedStyle(b).animationName);
  await button.click();
  expect(await animation()).not.toBe("none");
  await saidCopied(page, button);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await button.click();
  expect(await animation()).toBe("none");
  await saidCopied(page, button);
});

// the card's own button beside «افتح الصفحة في تبويب» copies its highlighted
// quote with the page's citation, as the other copies write it (lib/cite), and says «نُسخ.» beside it.
test("the page card's «انسخ النص مع مرجعه» copies the highlighted quote with its book, volume and page", async ({ page }) => {
  const copied = await clipboard(page);
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "الكُتَّابُ", tree.getByRole("button", { name: "الكُتَّابُ ٣ معانٍ", exact: true }))).click();
  // the meaning holding the reference: each card fans its own references out on the arc (as in ui-c-d1)
  const arrow = tree.getByRole("button", { name: new RegExp(`^سهمٌ صغير مُدوَّر الرأس`) });
  const ref = tree.getByRole("button", { name: "الصحاح تاج اللغة وصحاح العربية ١/٢٠٨" });
  await arrow.nth(0).click();
  await expect(arrow.nth(0)).toHaveAttribute("aria-expanded", "true");
  if ((await ref.count()) === 0) await arrow.nth(1).click();
  await ref.first().click();
  const card = tree.locator(".page-card");
  await expect(card.locator("mark")).toBeVisible();
  const open = card.getByRole("button", { name: "افتح الصفحة في تبويب" });
  const copy = card.getByRole("button", { name: "انسخ النص مع مرجعه" });
  // right after it in the card's footer (on the next line where the card is narrow), the same pill
  await expect(copy).toHaveClass((await open.getAttribute("class")) ?? "");
  expect(await open.evaluate((b) => b.nextElementSibling?.textContent)).toBe("انسخ النص مع مرجعه");
  // as the db gives it: the joiner drawn after a final haraka is on screen only
  const quote = (await card.locator("mark").textContent())!.replaceAll("\u034F", "");
  await copy.click();
  await expect.poll(copied).toBe(`${quote}\n— الصحاح تاج اللغة وصحاح العربية، ١/٢٠٨`);
  expect(quote).toContain("سهمٌ صغير");
  await saidCopied(page, copy);
});
