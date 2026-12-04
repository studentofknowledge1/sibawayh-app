import { type APIRequestContext, expect, type Locator, test } from "@playwright/test";
import { ar, everyRow, item, openRoot, search, start, turnTo } from "./ui";

/** The words the search marked in a root's tree: by their tag, as a role-name query over a root's
 * thousand rows is slow; the tag's being in the accessible name is asserted once. */
const marked = (tree: Locator) => tree.locator("button.word:has(.searched)");

test.beforeEach(async ({ page }) => start(page));

test("كتب at the centre: its root meaning first with Maqāyīs' volume and page, then its counts; ك ت ب finds it", async ({
  page,
}) => {
  await search(page, "كتب");
  const card = item(page, "كتب");
  const lead = card.getByRole("region", { name: "معنى المادة" });
  await expect(lead.getByText(ar("أصلٌ صحيح واحد يدلُّ على جمع شيء إلى شيءٍ"), { exact: true })).toBeVisible();
  await expect(lead.getByRole("button", { name: "معجم مقاييس اللغة ٥/١٥٨" })).toBeVisible();
  await expect(card.locator(".counts")).toHaveText(ar("٤١٢ كلمةً · ٢٧٢ معنًى · ٢١ كتابًا"));
  // its numbers, in Arabic digits, set large
  await expect(card.locator(".counts b")).toHaveText(["٤١٢", "٢٧٢", "٢١"]);
  // nothing else: no word listed before the root is clicked
  await expect(card.locator("button.word")).toHaveCount(0);
  await expect(card.getByText("بحثك")).toHaveCount(0);
  await search(page, "ك ت ب");
  await expect(item(page, "كتب")).toBeVisible();
});

test("فتح leads with its reviewed meaning; ريح, with none, shows only its counts", async ({ page }) => {
  await search(page, "فتح");
  await expect(item(page, "فتح").getByRole("region", { name: "معنى المادة" })).toContainText(
    ar("الفاء والتاء والحاء أصلٌ صحيح يدلُّ على خلافِ الإغلاق."),
  );
  await search(page, "ريح");
  const card = item(page, "ريح");
  await expect(card.locator(".counts")).toBeVisible();
  await expect(card.getByRole("region", { name: "معنى المادة" })).toHaveCount(0);
});

test("with or without harakat, or on a Persian keyboard, the root is found; with harakat, opened at the word", async ({
  page,
}) => {
  // its name typed bare, here on a Persian keyboard: the root's centre, its words not asked for
  const asked: string[] = [];
  page.on("request", (r) => r.url().endsWith("/words") && asked.push(r.url()));
  await search(page, "کتب");
  await expect(item(page, "كتب").locator(".tree button.root")).toBeVisible();
  await expect(item(page, "كتب").locator("button.word")).toHaveCount(0);
  expect(asked).toEqual([]);
  await search(page, "ریح");
  await expect(item(page, "ريح").locator(".tree button.root")).toBeVisible();
  // typed with harakat, a word: the fan opens at the row written so
  await search(page, "كُتُبٌ");
  await expect(item(page, "كتب").locator(".orb.small button.word")).toHaveAccessibleName(/^كُتُبٌ بحثك /);
});

test("the item spelled exactly as typed comes first, the others in their order; a query naming none keeps the db's", async ({
  page,
}) => {
  for (const [q, roots] of [
    ["ريح", ["ريح", "روح"]],
    ["قلت", ["قلت", "قول", "قلي"]],
    ["راح", ["روح", "ريح"]],
  ] as const) {
    await search(page, q);
    await expect(page.locator("article.item")).toHaveCount(roots.length);
    expect(await page.locator("article.item").evaluateAll((a) => a.map((e) => e.getAttribute("aria-label")))).toEqual(roots);
  }
});

/** A note's proof, under the title: the list its badge controls. */
async function proofOf(badge: Locator): Promise<Locator> {
  return badge.page().locator(`[id="${await badge.getAttribute("aria-controls")}"]`);
}

/** A written word's two-roots flag beside an item's name: named by its letters, then its roots. */
const flag = (card: Locator, word: string, roots = "في مادتين: روح وريح"): Locator =>
  card.locator("header").getByRole("button", { name: `${word} ${roots}`, exact: true });

/** An item's two-roots flags, in order. */
const flags = (card: Locator): Locator => card.locator("header button.badge:not(.spellings)");

test("راح: each root has one flag for its seven vowellings, naming راح, روح and ريح; a click shows the proof under the title, the other root a link; Escape hides it", async ({
  page,
}) => {
  await search(page, "راح");
  for (const [root, other] of [
    ["روح", "ريح"],
    ["ريح", "روح"],
  ]) {
    const card = item(page, root);
    // beside the root's name, one flag for the word's letters (its seven vowellings: راح، راحٌ، راحَ، راَحٌ، رَاح،
    // رَاحٌ، رَاحَ), named bare, both roots in the order the lookup names them, the same on each
    await expect(flags(card)).toHaveCount(1);
    const badge = flag(card, "راح");
    await expect(badge.locator('[aria-hidden="true"]')).toHaveText("⚑");
    await expect(badge.locator(".word")).toHaveText("راح");
    await expect(badge.locator(".word")).toHaveAttribute("dir", "rtl");
    await expect(badge).toHaveAttribute("aria-expanded", "false");
    const proof = await proofOf(badge);
    await expect(proof).toHaveCount(0);
    await badge.click();
    await expect(badge).toHaveAttribute("aria-expanded", "true");
    // under the title, and the meaning card's full width: no pane beside it
    const [head, shown] = [await card.locator("header").boundingBox(), await proof.boundingBox()];
    expect(shown!.y).toBeGreaterThanOrEqual(head!.y + head!.height);
    const lead = await card.locator(".root-meaning, .counts").first().boundingBox();
    expect(shown!.y + shown!.height).toBeLessThanOrEqual(lead!.y);
    // each root named, the item's own as text, the other a link to it
    const rows = proof.getByRole("listitem");
    await expect(rows).toHaveCount(2);
    await expect(proof.getByRole("button", { name: root, exact: true })).toHaveCount(0);
    await expect(proof.locator("b", { hasText: root })).toBeVisible();
    await expect(proof.getByRole("button", { name: other, exact: true })).toBeVisible();
    // each with its vowellings' books and pages, two on one page that read alike once; no quote, each the word
    // alone, harakat aside
    await expect(rows.nth(0).locator("button.ref")).toHaveText([
      "الصحاح تاج اللغة وصحاح العربية ١/٣٦٨",
      "تهذيب اللغة ٥/١٤٠",
      "تهذيب اللغة ٥/١٣٩",
      "تهذيب اللغة ٥/١٤١",
      "جمهرة اللغة ١/٥٢٦",
    ]);
    await expect(rows.nth(1).locator("button.ref")).toHaveText([
      "العين ٣/٢٩٢",
      "العين ٣/٢٩٤",
      "تهذيب اللغة ٥/١٤١",
      "تهذيب اللغة ٥/١٣٩",
      "تهذيب اللغة ٥/١٤٠",
    ]);
    await expect(proof.locator(".quote")).toHaveCount(0);
    // Escape, from a reference in it, hides it, the focus back on the badge (the first flag's); so does a second click
    await rows.nth(1).locator("button.ref").first().focus();
    await page.keyboard.press("Escape");
    await expect(proof).toHaveCount(0);
    await expect(badge).toBeFocused();
    await expect(badge).toHaveAttribute("aria-expanded", "false");
    await badge.click();
    await expect(proof).toBeVisible();
    await badge.click();
    await expect(proof).toHaveCount(0);
    await expect(badge).toBeFocused();
  }
});

test("a two-roots proof's reference opens its page with the word highlighted, the harakat after it there too; the other root's link opens it", async ({
  page,
}) => {
  await search(page, "راح");
  const card = item(page, "روح");
  const badge = flag(card, "راح");
  await badge.click();
  const proof = await proofOf(badge);
  // روح by الصحاح ١/٣٦٨: the word as the proof quotes it, at the API's place, with the damma the page writes after it
  // («راح» is «راحُ» there)
  await proof.getByRole("listitem").nth(0).getByRole("button", { name: "الصحاح تاج اللغة وصحاح العربية ١/٣٦٨" }).click();
  await expect(page.getByRole("tab", { name: "الصحاح تاج اللغة وصحاح العربية" })).toHaveAttribute("aria-selected", "true");
  const shown = page.locator("section.page").filter({ visible: true });
  await expect(shown.getByRole("heading")).toContainText("١/٣٦٨");
  await expect(shown.locator("mark")).toHaveText(ar("راحُ"));
  await expect(shown.locator("mark")).toBeInViewport();
  // ريح by العين ٣/٢٩٢: its own page and place, «راحٌ»
  await page.getByRole("tab", { name: "المعجم" }).click();
  await expect(proof).toBeVisible();
  await proof.getByRole("listitem").nth(1).getByRole("button", { name: "العين ٣/٢٩٢" }).click();
  await expect(page.getByRole("tab", { name: "العين" })).toHaveAttribute("aria-selected", "true");
  await expect(shown.getByRole("heading")).toContainText("٣/٢٩٢");
  await expect(shown.locator("mark")).toHaveText(ar("راحٌ"));
  // ريح by تهذيب اللغة ٥/١٣٩, its vowelling «رَاح» there: the page writes it «رَاحَ», its fatha highlighted with it
  await page.getByRole("tab", { name: "المعجم" }).click();
  await proof.getByRole("listitem").nth(1).getByRole("button", { name: "تهذيب اللغة ٥/١٣٩" }).click();
  await expect(page.getByRole("tab", { name: "تهذيب اللغة" })).toHaveAttribute("aria-selected", "true");
  await expect(shown.locator("mark")).toHaveText(ar("رَاحَ"));
  await expect(shown.locator("mark")).toBeInViewport();
  // the other root, a link: it opens ريح alone at the centre
  await page.getByRole("tab", { name: "المعجم" }).click();
  await proof.getByRole("button", { name: "ريح", exact: true }).click();
  await expect(page.locator("article.item")).toHaveCount(1);
  await expect(item(page, "ريح")).toBeVisible();
  await expect(page.getByRole("searchbox")).toHaveValue("ريح");
});

test("a proof's reference whose page is open in a tab shows that tab, the word highlighted in view; another word's on that page too", async ({
  page,
}) => {
  // a past bug: the tab shown again kept the window where the lexicon left it (scrolled to ريح's
  // badge), the word highlighted above it; a reference to a page open in a tab opens it there again
  await search(page, "راح");
  const shown = page.locator("section.page").filter({ visible: true });
  const tahdhib = page.getByRole("tab", { name: "تهذيب اللغة" });
  let proof: Locator | undefined;
  for (const root of ["روح", "ريح"]) {
    const badge = flag(item(page, root), "راح");
    await badge.click();
    proof = await proofOf(badge);
    // روح's تهذيب اللغة ٥/١٤٠ (its vowelling «راحٌ»), in the proof under each root: the second time, its tab is open
    // already
    await proof.getByRole("listitem").nth(0).getByRole("button", { name: "تهذيب اللغة ٥/١٤٠" }).click();
    await expect(tahdhib).toHaveAttribute("aria-selected", "true");
    await expect(shown.locator("mark")).toHaveText(ar("راحٌ"));
    await expect(shown.locator("mark")).toBeInViewport();
    await page.getByRole("tab", { name: "المعجم" }).click();
  }
  // ريح's ٥/١٤٠, another place on that page, lines above (its vowelling «رَاحٌ»): the same tab, that word highlighted
  // in view
  await proof!.getByRole("listitem").nth(1).getByRole("button", { name: "تهذيب اللغة ٥/١٤٠" }).click();
  await expect(tahdhib).toHaveAttribute("aria-selected", "true");
  await expect(shown.locator("mark")).toHaveText(ar("رَاحٌ"));
  await expect(shown.locator("mark")).toBeInViewport();
  await expect(tahdhib).toHaveCount(1);
});

test("a proof's quote shows where it says more than the word, before its reference", async ({ page }) => {
  // the test db's two-roots quotes are each the word alone: one made longer, as 410 of the full data's are
  await page.route("**/v1/lookup?*", async (r) => {
    const body = await (await r.fetch()).json();
    for (const found of body.items) found.exceptions[0].quote = "راحَ القومُ";
    await r.fulfill({ json: body });
  });
  await search(page, "راح");
  const badge = flag(item(page, "روح"), "راح");
  await badge.click();
  const proof = await proofOf(badge);
  await expect(proof.locator(".quote")).toHaveText([ar("«راحَ القومُ»")]);
  await expect(proof.locator(".quote")).toHaveAttribute("dir", "rtl");
  const cite = proof.locator(".cite").first();
  await expect(cite.locator(".quote + button.ref")).toHaveText("الصحاح تاج اللغة وصحاح العربية ١/٣٦٨");
});

test("a proof with no quote, in a gharib book, shows its book and page, which open its page", async ({ page }) => {
  // the test db's proofs all cite the lexicon's books: one made as the 12 of the full data are (a gharib book of
  // books.db, no quote, no place on its page), on the one page of such a book the test db holds
  await page.route("**/v1/lookup?*", async (r) => {
    const body = await (await r.fetch()).json();
    for (const found of body.items)
      Object.assign(found.exceptions[0], {
        book: { name: "zajjaj-maani", title: "معاني القرآن وإعرابه", author: "الزجاج" },
        page_id: 842178,
        volume: "1",
        page: "381",
        quote: null,
        end_page: null,
        start_b: null,
        end_b: null,
      });
    await r.fulfill({ json: body });
  });
  await search(page, "راح");
  const badge = flag(item(page, "روح"), "راح");
  await badge.click();
  const proof = await proofOf(badge);
  const ref = proof.getByRole("listitem").nth(0).getByRole("button", { name: "معاني القرآن وإعرابه ١/٣٨١", exact: true });
  await expect(ref).toBeVisible();
  await expect(proof.locator(".quote")).toHaveCount(0);
  await ref.click();
  await expect(page.getByRole("tab", { name: "معاني القرآن وإعرابه" })).toHaveAttribute("aria-selected", "true");
  const shown = page.locator("section.page").filter({ visible: true });
  await expect(shown.getByRole("heading")).toContainText("١/٣٨١");
  await expect(shown.locator(".text")).not.toBeEmpty();
  await expect(shown.locator("mark")).toHaveCount(0);
});

/** The item أبن's UUID, as the API gives it: another root for a changed lookup's proofs. */
async function abn(request: APIRequestContext): Promise<string> {
  const { items } = await (await request.get("/v1/lookup", { params: { q: "أبن" } })).json();
  return items.find((i: { display: string }) => i.display === "أبن").id;
}

/** In a lookup's response, the proofs of its item `display`, and the first of them placing the word under that item. */
type Proof = { form: string; quote: string | null; root: string; root_id: string };
const ownProof = (body: { items: { display: string; exceptions: Proof[] }[] }, display: string) => {
  const found = body.items.find((i) => i.display === display)!;
  return [found.exceptions, found.exceptions.find((e) => e.root === display)!] as const;
};

test("a search matching two words of other letters shows each its own flag and roots, never their union", async ({
  page,
  request,
}) => {
  // the test db has no such search (ابن on the full data: أبن under أبن، بنن، بين and ابن under أبن، بني): one made by
  // listing under روح a word of other letters, «أراح», under أبن too
  const id = await abn(request);
  await page.route("**/v1/lookup?*", async (r) => {
    const body = await (await r.fetch()).json();
    const [proofs, own] = ownProof(body, "روح");
    const arah = { ...own, form: "أراح", quote: "أراح" };
    proofs.push(arah, { ...arah, root: "أبن", root_id: id });
    await r.fulfill({ json: body });
  });
  await search(page, "راح");
  const card = item(page, "روح");
  // two flags, each with its word's own roots: never one of three
  await expect(flags(card)).toHaveCount(2);
  await expect(flags(card).nth(0)).toHaveAccessibleName("راح في مادتين: روح وريح");
  await expect(flags(card).nth(1)).toHaveAccessibleName("أراح في مادتين: روح وأبن");
  await expect(card.getByRole("button", { name: /مواد/ })).toHaveCount(0);
  const arah = flag(card, "أراح", "في مادتين: روح وأبن");
  await arah.click();
  await expect((await proofOf(arah)).getByRole("listitem").locator("b")).toHaveText(["روح", "أبن"]);
  const rah = flag(card, "راح");
  await rah.click();
  await expect(arah).toHaveAttribute("aria-expanded", "false");
  await expect((await proofOf(rah)).getByRole("listitem").locator("b")).toHaveText(["روح", "ريح"]);
  // ريح does not list أراح: its one flag
  await expect(flags(item(page, "ريح"))).toHaveCount(1);
});

test("two vowellings of one word under other roots give its flag all of them, on each item listing either (آل: آلُ and آلٍ)", async ({
  page,
  request,
}) => {
  // the test db's راح has its seven vowellings under روح and ريح alike: one more made, «رَاحِ», under ريح and أبن, and
  // listed by ريح alone, as آلٍ (under ألي، أول) is not by أهل, which lists آلُ (under أهل، أول)
  const id = await abn(request);
  await page.route("**/v1/lookup?*", async (r) => {
    const body = await (await r.fetch()).json();
    const [proofs, own] = ownProof(body, "ريح");
    const rah = { ...own, form: "رَاحِ", quote: "رَاحِ" };
    proofs.push(rah, { ...rah, root: "أبن", root_id: id });
    await r.fulfill({ json: body });
  });
  await search(page, "راح");
  for (const root of ["روح", "ريح"]) {
    const card = item(page, root);
    // one flag for the word's letters, naming its three roots, روح's too, which does not list رَاحِ
    await expect(flags(card)).toHaveCount(1);
    const badge = flag(card, "راح", "في ٣ مواد: روح وريح وأبن");
    await expect(badge).toBeVisible();
    await badge.click();
    const rows = (await proofOf(badge)).getByRole("listitem");
    await expect(rows.locator("b")).toHaveText(["روح", "ريح", "أبن"]);
    await expect(rows.getByRole("button", { name: "أبن", exact: true })).toBeVisible();
    // أبن with its proof; ريح's, on a page it has already, once
    await expect(rows.nth(2).locator("button.ref")).toHaveText(["العين ٣/٢٩٢"]);
    await expect(rows.nth(1).locator("button.ref")).toHaveCount(5);
  }
});

test("راح: either root opens at a row written راح, its meanings shown; back on the fan, its rows written راح are marked", async ({
  page,
}) => {
  await search(page, "راح");
  for (const [root, meaning] of [
    ["روح", "شَدِيد الريحِ"],
    ["ريح", "ذو ريح شديدة"],
  ]) {
    const card = item(page, root);
    // opened at its first row so written in the fan's order, the one with a meaning (7), with no click
    const opened = card.locator(".orb.small button.word");
    await expect(opened).toHaveAccessibleName(/^راحٌ بحثك معنى واحد$/);
    await expect(card.locator(".cards").getByText(ar(meaning), { exact: true })).toBeVisible();
    // back to the root's words (its orb): the opened word in the middle of the arc
    const tree = await openRoot(card);
    const hits = marked(tree);
    await expect(hits.and(page.locator(":enabled")).first()).toBeInViewport();
    // written راح, with or without marks
    for (const form of await hits.locator(".ar").allTextContents())
      expect(form.replace(/[\u064B-\u065F\u0670\u034F]/g, "")).toBe("راح");
    // marked visibly: a border of the branch's colour, not the plain line's
    await expect(hits.first()).toHaveCSS("border-top-width", "2px");
    await expect(hits.first()).toHaveAccessibleName(/بحثك/);
    // the other rows, after the searched ones, are not marked
    const plain = await everyRow(tree, (r) =>
      r.querySelector("button.word:not(:has(.searched))") ? Number(r.dataset.index) : -1,
    );
    await turnTo(tree, plain.find((i) => i >= 0)!);
    await expect(tree.locator("button.word:not(:has(.searched))").first()).toHaveCSS("border-top-width", "1px");
    // one opens to its meanings, the arc turned back to the searched rows (first)
    await turnTo(tree, 0);
    await tree.getByRole("button", { name: /^راحٌ بحثك معنى واحد$/ }).click();
    await expect(tree.getByText(ar(meaning), { exact: true }).first()).toBeVisible();
  }
});

test("the centre lists none of the matched words before the root is clicked, in any markup", async ({
  page,
  request,
}) => {
  const { items } = await (await request.get("/v1/lookup", { params: { q: "الكتاب" } })).json();
  const forms: string[] = items.find((i: { display: string }) => i.display === "كتب").forms;
  expect(forms.length).toBeGreaterThan(1);
  await search(page, "الكتاب");
  const card = item(page, "كتب");
  await expect(card.locator(".counts")).toBeVisible();
  // everything at the centre but the tree (no exception here: كتب's proof would rightly show a form)
  const centre = (await card.locator(":scope > :not(.tree)").allTextContents()).join(" ").normalize("NFC");
  expect(forms.filter((f) => centre.includes(f.normalize("NFC")))).toEqual([]);
});

test("أبو: its badge names ءبو and أبا, greyed, as other spellings; a click shows the entries each has, opening their pages; كتب none; ءبو leads to أبو", async ({
  page,
}) => {
  await search(page, "أبو");
  const card = item(page, "أبو");
  const badge = card.locator("header").getByRole("button", { name: "ويُكتب أيضًا: ءبو وأبا", exact: true });
  await expect(badge).toHaveText("ويُكتب أيضًا: ءبو وأبا");
  for (const spelling of ["ءبو", "أبا"]) {
    const name = badge.locator("bdi", { hasText: spelling });
    await expect(name).toHaveCSS("color", "rgb(123, 143, 138)");
    await expect(name).toHaveAttribute("dir", "rtl");
  }
  await badge.click();
  const proof = await proofOf(badge);
  // each spelling greyed, with the item's entries headed so in its books, each opening its page
  const rows = proof.getByRole("listitem");
  await expect(rows.locator(".variant")).toHaveText(["ءبو", "أبا"]);
  await expect(rows.locator(".variant").first()).toHaveCSS("color", "rgb(123, 143, 138)");
  await expect(rows.nth(0).locator(".cite")).toHaveText([ar("«(ء ب و) :» المصباح المنير في غريب الشرح الكبير ١/٢")]);
  await expect(rows.nth(1).locator("button.ref")).toHaveCount(8);
  await expect(rows.nth(1).locator(".cite").first()).toHaveText(ar("«أَبَا» جمهرة اللغة ١/٢٢٩"));
  await rows.nth(1).getByRole("button", { name: "جمهرة اللغة ١/٢٢٩" }).click();
  await expect(page.getByRole("tab", { name: "جمهرة اللغة" })).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("section.page").getByRole("heading")).toContainText("١/٢٢٩");
  // back on the lexicon, still shown; Escape hides it, the focus back on the badge
  await page.getByRole("tab", { name: "المعجم" }).click();
  await rows.nth(1).locator("button.ref").first().focus();
  await page.keyboard.press("Escape");
  await expect(proof).toHaveCount(0);
  await expect(badge).toBeFocused();

  await search(page, "كتب");
  await expect(item(page, "كتب").getByText("ويُكتب أيضًا")).toHaveCount(0);
  await expect(item(page, "كتب").locator("header button")).toHaveCount(0);
  await search(page, "ءبو");
  await expect(item(page, "أبو")).toBeVisible();
});

test("a book listing a spelling with no entry headed so is named by its title alone; a second click hides the proof", async ({
  page,
}) => {
  // the test db's variants have an entry in each book listing them: جمهرة اللغة's taken out of أبا's, as the full
  // data's 50 variants with fewer entries than books (none for 10) are
  await page.route("**/v1/lookup?*", async (r) => {
    const body = await (await r.fetch()).json();
    for (const found of body.items)
      for (const v of found.variants) v.entries = v.entries.filter((e: { book: { name: string } }) => e.book.name !== "jamhara");
    await r.fulfill({ json: body });
  });
  await search(page, "أبو");
  const badge = item(page, "أبو").locator("header").getByRole("button", { name: "ويُكتب أيضًا: ءبو وأبا", exact: true });
  await badge.click();
  const proof = await proofOf(badge);
  const aba = proof.getByRole("listitem").nth(1);
  // its seven entries, each a reference; جمهرة اللغة by its title, no reference, right-to-left in the row
  await expect(aba.locator("button.ref")).toHaveCount(7);
  await expect(aba.getByRole("button", { name: /^جمهرة اللغة/ })).toHaveCount(0);
  await expect(aba.locator(".cite:not(:has(button))")).toHaveText(["جمهرة اللغة"]);
  await expect(aba.locator(".cite:not(:has(button))")).toHaveAttribute("dir", "rtl");
  // a second click hides it, the focus still on the badge
  await badge.click();
  await expect(proof).toHaveCount(0);
  await expect(badge).toHaveAttribute("aria-expanded", "false");
  await expect(badge).toBeFocused();
});

test("a noun and a particle show their meanings' tree and no words; an unused root its reference only", async ({
  page,
}) => {
  for (const [q, n] of [
    ["بصم", 12],
    ["إذا", 28],
  ] as const) {
    await search(page, q);
    const tree = item(page, q).locator(".tree");
    await expect(tree.locator("button.meaning").first()).toBeVisible();
    // its cards, beside the orb
    const kinds = await tree
      .locator(".cards .row")
      .evaluateAll((rs) => rs.map((r) => r.querySelector("button.node")?.classList.contains("meaning") ?? false));
    expect(kinds.filter((m) => m)).toHaveLength(n);
    await expect(tree.locator("button.word")).toHaveCount(0);
  }
  await search(page, "ج ف ق");
  const card = item(page, "ج ف ق");
  await expect(card.getByText("مادة مهملة لم تستعملها العرب")).toBeVisible();
  await expect(card.getByRole("button", { name: "جمهرة اللغة" })).toBeVisible();
  await expect(card.locator(".tree")).toHaveCount(0);
});

test("ززززز is found nowhere", async ({ page }) => {
  await search(page, "ززززز");
  await expect(page.getByText("لا توجد «ززززز» في المعجم ولا في الكتب.")).toBeVisible();
});

test("تحتاج: not explained, a tab per book with its hits in context; a hit opens its page; تح is too short", async ({
  page,
}) => {
  await search(page, "تحتاج");
  await expect(page.getByText("«تحتاج» غير مشروحة في المعجم؛ هذه مواضعها في الكتب.")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
  const lisan = page.getByRole("tab", { name: /لسان العرب/ });
  await expect(lisan).toHaveAttribute("aria-selected", "true");
  const hits = page.getByRole("tabpanel", { name: /لسان العرب/ });
  await expect(hits.locator("li")).not.toHaveCount(0);
  await expect(hits.locator("li mark").first()).toHaveText(ar("تَحْتاجَ"));
  await expect(hits.locator(".context").first()).toHaveAttribute("dir", "rtl");

  await page.getByRole("tab", { name: /مجمع بحار الأنوار/ }).click();
  await expect(
    page
      .getByRole("tabpanel", { name: /مجمع بحار الأنوار/ })
      .locator("li mark")
      .first(),
  ).toBeVisible();
  await expect(hits).toBeHidden();

  await lisan.click();
  await hits.getByRole("button", { name: "لسان العرب ١/٢٠٨" }).first().click();
  const tab = page.getByRole("tab", { name: "لسان العرب ١/٢٠٨", exact: true });
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("section.page mark")).toHaveText(ar("تَحْتاجَ"));
  await expect(page.locator("section.page mark")).toBeInViewport();
  await page.getByRole("tab", { name: "المعجم" }).click();
  await expect(hits).toBeVisible();

  await search(page, "تح");
  await expect(page.getByText("الكلمة قصيرة جدًا للبحث في الكتب (ثلاثة أحرف على الأقل).")).toBeVisible();
});
