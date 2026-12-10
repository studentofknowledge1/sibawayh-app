import { expect, test, type Locator, type Page } from "@playwright/test";
import { ar, item, openRoot, reach, search, start, wordNamed } from "./ui";

// every bundled font sets a line of Arabic on one baseline, as the reader sees it. The layout
// puts every word on the line's baseline in every font; the drawing does not always (WebKit draws a whole word
// moved by its last character's vertical offset). So the words are found where they are drawn: on a screenshot, each
// Arabic word's ink, row by row, laid on the same word drawn on a canvas on a known baseline; on one line they agree.
const FONTS = ["Amiri", "Scheherazade New", "Lateef", "Harmattan", "KacstNaskh"] as const;
/** The most a word's drawn baseline may stray from the others' on its line, in CSS px. */
const TOLERANCE = 2;

/** The widest gap, in CSS px, between the drawn baselines of two words on one line of the elements. */
async function baselineSpread(page: Page, els: Locator): Promise<{ px: number; words: string; lines: number; final: string[] }> {
  const words = await els.evaluateAll((nodes) => {
    const out: { word: string; x: number; y: number; w: number; h: number; font: string }[] = [];
    for (const root of nodes) {
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      const font = (el: Element) => {
        const cs = getComputedStyle(el);
        return `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
      };
      while (walker.nextNode()) {
        const t = walker.currentNode as Text;
        for (const m of t.data.matchAll(/\S+/g)) {
          // an Arabic word of three letters or more, punctuation aside, with the joiner after a final mark
          if (!/^[\u0621-\u064A\p{M}]{3,}\u200C?$/u.test(m[0]) || m[0].replace(/[\p{M}\u200C]/gu, "").length < 3) continue;
          const r = document.createRange();
          r.setStart(t, m.index);
          // the joiner left out: a font without it takes it from the next font, whose line box differs
          r.setEnd(t, m.index + m[0].replace(/\u200C$/, "").length);
          const rects = r.getClientRects();
          const q = rects[0];
          if (rects.length !== 1 || q.bottom < 0 || q.top > innerHeight || q.left < 0 || q.right > innerWidth) continue;
          out.push({ word: m[0], x: q.left, y: q.top, w: q.width, h: q.height, font: font(t.parentElement!) });
        }
      }
    }
    return out;
  });
  const shot = (await page.screenshot()).toString("base64");
  return page.evaluate(
    async ([png, words]) => {
      const img = new Image();
      img.src = `data:image/png;base64,${png}`;
      await img.decode();
      const k = img.width / innerWidth;
      const c = document.createElement("canvas");
      c.width = img.width;
      c.height = img.height;
      const g = c.getContext("2d", { willReadFrequently: true })!;
      g.drawImage(img, 0, 0);
      const { data } = g.getImageData(0, 0, c.width, c.height);
      // a word's ink, row by row, on the screenshot and on a canvas where the same word is drawn on a known baseline:
      // the shift that best lays one on the other is where the word's baseline is drawn, whatever its shape
      const profile = (d: Uint8ClampedArray, width: number, x0: number, x1: number, y0: number, y1: number) => {
        const p: number[] = [];
        for (let y = y0; y < y1; y++) {
          let n = 0;
          for (let x = x0; x < x1; x++) {
            const i = (y * width + x) * 4;
            if (Math.abs(d[i] - d[i + 2]) < 60 && d[i] + d[i + 1] + d[i + 2] < 3 * 110) n++;
          }
          p.push(n);
        }
        return p;
      };
      const probe = document.createElement("canvas");
      const pg = probe.getContext("2d", { willReadFrequently: true })!;
      const lines = new Map<number, { word: string; base: number }[]>();
      for (const w of words) {
        const [x0, x1, top] = [Math.round(w.x * k), Math.round((w.x + w.w) * k), Math.round(w.y * k)];
        const page = profile(data, c.width, x0, x1, top, Math.min(c.height, Math.round((w.y + w.h) * k)));
        // the canvas: the word's box, its baseline in the middle of a band twice as tall
        probe.width = x1 - x0;
        probe.height = 2 * page.length;
        pg.fillStyle = "#fff";
        pg.fillRect(0, 0, probe.width, probe.height);
        pg.font = w.font.replace(/[\d.]+px/, (px) => `${parseFloat(px) * k}px`);
        pg.direction = "rtl";
        pg.textAlign = "right";
        pg.fillStyle = "#000";
        // WebKit's canvas draws a word as its text does: the probe always ends in the joiner, which keeps a word
        // on its baseline (measured against Chromium, which draws every word on it)
        pg.fillText(w.word.replace(/\p{M}$/u, "$&\u200C"), probe.width, page.length);
        const own = profile(pg.getImageData(0, 0, probe.width, probe.height).data, probe.width, 0, probe.width, 0, probe.height);
        let best = -1;
        let shift = 0;
        for (let s = 0; s <= page.length; s++) {
          let dot = 0;
          for (let y = 0; y < page.length; y++) dot += page[y] * own[y + s];
          if (dot > best) [best, shift] = [dot, s];
        }
        // the canvas baseline, row page.length, lies at row page.length - shift of the word's box
        const base = (top + page.length - shift) / k;
        const key = Math.round(w.y);
        if (!lines.has(key)) lines.set(key, []);
        lines.get(key)!.push({ word: w.word, base });
      }
      // the words measured that end in a haraka
      const final = words.filter((w) => /\p{M}\u200C?$/u.test(w.word)).map((w) => w.word);
      let worst = { px: 0, words: "", lines: 0, final };
      for (const l of lines.values()) {
        if (l.length < 2) continue;
        worst.lines++;
        const lo = l.reduce((a, b) => (a.base < b.base ? a : b));
        const hi = l.reduce((a, b) => (a.base > b.base ? a : b));
        if (hi.base - lo.base > worst.px)
          worst = { ...worst, px: hi.base - lo.base, words: `${hi.word} below ${lo.word}` };
      }
      return worst;
    },
    [shot, words] as const,
  );
}

async function useFont(page: Page, font: string): Promise<void> {
  await page.evaluate(async (f) => {
    document.documentElement.style.setProperty("--arabic", `"${f}"`);
    await document.fonts.load(`20px "${f}"`, "الكِتابُ «١»");
    await document.fonts.ready;
  }, font);
}

for (const font of FONTS) {
  test(`11.3 ${font}: a book page is drawn on one baseline, line by line`, async ({ page }) => {
    // tall enough for lines with two words measured in the tallest font (Scheherazade New)
    await page.setViewportSize({ width: 1280, height: 1600 });
    await start(page);
    await search(page, "كتب");
    // a page with اللَّهُ, a word ending in a haraka that WebKit drew off the line in every font, Amiri too, before
    // the joiner: al-Mufradat's, for the meaning «ما أثبت فيه أعمال العباد» of الْكِتابِ
    const tree = await openRoot(item(page, "كتب"));
    const word = tree.getByRole("button", { name: wordNamed("الْكِتابِ") });
    await (await reach(tree, "الْكِتابِ", word)).first().click();
    await tree.getByRole("button", { name: /^ما أثبت فيه أعمال العباد/ }).first().click();
    await tree.locator(".arc button.ref", { hasText: "المفردات في غريب القرآن" }).first().click();
    await tree.getByRole("button", { name: "افتح الصفحة في تبويب" }).click();
    const tab = page.getByRole("tabpanel").filter({ has: page.locator(".page") });
    await expect(tab.locator(".text")).toBeVisible();
    await useFont(page, font);
    // its line with اللَّهُ in the middle of the window
    await tab.locator(".text").evaluate((el) => {
      const t = el.firstChild as Text;
      const r = document.createRange();
      r.setStart(t, t.data.indexOf("اللَّهُ"));
      r.collapse(true);
      let box: HTMLElement | null = el;
      while (box && !(box.scrollHeight > box.clientHeight && getComputedStyle(box).overflowY !== "visible"))
        box = box.parentElement;
      (box ?? document.scrollingElement!).scrollBy(0, r.getBoundingClientRect().top - innerHeight / 2);
    });
    const s = await baselineSpread(page, tab.locator(".text"));
    expect(s.lines, "lines measured").toBeGreaterThan(0);
    // among them اللَّهُ or اللهَ (a haraka above), which Amiri too drew off the line
    expect(s.final.some((w) => /^الل\p{M}*ه\p{M}+/u.test(w)), s.final.join(" ")).toBe(true);
    expect(s.px, s.words).toBeLessThanOrEqual(TOLERANCE);
  });
}

// the joiner keeps a word whole in every font. Were it a character the bundled font lacks (U+034F, up to 1.0.2), a
// family that has the word's last letter, its haraka and the joiner (a generic serif: FreeSerif; DejaVu Sans),
// WebKit would draw those three in it, cut from the word and wider. Drawn whole, the joiner adds no width.
for (const font of FONTS) {
  test(`11.3 ${font}: a word ending in a haraka is drawn whole with its joiner`, async ({ page }) => {
    await start(page);
    await useFont(page, font);
    const widths = await page.evaluate(
      (words) =>
        words.map((w) => {
          const s = document.createElement("span");
          s.dir = "rtl";
          s.lang = "ar";
          s.style.fontSize = "48px";
          document.body.append(s);
          s.textContent = w[0];
          const plain = s.getBoundingClientRect().width;
          s.textContent = w[1];
          const joined = s.getBoundingClientRect().width;
          s.remove();
          return { word: w[0], plain, joined };
        }),
      ["أصلٌ", "مَعْرُوفٌ", "اللَّهُ", "الكِتابُ"].map((w) => [w, ar(w)]),
    );
    for (const w of widths) expect(Math.abs(w.joined - w.plain), w.word).toBeLessThan(0.5);
  });
}
