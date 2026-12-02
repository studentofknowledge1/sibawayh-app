import { expect, type Locator, type Page } from "@playwright/test";

/** Db text as the app draws it, for a locator by its text or name. */
export { onLine as ar } from "../../src/lib/text";

/** The Arabic interface's strings: a count as the screen says it (its forms are Vitest's, count.test.ts). */
export { ar as arabic } from "../../src/lib/i18n/ar";

/** A word's button by its form, whatever its count of meanings, for a locator by name. */
export const wordNamed = (form: string): RegExp => new RegExp(`^${form} (معنى واحد|معنيان|[٠-٩]+ (معانٍ|معنًى|معنى))$`);

/** A number, or the db's volume or page, as the Arabic interface writes it: in Arabic digits. */
export const arabicDigits = (s: string | number): string => String(s).replace(/[0-9]/g, (d) => "٠١٢٣٤٥٦٧٨٩"[Number(d)]);

/** The built frontend, served by `vite preview` (playwright.config.ts). */
export const UI = `http://127.0.0.1:${process.env.E2E_UI_PORT ?? 28481}/`;

/** Opens the app: the search field is ready (the first-run build is over: the `ready` project, playwright.config.ts). */
export async function start(page: Page): Promise<void> {
  await page.goto(UI);
  await expect(page.getByRole("searchbox")).toBeEnabled({ timeout: 10_000 });
}

/** The top bar's menu, in either interface: opened, its entries shown. */
export async function menu(page: Page): Promise<void> {
  await page.getByRole("button", { name: /^(القائمة|Menu)$/ }).click();
}

/** Picks an entry of the top bar's menu: a panel, or the language. */
export async function fromMenu(page: Page, name: string): Promise<void> {
  await menu(page);
  await page.getByRole("button", { name, exact: true }).click();
}

/** The parts of "my data" ticked are exactly `parts`, by their Arabic names. */
export async function ticked(panel: Locator, parts: string[]): Promise<void> {
  for (const p of ["الترجمات", "العلامات", "السجل", "الإعدادات"]) {
    const box = panel.getByRole("checkbox", { name: p });
    await (parts.includes(p) ? expect(box).toBeChecked() : expect(box).not.toBeChecked());
  }
}

/** Types the whole word, then Enter. */
export async function search(page: Page, q: string): Promise<void> {
  const box = page.getByRole("searchbox");
  await box.fill(q);
  await box.press("Enter");
}

/** An item at the centre, by its name. */
export const item = (page: Page, name: string): Locator => page.getByRole("article", { name, exact: true });

/** Opens a root into its words, once its stage has grown to the fan's. */
export async function openRoot(card: Locator): Promise<Locator> {
  await card.locator(".tree .root").click();
  await expect(card.locator(".tree button.word").first()).toBeVisible();
  await settled(card);
  return card.locator(".tree");
}

/** Waits for an item's stage to keep its height (it grows to the fan's over 300 ms when something fans out): what
 * is clicked then is where it stays, and Playwright need not scroll to reach a moving target. */
export async function settled(card: Locator): Promise<void> {
  const stage = card.locator(".tree .stage");
  let last = -1;
  await expect
    .poll(
      async () => {
        const [h, was] = [(await stage.boundingBox())?.height ?? -1, last];
        last = h;
        return h === was;
      },
      { intervals: [100] },
    )
    .toBe(true);
}

/** Keeps what the app puts on the clipboard, in `window.copied`: the web Clipboard API checked the same way in
 * Chromium and WebKit, whose clipboards Playwright cannot read alike. */
export async function clipboard(page: Page): Promise<() => Promise<string | undefined>> {
  await page.addInitScript(() => {
    const w = window as unknown as { copied?: string };
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: async (text: string) => void (w.copied = text) },
    });
  });
  return () => page.evaluate(() => (window as unknown as { copied?: string }).copied);
}

/** «نُسخ.» after a copy: in a bubble beside `control` (above it or below it, over its inline
 * span), the control where it was (the layout unmoved), said by the polite live region and not in the bar under the
 * header; gone after about 1.5 s. A menu's entry, gone with its menu, is not given. */
export async function saidCopied(page: Page, control?: Locator): Promise<void> {
  const before = await control?.boundingBox();
  const bubble = page.locator(".copied");
  await expect(bubble).toHaveText("نُسخ.");
  // one read of the page while the bubble is up: separate reads can outlast its 1.5 s on a busy WebKit
  const now = await page.evaluate(() => {
    const r = document.querySelector(".copied")?.getBoundingClientRect();
    return {
      box: r && { x: r.x, y: r.y, width: r.width, height: r.height },
      said: document.querySelector("p[aria-live=polite]")?.textContent,
      statuses: document.querySelectorAll("[role=status]").length,
    };
  });
  expect(now.box, "the bubble still up").toBeTruthy();
  expect(now.said).toBe("نُسخ.");
  expect(now.statuses).toBe(0);
  if (control && before) {
    expect(await control.boundingBox()).toEqual(before);
    const b = now.box!;
    expect(b.x < before.x + before.width && before.x < b.x + b.width, "over the control's span").toBe(true);
    const gap = b.y >= before.y ? b.y - (before.y + before.height) : before.y - (b.y + b.height);
    expect(gap, "beside the control").toBeGreaterThanOrEqual(0);
    expect(gap, "beside the control").toBeLessThan(12);
  }
  await expect(bubble).toHaveCount(0, { timeout: 3000 });
  await expect(page.locator("p[aria-live=polite]")).toHaveText("");
}

/** Plays a reader who has not closed the welcome yet: `GET /v1/settings` answers `welcomed` false
 * until the page sends `welcomed: true`, which goes through (the server's user.db has it already: ready.setup.ts).
 * Returns whether the page has sent it. */
export async function unwelcomed(page: Page): Promise<() => boolean> {
  let closed = false;
  await page.route("**/v1/settings", async (r) => {
    const method = r.request().method();
    if (method === "POST" && r.request().postDataJSON()?.welcomed === true) closed = true;
    if (method !== "GET" || closed) return r.continue();
    const response = await r.fetch();
    await r.fulfill({ response, json: { ...(await response.json()), welcomed: false } });
  });
  return () => closed;
}

/** Turns a tree's arc by `items`, as the wheel does, and waits two frames. */
const turn = `async (t, items) => {
  const arc = t.querySelector(".arc");
  const step = parseFloat(arc.querySelector(".row").style.height);
  t.querySelector(".stage").dispatchEvent(new WheelEvent("wheel", { deltaY: items * step, bubbles: true, cancelable: true }));
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
}`;

/** Turns a tree's arc to have its item `index` in the middle. */
export async function turnTo(tree: Locator, index: number): Promise<void> {
  await tree.evaluate(
    async (t, [index, turnSrc]) => {
      const turn = new Function(`return ${turnSrc}`)() as (t: Element, n: number) => Promise<void>;
      await turn(t, index - Number(t.querySelector<HTMLElement>(".arc")!.dataset.at));
    },
    [index, turn] as const,
  );
}

/** Every item of a tree's arc, in order, as `read` gives it: the arc draws only the items on it, so
 * it is turned over its whole length and each item read once it is drawn, by its index. */
export async function everyRow<T>(tree: Locator, read: (row: HTMLElement) => T): Promise<T[]> {
  const found = await tree.evaluate(
    async (t, [src, turnSrc]) => {
      const f = new Function(`return ${src}`)() as (row: HTMLElement) => unknown;
      const turn = new Function(`return ${turnSrc}`)() as (t: Element, n: number) => Promise<void>;
      const seen = new Map<number, unknown>();
      await turn(t, -1e6);
      for (;;) {
        const before = seen.size;
        for (const r of t.querySelectorAll<HTMLElement>(".arc .row")) seen.set(Number(r.dataset.index), f(r));
        if (seen.size === before) break;
        await turn(t, 10);
      }
      return [...seen].sort((a, b) => a[0] - b[0]).map((e) => e[1]);
    },
    [read.toString(), turn] as const,
  );
  return found as T[];
}

/** An item's element in a tree's arc, turned to the middle of the arc (the arc draws the items on it):
 * the arc turns from its start to the next item after the last reached whose Arabic text is `form`, until
 * `target` is drawn. */
export async function reach(tree: Locator, form: string, target: Locator): Promise<Locator> {
  let after = -1;
  while ((await target.count()) === 0) {
    after = await tree.evaluate(
      async (t, [form, after, turnSrc]) => {
        const turn = new Function(`return ${turnSrc}`)() as (t: Element, n: number) => Promise<void>;
        const at = () => Number(t.querySelector<HTMLElement>(".arc")!.dataset.at);
        await turn(t, after + 1 - at());
        for (let last = -1; ; ) {
          for (const r of t.querySelectorAll<HTMLElement>(".arc .row")) {
            const i = Number(r.dataset.index);
            if (i > after && [...r.querySelectorAll(".ar")].some((a) => a.textContent?.replaceAll("\u034F", "") === form)) {
              await turn(t, i - at());
              return i;
            }
          }
          if (at() === last) throw new Error(`no item «${form}» in the arc`);
          last = at();
          await turn(t, 10);
        }
      },
      [form, after, turn] as const,
    );
  }
  return target;
}
