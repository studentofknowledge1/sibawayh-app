import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { KTB } from "./ready";
import { clipboard, fromMenu, menu, ar, item, openRoot, reach, search, start, ticked, turnTo, UI, unwelcomed, wordNamed } from "./ui";

// What every test reads (the settings, the whole history): run after the others, one browser after the other
// (playwright.config.ts). Each test leaves the settings at their defaults.

const DEFAULTS = { language: "ar", font: "Amiri", font_size: 18, theme: "light", view: "advanced", translation_language: "" };
const reset = (request: APIRequestContext) => request.post("/v1/settings", { data: { interface: DEFAULTS } });

test.beforeEach(async ({ request }) => {
  expect((await reset(request)).ok()).toBe(true);
});
test.afterEach(async ({ request }) => {
  await reset(request);
});

async function settings(page: Page) {
  await menu(page);
  await page.getByRole("button", { name: /^(الإعدادات|Settings)$/ }).click();
  return page.getByRole("complementary", { name: /^(الإعدادات|Settings)$/ });
}

test("the interface opens in Arabic, right-to-left; in English it is left-to-right, the Arabic text still right-to-left", async ({
  page,
}) => {
  await start(page);
  const html = page.locator("html");
  await expect(html).toHaveAttribute("dir", "rtl");
  await expect(html).toHaveAttribute("lang", "ar");
  await expect(page.getByRole("button", { name: "ابحث" })).toBeVisible();
  await search(page, "كتب");
  const card = item(page, "كتب");
  await expect(card.getByRole("heading", { level: 2 }).locator("span")).toHaveAttribute("dir", "rtl");

  // the app's name follows the language: the page's title here, the window's in the app (window.ts)
  await expect(page).toHaveTitle("موسوعة سيبويه للعربية الفصحى");
  await fromMenu(page, "Switch the interface to English");
  await expect(html).toHaveAttribute("dir", "ltr");
  await expect(html).toHaveAttribute("lang", "en");
  await expect(page).toHaveTitle("The Sibawayh Encyclopedia of Classical Arabic");
  await expect(page.getByRole("button", { name: "Search" })).toBeVisible();
  await expect(card.getByText("412 words · 272 meanings · 21 books").first()).toBeVisible();
  for (const arabic of [
    card.getByRole("heading", { level: 2 }).locator("span"),
    card.getByText(ar("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ")),
    card.locator(".tree .ar").first(),
    page.getByRole("searchbox"),
  ]) {
    await expect(arabic).toHaveAttribute("dir", "rtl");
    await expect(arabic).toHaveAttribute("lang", "ar");
  }
  await fromMenu(page, "حوّل الواجهة إلى العربية");
  await expect(html).toHaveAttribute("dir", "rtl");
  await expect(page).toHaveTitle("موسوعة سيبويه للعربية الفصحى");
});

// in the English interface: the word found without its particles is said in its language (the
// Arabic: ui-b9.spec.ts)
test("in English: والمكتب says it is not in the lexicon, and that this is المكتب", async ({ page }) => {
  await start(page);
  await fromMenu(page, "Switch the interface to English");
  await search(page, "والمكتب");
  await expect(page.getByText("“والمكتب” is not in the lexicon; this is “المكتب”.", { exact: true })).toBeVisible();
  await expect(item(page, "كتب")).toBeVisible();
});

// in the English interface, its numbers in 0-9 (the Arabic digits: ui-a2, ui-b, ui-d4, ui-library-menu)
test("11.6 in English the numbers are 0-9: the welcome's step and the progress, a count, a citation and its copy, the library's counts", async ({
  page,
  request,
}) => {
  expect((await request.post("/v1/settings", { data: { interface: { language: "en" } } })).ok()).toBe(true);
  const copied = await clipboard(page);
  // the first run played as in ui-a2.spec.ts, then let through
  await unwelcomed(page);
  let building = true;
  await page.route("**/v1/status", (r) =>
    building
      ? r.fulfill({ json: { version: "0.1.0", state: "building", progress: { step: "indexes", done: 1, total: 2 }, error: null } })
      : r.continue(),
  );
  await page.goto(UI);
  await expect(page.getByText("The app is preparing its data: Building the indexes (1/2)")).toBeVisible();
  const step = page.getByRole("navigation", { name: "Welcome" }).locator(".step");
  await expect(step).toHaveText("1 of 3");
  await page.getByRole("button", { name: "Next" }).click();
  await expect(step).toHaveText("2 of 3");
  await page.getByRole("button", { name: "Next" }).click();
  await expect(step).toHaveText("3 of 3");
  building = false;
  await page.getByRole("button", { name: "Start" }).click();
  await expect(page.getByRole("searchbox")).toBeEnabled({ timeout: 10_000 });

  await search(page, "كتب");
  const card = item(page, "كتب");
  await expect(card.locator(".counts")).toHaveText("412 words · 272 meanings · 21 books");
  await expect(card.locator(".counts b")).toHaveText(["412", "272", "21"]);
  const lead = card.getByRole("region", { name: "The root's meaning" });
  await expect(lead.getByRole("button", { name: "معجم مقاييس اللغة 5/158" })).toBeVisible();
  await lead.getByRole("button", { name: /^Copy «.+» with its sources$/ }).click();
  await expect.poll(copied).toContain("\n— معجم مقاييس اللغة، 5/158");

  await page.getByRole("button", { name: "Library", exact: true }).click();
  await expect(page.getByRole("region", { name: "Library" }).getByRole("heading", { level: 3 })).toHaveText([
    "Dictionaries (18)",
    "Gharib and ma'ani books (Qur'an and Hadith) (20)",
  ]);
});

// in English: the year in 0-9 after the author's name, which stays Arabic and right-to-left in the
// left-to-right line (the Arabic interface's: ui-library-menu.spec.ts)
test("in English each author is followed by the year of death in 0-9: ابن منظور (d. 711 AH); تجديد الصحاح's authors alone", async ({
  page,
  request,
}) => {
  expect((await request.post("/v1/settings", { data: { interface: { language: "en" } } })).ok()).toBe(true);
  await start(page);
  await page.getByRole("button", { name: "Library", exact: true }).click();
  const library = page.getByRole("region", { name: "Library" });
  const author = library.getByRole("button", { name: "لسان العرب ابن منظور (d. 711 AH)", exact: true }).locator(".author");
  await expect(author).toHaveText("ابن منظور (d. 711 AH)");
  await expect(author).toHaveCSS("direction", "ltr");
  const name = author.locator("bdi");
  await expect(name).toHaveText("ابن منظور");
  await expect(name).toHaveAttribute("dir", "rtl");
  await expect(name).toHaveAttribute("lang", "ar");
  await expect(name).toHaveCSS("direction", "rtl");
  const tajdid = library.getByRole("button", { name: "تجديد الصحاح نديم مرعشلي وأسامة مرعشلي", exact: true });
  await expect(tajdid.locator(".author")).toHaveText("نديم مرعشلي وأسامة مرعشلي");
});

// in English: the flag in the interface's words and digits, the word and the roots' names
// Arabic and right-to-left in the left-to-right line (the Arabic interface's: ui-b.spec.ts)
test("in English راح's flag reads راح under 2 roots: روح and ريح; its proof's references in 0-9", async ({ page, request }) => {
  expect((await request.post("/v1/settings", { data: { interface: { language: "en" } } })).ok()).toBe(true);
  await start(page);
  await search(page, "راح");
  for (const root of ["روح", "ريح"]) {
    // one flag for the word's letters, its vowellings together
    const badge = item(page, root).locator("header").getByRole("button", { name: "راح under 2 roots: روح and ريح", exact: true });
    await expect(badge).toHaveCSS("direction", "ltr");
    await expect(badge.locator("bdi")).toHaveText(["راح", "روح", "ريح"]);
    for (const name of await badge.locator("bdi").all()) {
      await expect(name).toHaveAttribute("dir", "rtl");
      await expect(name).toHaveAttribute("lang", "ar");
      await expect(name).toHaveCSS("direction", "rtl");
    }
    await badge.click();
    const proof = page.locator(`[id="${await badge.getAttribute("aria-controls")}"]`);
    await expect(proof.getByRole("listitem").nth(0).locator("button.ref").first()).toHaveText(
      "الصحاح تاج اللغة وصحاح العربية 1/368",
    );
    await page.keyboard.press("Escape");
    await expect(proof).toHaveCount(0);
    await expect(badge).toBeFocused();
  }
});

test("the «العربية» button is right-to-left in the English interface, «English» left-to-right in the Arabic", async ({
  page,
}) => {
  await start(page);
  await menu(page);
  const toEnglish = page.getByRole("button", { name: "Switch the interface to English" });
  await expect(toEnglish).toHaveAttribute("dir", "ltr");
  await toEnglish.click();
  await menu(page);
  const toArabic = page.getByRole("button", { name: "حوّل الواجهة إلى العربية" });
  await expect(toArabic).toHaveAttribute("dir", "rtl");
  await expect(toArabic).toHaveAttribute("lang", "ar");
});

test("the settings offer the bundled fonts; the chosen one is used for the Arabic text, with no network", async ({
  page,
}) => {
  const outside: string[] = [];
  page.on("request", (r) => {
    if (!r.url().startsWith(UI)) outside.push(r.url());
  });
  await start(page);
  const font = (await settings(page)).getByRole("combobox", { name: "الخط" });
  await expect(font.locator("option")).toHaveText(["Amiri", "Scheherazade New", "Lateef", "Harmattan", "KacstNaskh"]);
  await search(page, "كتب");
  const meaning = item(page, "كتب").getByText(ar("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"));
  for (const f of ["Scheherazade New", "Lateef", "Harmattan", "KacstNaskh", "Amiri"]) {
    await font.selectOption(f);
    await expect(meaning).toHaveCSS("font-family", new RegExp(`^"?${f}"?,`));
    await expect.poll(() => page.evaluate((f) => document.fonts.check(`16px "${f}"`, "كتب"), f)).toBe(true);
  }
  expect(outside).toEqual([]);
});

test("language, font, font size, theme and view are kept in user.db and applied on the next start", async ({
  page,
  request,
}) => {
  await start(page);
  const panel = await settings(page);
  const html = page.locator("html");
  // the defaults
  await expect(panel.getByRole("combobox", { name: "اللغة" })).toHaveValue("ar");
  await expect(panel.getByRole("combobox", { name: "الخط" })).toHaveValue("Amiri");
  await expect(panel.getByRole("spinbutton", { name: "حجم الخط" })).toHaveValue("18");
  // the theme: one button in the top bar, no field in the settings
  await expect(panel.getByRole("combobox")).toHaveCount(4);
  await expect(html).toHaveAttribute("data-theme", "light");
  await expect(panel.getByRole("combobox", { name: "العرض" })).toHaveValue("advanced");
  await expect(html).toHaveCSS("font-size", "18px");

  await panel.getByRole("combobox", { name: "الخط" }).selectOption("Harmattan");
  await panel.getByRole("spinbutton", { name: "حجم الخط" }).fill("24");
  await panel.getByRole("spinbutton", { name: "حجم الخط" }).press("Enter");
  await expect(html).toHaveCSS("font-size", "24px");
  // the theme: the button's cycle to the dark one
  await page.getByRole("button", { name: "وضع القراءة" }).click();
  await expect(html).toHaveAttribute("data-theme", "reading");
  await page.getByRole("button", { name: "المظهر الداكن" }).click();
  await expect(html).toHaveAttribute("data-theme", "dark");
  await expect(html).toHaveCSS("background-color", "rgb(10, 22, 24)");
  await panel.getByRole("combobox", { name: "العرض" }).selectOption("simple");
  await panel.getByRole("combobox", { name: "اللغة" }).selectOption("en");
  await expect(html).toHaveAttribute("lang", "en");
  await expect
    .poll(async () => (await (await request.get("/v1/settings")).json()).interface)
    .toEqual({ language: "en", font: "Harmattan", font_size: 24, theme: "dark", view: "simple", translation_language: "" });

  // a restart: the settings are read from user.db and applied
  await start(page);
  await expect(html).toHaveAttribute("lang", "en");
  await expect(html).toHaveAttribute("dir", "ltr");
  await expect(html).toHaveCSS("font-size", "24px");
  await expect(html).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("button", { name: "Light theme" })).toBeVisible();
  await expect(html).toHaveAttribute("data-view", "simple");
  await search(page, "كتب");
  await expect(item(page, "كتب").getByText(ar("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"))).toHaveCSS(
    "font-family",
    /^"?Harmattan"?,/,
  );
  const again = await settings(page);
  await expect(again.getByRole("combobox", { name: "Font" })).toHaveValue("Harmattan");
  await expect(again.getByRole("spinbutton", { name: "Font size" })).toHaveValue("24");
});

// the theme's one button, in its place after the library and the menu, a theme a click
test("three clicks of the theme button show light, reading, dark and light again, each named by the next, in Arabic and English", async ({
  page,
  request,
}) => {
  await start(page);
  const html = page.locator("html");
  const button = page.getByRole("banner").getByRole("navigation").getByRole("button").nth(2);
  // each theme's ground and ink, then the button's name and glyph: the theme a click switches to (the reading
  // theme's a drawn book)
  const CYCLE = [
    { theme: "light", ground: "rgb(238, 243, 240)", ink: "rgb(23, 48, 43)", ar: "وضع القراءة", en: "Reading theme", glyph: "" },
    { theme: "reading", ground: "rgb(244, 236, 216)", ink: "rgb(67, 48, 31)", ar: "المظهر الداكن", en: "Dark theme", glyph: "☾" },
    { theme: "dark", ground: "rgb(10, 22, 24)", ink: "rgb(227, 238, 234)", ar: "المظهر الفاتح", en: "Light theme", glyph: "☀" },
  ];
  for (const lang of ["ar", "en"] as const) {
    if (lang === "en") await fromMenu(page, "Switch the interface to English");
    for (let click = 0; click <= 3; click++) {
      const now = CYCLE[click % 3];
      await expect(html).toHaveAttribute("data-theme", now.theme);
      await expect(html).toHaveCSS("background-color", now.ground);
      await expect(html).toHaveCSS("color", now.ink);
      await expect(button).toHaveAccessibleName(now[lang]);
      await expect(button).toHaveAttribute("title", now[lang]);
      await expect(button).toHaveText(now.glyph);
      await expect(button.locator("svg")).toHaveCount(now.glyph ? 0 : 1);
      // kept in user.db as it is shown
      await expect.poll(async () => (await (await request.get("/v1/settings")).json()).interface.theme).toBe(now.theme);
      if (click < 3) await button.click();
    }
  }
});

/** The colour drawn at a point of the page, as a screenshot shows it: [r, g, b]. */
async function drawn(page: Page, x: number, y: number): Promise<number[]> {
  const png = (await page.screenshot({ clip: { x, y, width: 1, height: 1 }, scale: "css" })).toString("base64");
  return page.evaluate(async (png) => {
    const img = new Image();
    img.src = `data:image/png;base64,${png}`;
    await img.decode();
    const c = document.createElement("canvas");
    [c.width, c.height] = [1, 1];
    const g = c.getContext("2d")!;
    g.drawImage(img, 0, 0, 1, 1);
    return [...g.getImageData(0, 0, 1, 1).data.slice(0, 3)];
  }, png);
}

// the orb is green in every theme, each its own (src/styles.css), the reading one's centre ivory; drawn anew at each
// switch of the theme, the fan open or not
test("the root's orb is each theme's own green, its centre the theme's, repainted at each click of the theme button", async ({
  page,
}) => {
  await start(page);
  await search(page, "كتب");
  const core = item(page, "كتب").locator("svg circle.core");
  await expect(core).toBeVisible();
  const stops = item(page, "كتب").locator('radialGradient[id$="-core"] stop');
  const button = page.getByRole("banner").getByRole("navigation").getByRole("button").nth(2);
  const GREEN = { light: [18, 183, 106], reading: [59, 122, 78], dark: [108, 240, 191] };
  const CENTRE = { light: "rgb(242, 255, 248)", reading: "rgb(248, 243, 220)", dark: "rgb(234, 255, 244)" };
  /** the theme whose green is nearest a colour */
  const nearest = (c: number[]) =>
    Object.entries(GREEN)
      .map(([name, g]) => [name, Math.hypot(...g.map((v, i) => v - c[i]))] as const)
      .sort((a, b) => a[1] - b[1])[0][0];
  for (const theme of ["light", "reading", "dark", "light"] as const) {
    await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
    await expect(stops.nth(0)).toHaveCSS("stop-color", CENTRE[theme]);
    await expect(stops.nth(1)).toHaveCSS("stop-color", `rgb(${GREEN[theme].join(", ")})`);
    // as drawn: under the core's centre, where its gradient is the green alone (its offset 0.55)
    const b = (await core.boundingBox())!;
    await expect.poll(async () => nearest(await drawn(page, b.x + b.width / 2, b.y + b.height * 0.71))).toBe(theme);
    await button.click();
  }
});

test("a font size out of 12-32, or not whole, is said in the field in the interface's language and not sent; the size stays", async ({
  page,
}) => {
  await start(page);
  const size = (await settings(page)).getByRole("spinbutton", { name: "حجم الخط" });
  const posts: string[] = [];
  page.on("request", (r) => r.method() === "POST" && posts.push(r.url()));
  for (const bad of ["40", "11", "", "20.5"]) {
    await size.fill(bad);
    await size.press("Enter");
    await expect(page.getByRole("alert")).toHaveText("حجم الخط عدد صحيح من ١٢ إلى ٣٢.");
    await expect(size).toHaveValue("18");
    await expect(size).toHaveAttribute("aria-invalid", "true");
  }
  await expect(page.locator("html")).toHaveCSS("font-size", "18px");
  expect(posts).toEqual([]);
});

test("clear history empties the history and leaves the bookmarks, translations and settings", async ({
  page,
  request,
}) => {
  await start(page);
  await search(page, "بصم");
  await expect(item(page, "بصم")).toBeVisible();
  const before = {
    bookmarks: await (await request.get("/v1/bookmarks")).json(),
    translations: await (await request.get("/v1/translations")).json(),
  };
  await fromMenu(page, "السجل");
  const panel = page.getByRole("complementary", { name: "السجل" });
  await expect(panel.getByRole("button", { name: "بصم", exact: true })).toBeVisible();
  await panel.getByRole("button", { name: "امسح السجل" }).click();
  await expect(panel.getByText("السجل فارغ.")).toBeVisible();
  expect(await (await request.get("/v1/history")).json()).toEqual([]);
  expect(await (await request.get("/v1/bookmarks")).json()).toEqual(before.bookmarks);
  expect(await (await request.get("/v1/translations")).json()).toEqual(before.translations);
  expect((await (await request.get("/v1/settings")).json()).interface).toEqual(DEFAULTS);
});

// here, not beside the other bookmark tests: the two pages' bookmarks are the same in every browser, and the list is shared
test("two pages printed with the same place (الصحاح 1/308 twice) are told apart by their first words", async ({
  page,
  request,
}) => {
  const marks = [5_661_092, 5_661_093].map((p) => ({ kind: "page", book: "sihah", page: p }));
  const unmark = () => Promise.all(marks.map((m) => request.post("/v1/bookmarks/delete", { data: m })));
  await unmark();
  for (const m of marks) expect((await request.post("/v1/bookmarks", { data: m })).status()).toBe(201);
  try {
    await start(page);
    await fromMenu(page, "العلامات");
    const panel = page.getByRole("complementary", { name: "العلامات" });
    const at = "الصحاح تاج اللغة وصحاح العربية، ١/٣٠٨";
    const second = panel.getByRole("button", { name: `${at} «وأحوج أيضا بمعنى احْتاجَ.…»`, exact: true });
    const first = panel.getByRole("button", { name: `${at} «وكان الأصمعي يُنْكِرُهُ ويقول:…»`, exact: true });
    await expect(second).toBeVisible();
    await expect(first).toBeVisible();
    // and their × too
    await expect(panel.getByRole("button", { name: new RegExp(`^احذف علامة «${at} «`) })).toHaveCount(2);
    // each opens its own page, kept by its page_id, never by its volume and page
    await second.click();
    await expect(page.locator("section.page:visible .text")).toContainText("وأحوج أيضا بمعنى");
    await first.click();
    await expect(page.locator("section.page:visible .text")).toContainText("وكان الأصمعي");
  } finally {
    await unmark();
  }
});

// a page of a book the lexicon does not cite (a gharib book of the library) is bookmarked from its
// tab as any page is, and listed by its place; here for the same reason as the test above
test("a page of a gharib book (الزجاج) is bookmarked from the library, named by its place", async ({ page, request }) => {
  const mark = { kind: "page", book: "zajjaj-maani", page: 842_178 };
  const unmark = () => request.post("/v1/bookmarks/delete", { data: mark });
  await unmark();
  try {
    await start(page);
    await page.getByRole("button", { name: "المكتبة", exact: true }).click();
    await page.getByRole("region", { name: "المكتبة" }).getByRole("button", { name: /^معاني القرآن وإعرابه/ }).click();
    await page.getByRole("button", { name: "ضع علامة على هذه الصفحة" }).click();
    await expect(page.getByRole("status")).toHaveText("وُضعت العلامة.");
    await fromMenu(page, "العلامات");
    const panel = page.getByRole("complementary", { name: "العلامات" });
    await expect(panel.getByRole("button", { name: "معاني القرآن وإعرابه، ١/٣٨١", exact: true })).toBeVisible();
  } finally {
    await unmark();
  }
});

test("importing the settings applies them; importing translations alone leaves the settings unchanged", async ({
  page,
  request,
}, info) => {
  await start(page);
  await fromMenu(page, "بياناتي");
  const panel = page.getByRole("complementary", { name: "بياناتي" });
  const lang = `ui-${info.project.name}-j1s`;
  const file = {
    format: "sibawayh-user-data",
    version: 1,
    settings: { interface: { theme: "dark", font_size: 20 } },
    // a text of this run's own: a repeat adds it again
    translations: [
      { target: "d5d1d200-721d-531f-bbb3-e41a2cd97160", kind: "item", label: "كتب", lang, text: `write ${Date.now()}` },
    ],
  };
  const upload = (name: string) =>
    panel.getByLabel("ملف بيانات").setInputFiles({ name, mimeType: "application/json", buffer: Buffer.from(JSON.stringify(file)) });

  // the file ticks the parts it holds; the translations alone: the file's settings are not taken
  await upload("a.json");
  await ticked(panel, ["الترجمات", "الإعدادات"]);
  await panel.getByRole("checkbox", { name: "الإعدادات" }).uncheck();
  await panel.getByRole("button", { name: "استورد" }).click();
  await expect(panel.getByRole("status")).toHaveText("الترجمات: أُضيف ١");
  expect((await (await request.get("/v1/settings")).json()).interface).toEqual(DEFAULTS);

  // the settings: applied at once
  await panel.getByRole("checkbox", { name: "الترجمات" }).uncheck();
  await panel.getByRole("checkbox", { name: "الإعدادات" }).check();
  await panel.getByRole("button", { name: "استورد" }).click();
  await expect(panel.getByRole("status")).toHaveText("الإعدادات: أُضيف ٢");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("html")).toHaveCSS("font-size", "20px");
});

test("the switch between the simple and the advanced view is kept; until testing splits them, both show everything", async ({
  page,
  request,
}) => {
  await start(page);
  await search(page, "كتب");
  const card = item(page, "كتب");
  await openRoot(card);
  // what is on screen: every element shown, by its text and accessible name, at the top of the page (the tree draws
  // the rows in the window)
  const shown = () =>
    page.locator("main").evaluate(async (m) => {
      window.scrollTo({ top: 0 });
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      return [...m.querySelectorAll<HTMLElement>("*")]
        .filter((e) => e.checkVisibility())
        .map((e) => `${e.tagName}|${e.getAttribute("aria-label") ?? ""}|${e.childElementCount ? "" : e.textContent}`);
    });
  const advanced = await shown();
  const view = (await settings(page)).getByLabel("العرض");
  await expect(view).toHaveValue("advanced");
  await view.selectOption("simple");
  await expect(page.locator("html")).toHaveAttribute("data-view", "simple");
  await expect
    .poll(async () => ((await (await request.get("/v1/settings")).json()) as { interface: { view: string } }).interface.view)
    .toBe("simple");
  expect(await shown()).toEqual(advanced);
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-view", "simple");
});

test("a field's error is said again in the new language when the interface language changes", async ({ page }) => {
  await start(page);
  await page.route("**/v1/translations", (r) =>
    r.request().method() === "POST"
      ? r.fulfill({ status: 500, json: { error: "internal", message: "disk full" } })
      : r.continue(),
  );
  await search(page, "كتب");
  await item(page, "كتب").getByRole("button", { name: "ترجمات «كتب»" }).first().click();
  const panel = page.getByRole("complementary");
  await panel.getByLabel(/^رمز اللغة/).fill("en");
  await panel.getByLabel("الترجمة", { exact: true }).fill("book");
  await panel.getByRole("button", { name: "أضف" }).click();
  await expect(panel.getByRole("alert")).toHaveText("خطأ: خطأ داخلي في التطبيق (disk full)");
  await fromMenu(page, "Switch the interface to English");
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(panel.getByRole("alert")).toHaveText("Error: An internal error of the app (disk full)");
});

test("the settings pick a preferred translation language, none by default; the tree marks the nodes translated in it, and none without one", async ({
  page,
  request,
}, info) => {
  const lang = `ui-f4-${info.project.name}-${info.repeatEachIndex}`;
  // كتب translated in that language (once: a repeat finds it there)
  await request.post("/v1/translations", { data: { target: KTB, lang, text: "to write" } });
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  const marks = tree.locator(".translated");
  await expect(marks).toHaveCount(0);

  const picker = (await settings(page)).getByLabel(/^لغة الترجمة المفضلة/);
  await expect(picker).toHaveValue("");
  await picker.selectOption(lang);
  await expect
    .poll(async () => ((await (await request.get("/v1/settings")).json()) as { interface: { translation_language: string } }).interface.translation_language)
    .toBe(lang);
  // the root alone, of the root and its 412 words
  await expect(marks).toHaveCount(1);
  await expect(tree.locator(".row", { has: page.locator(".root") }).locator(".translated")).toHaveText(`✓ ${lang}`);

  // opening a word shows no new item or word: nothing is asked again
  const asked: string[] = [];
  page.on("request", (r) => r.url().includes("/v1/translations/translated") && asked.push(r.url()));
  const index = await tree.locator(".arc .row:has(button.word:not(.grey))").first().getAttribute("data-index");
  await turnTo(tree, Number(index));
  const word = tree.locator(`.arc .row[data-index="${index}"]`);
  const form = (await word.locator("button.word .ar").textContent())!.replaceAll("\u200C", "");
  await word.locator("button.word").click();
  await expect(tree.locator("button.meaning").first()).toBeVisible();
  // the word, now the orb, closes back to the root's words
  await tree.locator('button.word[aria-expanded="true"]').click();
  await expect(tree.locator("button.meaning")).toHaveCount(0);
  expect(asked).toEqual([]);

  // a translation added to a word marks it at once
  await word.getByRole("button", { name: `ترجمات الكلمة «${form}»` }).click();
  const panel = page.getByRole("complementary", { name: `ترجمات «${form}»` });
  await panel.getByLabel(/^رمز اللغة/).fill(lang);
  await panel.getByLabel("الترجمة", { exact: true }).fill(`w${Date.now()}`);
  await panel.getByRole("button", { name: "أضف" }).click();
  await expect(word.locator(".translated")).toHaveText(`✓ ${lang}`);
  await expect(marks).toHaveCount(2);

  await (await settings(page)).getByLabel(/^لغة الترجمة المفضلة/).selectOption("");
  await expect(marks).toHaveCount(0);
});

test("the marks' error is gone once the preferred translation language is cleared", async ({ page, request }, info) => {
  const lang = `ui-f4e-${info.project.name}-${info.repeatEachIndex}`;
  await request.post("/v1/translations", { data: { target: KTB, lang, text: "to write" } });
  await start(page);
  await page.route("**/v1/translations/translated*", (r) =>
    r.fulfill({ status: 500, json: { error: "internal", message: "disk full" } }),
  );
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  const picker = (await settings(page)).getByLabel(/^لغة الترجمة المفضلة/);
  await picker.selectOption(lang);
  const alert = page.getByRole("alert").filter({ hasText: "disk full" });
  await expect(alert).toHaveText("خطأ: خطأ داخلي في التطبيق (disk full)");
  await picker.selectOption("");
  await expect(alert).toHaveCount(0);
  await expect(tree.locator(".translated")).toHaveCount(0);
});

test("a card's text is drawn whole in every bundled font at 12, 18, 24 and 32 px: its marks within the card, none clipped", async ({
  page,
}) => {
  test.setTimeout(120_000);
  await start(page);
  await search(page, "كتب");
  const tree = await openRoot(item(page, "كتب"));
  await (await reach(tree, "الكتاب", tree.getByRole("button", { name: wordNamed("الكتاب") }))).first().click();
  const panel = await settings(page);
  const fonts = await panel.getByRole("combobox", { name: "الخط" }).locator("option").allTextContents();
  expect(fonts).toHaveLength(5);
  for (const font of fonts) {
    await panel.getByRole("combobox", { name: "الخط" }).selectOption(font);
    for (const size of [12, 18, 24, 32]) {
      await panel.getByRole("spinbutton", { name: "حجم الخط" }).fill(String(size));
      await panel.getByRole("spinbutton", { name: "حجم الخط" }).press("Enter");
      await expect(page.locator("html")).toHaveCSS("font-size", `${size}px`);
      await expect.poll(() => page.evaluate((f) => document.fonts.check(`16px "${f}"`, "كتب"), font)).toBe(true);
      // each card's text: the top of its ink (the font's own measure, marks included) under the top of the box that
      // clips it, and that box within the card
      const out = await tree.locator(".cards .head").evaluateAll((heads) => {
        const ctx = document.createElement("canvas").getContext("2d")!;
        return heads.flatMap((head) => {
          const s = getComputedStyle(head);
          ctx.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
          const m = ctx.measureText(head.textContent!);
          const range = document.createRange();
          range.selectNodeContents(head);
          const line = range.getClientRects()[0];
          const box = head.getBoundingClientRect();
          const card = head.closest("button")!.getBoundingClientRect();
          const ink = line.top + m.fontBoundingBoxAscent - m.actualBoundingBoxAscent;
          const bad = ink < box.top - 0.5 || box.top < card.top - 0.5 || box.bottom > card.bottom + 0.5;
          return bad ? [`${head.textContent}: ink ${ink}, box ${box.top}-${box.bottom}, card ${card.top}-${card.bottom}`] : [];
        });
      });
      expect(out, `${font} ${size}px`).toEqual([]);
    }
  }
});

// every Arabic text on screen, in either interface, is drawn in the chosen font's list (styles.css's [lang="ar"]):
// none in the interface's own (the system's sans-serif), which would draw a word's marks and the joiner in a system
// font, cut from the word, and the honorifics as boxes where it has none (src/lib/fonts.test.ts checks the list)
test("11.3 every Arabic text on screen, in Arabic and in English, is in the chosen font's list", async ({ page, request }) => {
  await page.setViewportSize({ width: 1280, height: 1600 });
  for (const language of ["ar", "en"]) {
    expect((await request.post("/v1/settings", { data: { interface: { language } } })).ok()).toBe(true);
    await start(page);
    await search(page, "كتب");
    const tree = await openRoot(item(page, "كتب"));
    const word = tree.getByRole("button", { name: /^الْكِتابِ / });
    await (await reach(tree, "الْكِتابِ", word)).first().click();
    await tree.getByRole("button", { name: /^ما أثبت فيه أعمال العباد/ }).first().click();
    await tree.locator(".arc button.ref", { hasText: "المفردات في غريب القرآن" }).first().click();
    await tree.getByRole("button", { name: /^(افتح الصفحة في تبويب|Open the page in a tab)$/ }).click();
    await expect(page.getByRole("tabpanel").filter({ has: page.locator(".page") }).locator(".text")).toBeVisible();
    await search(page, "راح");
    await item(page, "روح").locator("header button.badge").first().click();
    const outside = await page.evaluate(() => {
      const probe = document.body.appendChild(Object.assign(document.createElement("span"), { lang: "ar" }));
      const list = getComputedStyle(probe).fontFamily;
      probe.remove();
      const out: string[] = [];
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const t = walker.currentNode as Text;
        const el = t.parentElement!;
        if (!/[ء-ي]/.test(t.data) || !el.getClientRects().length) continue;
        const family = getComputedStyle(el).fontFamily;
        if (family !== list) out.push(`${el.tagName.toLowerCase()}.${[...el.classList].join(".")} «${t.data.trim().slice(0, 30)}»: ${family}`);
      }
      return [...new Set(out)];
    });
    expect(outside, language).toEqual([]);
  }
});
