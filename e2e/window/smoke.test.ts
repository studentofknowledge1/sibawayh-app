// The smoke test of the installed app's own window, driven through tauri-driver and WebKitWebDriver (W3C WebDriver
// over HTTP, no client library). Run by tools/window-test.sh, which unpacks a package in a folder of its own, blocks
// the network and watches it, and gives the app a fresh data folder (the first run).
// $APP: the installed binary; $EXPORT: where the export is saved; $WEBDRIVER: tauri-driver's address; $SHOTS: a
// folder for the fonts' screenshots (none without it).
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { after, before, test } from "node:test";

const WD = process.env.WEBDRIVER ?? "http://127.0.0.1:4444";
const APP = process.env.APP!;
const EXPORT = process.env.EXPORT!;
const ELEMENT = "element-6066-11e4-a52e-4f735466cecf";

let session = "";

async function wd<T>(method: string, path: string, body?: unknown): Promise<T> {
  const r = await fetch(`${WD}/session${session && `/${session}`}${path}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = (await r.json()) as { value: T & { error?: string; message?: string } };
  if (!r.ok) throw new Error(`${method} ${path}: ${json.value.error}: ${json.value.message}`);
  return json.value;
}

/** Runs `script` in the page (its `arguments` are `args`) and gives its result. */
const run = <T>(script: string, ...args: unknown[]) => wd<T>("POST", "/execute/sync", { script, args });

/** Asks `script` again until it gives a truthy value, for at most `ms`. */
async function until<T>(what: string, script: string, ms = 10_000, ...args: unknown[]): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = await run<T>(script, ...args).catch(() => undefined);
    if (v) return v;
    if (Date.now() > end) throw new Error(`${what}: not within ${ms} ms`);
    await new Promise((r) => setTimeout(r, 200));
  }
}

/** The first element `css` finds whose text is `text` (or any, without it), once there. */
const find = (css: string, text?: string, ms?: number) =>
  until<{ [ELEMENT]: string }>(
    `${css} «${text ?? ""}»`,
    `return [...document.querySelectorAll(arguments[0])].find((e) => arguments[1] == null || e.textContent.trim() === arguments[1]) ?? null`,
    ms,
    css,
    text ?? null,
  );

const click = async (css: string, text?: string) =>
  wd("POST", `/element/${(await find(css, text))[ELEMENT]}/click`, {});

before(async () => {
  const s = await wd<{ sessionId: string }>("POST", "", {
    capabilities: { alwaysMatch: { "tauri:options": { application: APP } } },
  });
  session = s.sessionId;
});

after(async () => {
  if (session) await wd("DELETE", "");
});

test("the first run shows the welcome and the build's progress by step, then the search field is ready", async () => {
  await find("section.welcome", undefined, 30_000);
  const welcome = await run<string>(`return document.querySelector("section.welcome").innerText`);
  assert.match(welcome, /موسوعة سيبويه للعربية الفصحى/);
  const step = await until<string>(
    "a progress bar",
    `return document.querySelector("progress")?.getAttribute("aria-label")`,
    30_000,
  );
  assert.ok(["فكّ الضغط", "بناء الفهارس", "بناء البحث", "بناء فهرس المواد والكلمات"].includes(step), step);
  // the build over (the full dbs: minutes), the welcome closed, the field takes the word
  await until("the build's end", `return !document.querySelector("progress")`, 15 * 60_000);
  await until("the search field", `return !document.querySelector("input[type=search]:disabled")`);
  for (;;) {
    const next = await run<{ [ELEMENT]: string } | null>(
      `return [...document.querySelectorAll("section.welcome button")].find((b) => ["التالي", "ابدأ"].includes(b.textContent.trim())) ?? null`,
    );
    if (!next) break;
    await wd("POST", `/element/${next[ELEMENT]}/click`, {});
  }
});

test("a lookup of كتب gives its root; a word opens to its meanings", async () => {
  const box = await find("input[type=search]");
  await wd("POST", `/element/${box[ELEMENT]}/value`, { text: "كتب\uE007" });
  // the card is named by its heading: the test marks it, to find what is in it
  await until(
    "the card of كتب",
    `const a = [...document.querySelectorAll("article.item")].find((a) => a.querySelector("h2").textContent.trim() === "كتب");
     a?.setAttribute("data-test", "ktb"); return !!a`,
  );
  await click(`article[data-test=ktb] .tree .root`);
  await click(`article[data-test=ktb] .tree button.word:not(.grey)`);
  await find(`article[data-test=ktb] .tree button.meaning`);
});

test("11.3 each font draws the top bar and the content", async () => {
  // in the top bar's menu
  await click(`nav button[aria-label="القائمة"]`);
  await click("nav button", "الإعدادات");
  for (const font of ["Scheherazade New", "Lateef", "Harmattan", "KacstNaskh", "Amiri"]) {
    await run(
      `const s = [...document.querySelectorAll("select")].find((s) => [...s.options].some((o) => o.value === arguments[0]));
       s.value = arguments[0]; s.dispatchEvent(new Event("change", { bubbles: true }))`,
      font,
    );
    // once the font is applied and its Arabic face loaded
    const drawn = await until<{ bar: string[]; text: string }>(
      `the font ${font}`,
      `const f = arguments[0], fam = (e) => getComputedStyle(e).fontFamily.replaceAll('"', "");
       if (!document.documentElement.style.getPropertyValue("--arabic").includes(f)) return null;
       if (!document.fonts.check("16px '" + f + "'", "سبب")) return null;
       return {
         bar: [...document.querySelectorAll("header button:not([lang=en])")].map(fam),
         text: fam(document.querySelector("article[data-test=ktb] h2")),
       }`,
      10_000,
      font,
    );
    for (const f of [...drawn.bar, drawn.text]) assert.ok(f.startsWith(`${font},`), `${font}: ${f}`);
    // how it draws the harakat is for the eye: with $SHOTS, a meaning's card in each font
    if (process.env.SHOTS) {
      await new Promise((r) => setTimeout(r, 500));
      const card = await find(`article[data-test=ktb] .cards li`);
      const png = await wd<string>("GET", `/element/${card[ELEMENT]}/screenshot`);
      writeFileSync(`${process.env.SHOTS}/font-${font.replaceAll(" ", "-")}.png`, Buffer.from(png, "base64"));
    }
  }
});

test("a copy puts the text with its citation on the clipboard", async () => {
  const head = await run<string>(
    `return document.querySelector('article[data-test=ktb] button[aria-label^="انسخ «"]').getAttribute("aria-label")`,
  );
  await click(`article[data-test=ktb] button[aria-label="${head}"]`);
  await find(".copied", "نُسخ.");
  // the page may not read the clipboard (readText is refused): Ctrl+V pastes it into a textarea of the test's own
  const area = await run<{ [ELEMENT]: string }>(
    `const a = document.createElement("textarea"); document.body.append(a); return a`,
  );
  await wd("POST", `/element/${area[ELEMENT]}/click`, {});
  await wd("POST", `/element/${area[ELEMENT]}/value`, { text: "\uE009v\uE000" });
  const text = await run<string>(`const a = arguments[0], v = a.value; a.remove(); return v`, area);
  const meaning = head.slice("انسخ «".length, head.lastIndexOf("»"));
  assert.ok(text.startsWith(`${meaning}\n— `), text);
});

test("a reference opens its page, the quote highlighted", async () => {
  await click(`article[data-test=ktb] button.ref`);
  const mark = await find(`[role=tabpanel] .text mark`);
  assert.ok(await wd<string>("GET", `/element/${mark[ELEMENT]}/text`));
});

test("the export opens the save dialog; the file is written where it says", async () => {
  // in the top bar's menu
  await click(`nav button[aria-label="القائمة"]`);
  await click("nav button", "بياناتي");
  await click("button", "صدّر");
  // the GTK save dialog is the system's, outside the page: tools/window-test.sh types the path into it ($EXPORT)
  const saved = await find("[role=status] bdi", undefined, 60_000);
  assert.equal(await wd<string>("GET", `/element/${saved[ELEMENT]}/text`), EXPORT);
});
