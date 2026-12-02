import { expect, test } from "@playwright/test";
import { ar, arabicDigits, item, menu, search, start } from "./ui";

// the library button opens a page listing every book of books.db in two groups by its kind; one opens in a
// tab at its first page, read on as a book. The other top-bar entries sit in one menu under a gear; the library and the
// theme stay apart.

test("4.15 the library is a page of its own listing books.db's 38 books by kind; one opens in a tab at its first page, and turns", async ({
  page,
  request,
}) => {
  const books = (await (await request.get("/v1/books")).json()) as {
    book: { name: string; title: string };
    kind: string;
    first_page: number | null;
  }[];
  expect(books).toHaveLength(38);
  const dictionaries = books.filter((b) => b.kind === "main" || b.kind === "words");
  const gharib = books.filter((b) => b.kind === "gharib" || b.kind === "quran-hadith");
  expect([dictionaries.length, gharib.length]).toEqual([18, 20]);
  // a book whose next page the test db holds (it holds a few pages of each)
  let first: (typeof books)[number] | undefined;
  for (const b of books) {
    if (b.first_page == null) continue;
    const p = await (await request.get(`/v1/books/${b.book.name}/pages/${b.first_page}`)).json();
    if (p.next != null && (await request.get(`/v1/books/${b.book.name}/pages/${p.next}`)).ok()) {
      first = b;
      break;
    }
  }
  expect(first).toBeDefined();
  await start(page);
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  const library = page.getByRole("region", { name: "المكتبة" });
  await expect(page.getByRole("tab", { name: "المكتبة", selected: true })).toBeVisible();
  // the dictionaries, then the gharib books, by books.db's kind, each in the API's order (books.db's), each heading with
  // its count in Arabic digits
  await expect(library.getByRole("heading", { level: 3 })).toHaveText([
    "المعاجم (١٨)",
    "كتب الغريب والمعاني (القرآن والحديث) (٢٠)",
  ]);
  const shelf = (name: string) => library.getByRole("list", { name });
  await expect(shelf("المعاجم").locator(".title")).toHaveText(dictionaries.map((b) => ar(b.book.title)));
  await expect(shelf("كتب الغريب والمعاني (القرآن والحديث)").locator(".title")).toHaveText(gharib.map((b) => ar(b.book.title)));
  await library
    .getByRole("button", { name: new RegExp(`^${first!.book.title}`) })
    .first()
    .click();
  const tab = page.getByRole("tab", { selected: true });
  await expect(tab).toContainText(ar(first!.book.title));
  const shown = page.locator("section.page:visible");
  await expect(shown.locator(".text")).toBeVisible();
  // its first page: no previous page; the next turns the book
  await expect(shown.getByRole("button", { name: "الصفحة السابقة" })).toBeDisabled();
  const heading = await shown.getByRole("heading").textContent();
  await shown.getByRole("button", { name: "الصفحة التالية" }).click();
  await expect(shown.getByRole("heading")).not.toHaveText(heading!);
  // the library stays in its tab; its button shows it again
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  await expect(library).toBeVisible();
});

// a book clicked again shows the tab already open on its page, no second tab
test("a book clicked again in the library shows its tab already open, no second tab", async ({ page, request }) => {
  const books = (await (await request.get("/v1/books")).json()) as {
    book: { title: string };
    first_page: number | null;
  }[];
  const book = books.find((b) => b.first_page != null)!;
  await start(page);
  const open = async () => {
    await page.getByRole("button", { name: "المكتبة", exact: true }).click();
    await page
      .getByRole("region", { name: "المكتبة" })
      .getByRole("button", { name: new RegExp(`^${book.book.title}`) })
      .first()
      .click();
    await expect(page.getByRole("tab", { selected: true })).toContainText(ar(book.book.title));
  };
  await open();
  const tabs = await page.getByRole("tab").count();
  await open();
  await expect(page.getByRole("tab")).toHaveCount(tabs);
});

// each book's author is followed by the author's year of death as books.db holds it, in Arabic
// digits, the name right-to-left; a book with none shows its authors alone; the year is in the book's name (the
// English interface's: ui-settings.serial.spec.ts)
test("each author is followed by the year of death in Arabic digits: ابن منظور (ت ٧١١ هـ); تجديد الصحاح's authors alone", async ({
  page,
  request,
}) => {
  const books = (await (await request.get("/v1/books")).json()) as {
    book: { author: string };
    kind: string;
    death: number | null;
  }[];
  await start(page);
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  const library = page.getByRole("region", { name: "المكتبة" });
  const lisan = library.getByRole("button", { name: "لسان العرب ابن منظور (ت ٧١١ هـ)", exact: true });
  await expect(lisan.locator(".author")).toHaveText("ابن منظور (ت ٧١١ هـ)");
  await expect(lisan.locator(".author")).toHaveCSS("direction", "rtl");
  const name = lisan.locator(".author bdi");
  await expect(name).toHaveText("ابن منظور");
  await expect(name).toHaveAttribute("dir", "rtl");
  await expect(name).toHaveAttribute("lang", "ar");
  const tajdid = library.getByRole("button", { name: "تجديد الصحاح نديم مرعشلي وأسامة مرعشلي", exact: true });
  await expect(tajdid.locator(".author")).toHaveText("نديم مرعشلي وأسامة مرعشلي");
  // every book so, shelf by shelf: its author, then the year where books.db holds one
  const line = (b: (typeof books)[number]) =>
    b.death == null ? ar(b.book.author) : `${ar(b.book.author)} (ت ${arabicDigits(b.death)} هـ)`;
  const of = (kinds: string[]) => books.filter((b) => kinds.includes(b.kind)).map(line);
  await expect(library.locator(".author")).toHaveText([...of(["main", "words"]), ...of(["gharib", "quran-hadith"])]);
});

test("4.15 the menu folds the panels and the language under a gear, by the keys; the library and the theme stay apart", async ({
  page,
}) => {
  await start(page);
  const bar = page.getByRole("banner");
  const gear = bar.getByRole("button", { name: "القائمة", exact: true });
  // shut: only the library, the menu and the theme in the bar's navigation, each drawn (the theme's, from the light
  // theme, the reading theme's book)
  await expect(bar.getByRole("navigation").getByRole("button")).toHaveText(["", "", ""]);
  await expect(bar.getByRole("button", { name: "المكتبة", exact: true })).not.toHaveAttribute("aria-expanded");
  await expect(bar.getByRole("button", { name: "وضع القراءة" })).toBeVisible();
  await expect(bar.getByRole("button", { name: "السجل", exact: true })).toHaveCount(0);
  await gear.focus();
  await page.keyboard.press("Enter");
  await expect(gear).toHaveAttribute("aria-expanded", "true");
  const entries = bar.getByRole("list", { name: "القائمة" }).getByRole("button");
  await expect(entries).toHaveText([
    "الإعدادات",
    "السجل",
    "العلامات",
    "الترجمات",
    "بياناتي",
    "أبلغ عن مشكلة",
    "English",
  ]);
  // Tab walks its entries; Escape closes it and gives the focus back to the gear
  await page.keyboard.press("Tab");
  await expect(entries.first()).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(entries.nth(1)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(gear).toHaveAttribute("aria-expanded", "false");
  await expect(gear).toBeFocused();
  // an entry opens its panel and folds the menu
  await page.keyboard.press("Space");
  await entries.nth(1).click();
  await expect(page.getByRole("complementary", { name: "السجل" })).toBeVisible();
  await expect(gear).toHaveAttribute("aria-expanded", "false");
  // a click outside folds it too
  await menu(page);
  await page.locator("main").click({ position: { x: 5, y: 5 } });
  await expect(gear).toHaveAttribute("aria-expanded", "false");
});

test("a book page's actions sit in a row right above its text, from its start edge, in both directions", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await start(page);
  for (const lang of ["ar", "en"]) {
    if (lang === "en") await page.evaluate(() => (document.documentElement.dir = "ltr"));
    await page.getByRole("button", { name: "المكتبة", exact: true }).click();
    await page.getByRole("region", { name: "المكتبة" }).locator("button.book:enabled").first().click();
    const shown = page.locator("section.page:visible");
    const [title, actions, sheet] = await Promise.all(
      [shown.getByRole("heading"), shown.locator("header nav"), shown.locator(".sheet")].map(
        async (l) => (await l.boundingBox())!,
      ),
    );
    // under the title, above the text, not beside either
    expect(actions.y).toBeGreaterThanOrEqual(title.y + title.height - 1);
    expect(actions.y + actions.height).toBeLessThanOrEqual(sheet.y + 1);
    expect(sheet.y - (actions.y + actions.height)).toBeLessThan(40);
    // from the text's start edge: the right in right-to-left, the left in left-to-right
    if (lang === "ar") expect(Math.abs(actions.x + actions.width - (sheet.x + sheet.width))).toBeLessThan(2);
    else expect(Math.abs(actions.x - sheet.x)).toBeLessThan(2);
  }
});

// the lexicon's tab, clicked while it is shown, returns to the start: the field
// and the answer cleared, the book tabs (and the library's) closed; from another tab it shows the lookup kept there, the
// tabs kept. A lookup after it goes on as before.
test("4.15 «المعجم» clicked while shown returns to the start, the answer cleared and the book tabs closed; from a book's tab, it shows the lookup", async ({
  page,
  request,
}) => {
  const books = (await (await request.get("/v1/books")).json()) as { book: { title: string }; first_page: number | null }[];
  const other = books.find((b) => b.first_page != null && b.book.title !== "معجم مقاييس اللغة")!;
  await start(page);
  const box = page.getByRole("searchbox");
  const lexicon = page.getByRole("tab", { name: "المعجم", exact: true });
  await search(page, "كتب");
  await expect(item(page, "كتب")).toBeVisible();
  // two books open: a reference's page, and another book from the library
  await item(page, "كتب").locator("button.ref").first().click();
  await expect(page.getByRole("tab", { name: /^معجم مقاييس اللغة/ })).toHaveCount(1);
  await page.getByRole("button", { name: "المكتبة", exact: true }).click();
  await page
    .getByRole("region", { name: "المكتبة" })
    .getByRole("button", { name: new RegExp(`^${other.book.title}`) })
    .first()
    .click();
  await expect(page.getByRole("tab", { selected: true })).toContainText(ar(other.book.title));
  await expect(page.getByRole("tab")).toHaveCount(4); // the lexicon's, the library's, the two books'
  // from a book's tab: the lookup, kept, and the tabs kept to compare the books
  await expect(lexicon).toHaveAttribute("aria-selected", "false");
  await lexicon.click();
  await expect(lexicon).toHaveAttribute("aria-selected", "true");
  await expect(item(page, "كتب")).toBeVisible();
  await expect(box).toHaveValue("كتب");
  await expect(page.getByRole("tab")).toHaveCount(4);
  // shown already: the start, every other tab closed
  await lexicon.click();
  await expect(page.locator("#answer article.item")).toHaveCount(0);
  await expect(box).toHaveValue("");
  await expect(box).toBeFocused();
  await expect(page.getByRole("button", { name: "إلى الكلمة" })).toHaveCount(0);
  await expect(page.getByRole("tab")).toHaveCount(1);
  await expect(lexicon).toHaveAttribute("aria-selected", "true");
  // the history keeps the lookup, and a search goes on as before
  await search(page, "كتب");
  await expect(item(page, "كتب")).toBeVisible();
  // a not found answer cleared too
  await search(page, "ققققق");
  await expect(page.locator("#answer .result")).toBeVisible();
  await lexicon.click();
  await expect(page.locator("#answer .result")).toHaveCount(0);
  await expect(box).toHaveValue("");
});
