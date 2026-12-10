/// <reference types="node" />
// Every character the window draws in Arabic text is in a bundled font: none is left to the system's fonts, which
// differ from machine to machine (where a system font has a word's last letter, its mark and a character the
// chosen font lacks, WebKit draws those in it, cut from the word; where none has it, a box). Read from the font files
// the app ships and the font list of styles.css, checked against every character of the dbs' text: the test dbs,
// and data/'s when it is there.
import { DatabaseSync } from "node:sqlite";
import { existsSync, readFileSync } from "node:fs";
import { inflateSync } from "node:zlib";
import { describe, expect, test } from "vitest";
import { FONTS } from "./ui.svelte";
import { JOINER, onLine } from "./text";
import { LETTERS, MARKS } from "./keys";

/** The code points a TrueType font's cmap maps to a glyph (formats 4 and 12, Unicode subtables). */
function cmap(font: Buffer): Set<number> {
  const tables = new Map<string, Buffer>();
  if (font.toString("latin1", 0, 4) === "wOFF") {
    for (let i = 0, n = font.readUInt16BE(12); i < n; i++) {
      const at = 44 + i * 20;
      const [offset, comp, orig] = [font.readUInt32BE(at + 4), font.readUInt32BE(at + 8), font.readUInt32BE(at + 12)];
      const data = font.subarray(offset, offset + comp);
      tables.set(font.toString("latin1", at, at + 4), comp < orig ? inflateSync(data) : data);
    }
  } else {
    for (let i = 0, n = font.readUInt16BE(4); i < n; i++) {
      const at = 12 + i * 16;
      const [offset, length] = [font.readUInt32BE(at + 8), font.readUInt32BE(at + 12)];
      tables.set(font.toString("latin1", at, at + 4), font.subarray(offset, offset + length));
    }
  }
  const t = tables.get("cmap")!;
  const out = new Set<number>();
  for (let i = 0, n = t.readUInt16BE(2); i < n; i++) {
    const [platform, encoding, offset] = [t.readUInt16BE(4 + i * 8), t.readUInt16BE(6 + i * 8), t.readUInt32BE(8 + i * 8)];
    if (!(platform === 0 || (platform === 3 && (encoding === 1 || encoding === 10)))) continue;
    const s = t.subarray(offset);
    if (s.readUInt16BE(0) === 4) {
      const segs = s.readUInt16BE(6) / 2;
      const [ends, starts, deltas, ranges] = [14, 16 + segs * 2, 16 + segs * 4, 16 + segs * 6];
      for (let k = 0; k < segs; k++) {
        const [end, start, delta, range] = [
          s.readUInt16BE(ends + k * 2),
          s.readUInt16BE(starts + k * 2),
          s.readInt16BE(deltas + k * 2),
          s.readUInt16BE(ranges + k * 2),
        ];
        for (let c = start; c <= end && c !== 0xffff; c++) {
          const g = range ? s.readUInt16BE(ranges + k * 2 + range + (c - start) * 2) : c;
          if (range && !g) continue;
          if ((g + delta) & 0xffff) out.add(c);
        }
      }
    } else if (s.readUInt16BE(0) === 12) {
      for (let k = 0, n = s.readUInt32BE(12); k < n; k++) {
        const [start, end, glyph] = [s.readUInt32BE(16 + k * 12), s.readUInt32BE(20 + k * 12), s.readUInt32BE(24 + k * 12)];
        for (let c = start; c <= end; c++) if (glyph + c - start) out.add(c);
      }
    }
  }
  return out;
}

/** A bundled font's code points, each weight: a @fontsource package's subsets, each within its unicode-range. */
function fontsource(pkg: string, weight: number): Set<number> {
  const dir = `node_modules/@fontsource/${pkg}`;
  const out = new Set<number>();
  for (const face of readFileSync(`${dir}/${weight}.css`, "utf8").matchAll(/@font-face\s*{([^}]*)}/g)) {
    const file = face[1].match(/url\(\.\/files\/([^)]+)\.woff2\)/)![1];
    const ranges = face[1]
      .match(/unicode-range:\s*([^;]+);/)![1]
      .split(",")
      .map((r) => r.trim().slice(2).split("-").map((h) => parseInt(h, 16)));
    for (const c of cmap(readFileSync(`${dir}/files/${file}.woff`))) {
      if (ranges.some(([a, b = a]) => a <= c && c <= b)) out.add(c);
    }
  }
  return out;
}

const KACST = cmap(readFileSync("src/fonts/KacstNaskh.ttf"));
/** Each bundled font's code points, by weight (KacstNaskh has one: its bold is synthesized). */
const covers: Record<string, Record<400 | 700, Set<number>>> = Object.fromEntries(
  FONTS.map((f) => [
    f,
    f === "KacstNaskh"
      ? { 400: KACST, 700: KACST }
      : { 400: fontsource(f.toLowerCase().replace(/ /g, "-"), 400), 700: fontsource(f.toLowerCase().replace(/ /g, "-"), 700) },
  ]),
);

/** styles.css's font list for Arabic text, var(--arabic) being the chosen font. */
const families = readFileSync("src/styles.css", "utf8")
  .match(/\[lang="ar"\]\s*{\s*font-family:\s*([^;]+);/)![1]
  .split(",")
  .map((f) => f.trim().replace(/^"|"$/g, ""));

/** Every distinct character of a db's text columns, with a place it is found in. */
function characters(path: string, into: Map<string, string>): void {
  const db = new DatabaseSync(path, { readOnly: true });
  const tables = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '%fts%'").all();
  for (const { name } of tables as { name: string }[]) {
    const columns = db.prepare(`SELECT name, type FROM pragma_table_info('${name}')`).all() as { name: string; type: string }[];
    for (const c of columns.filter((c) => ["TEXT", ""].includes(c.type.toUpperCase()))) {
      for (const row of db.prepare(`SELECT "${c.name}" AS v FROM "${name}" WHERE typeof("${c.name}") = 'text'`).iterate()) {
        for (const ch of new Set((row as { v: string }).v)) {
          if (ch > "\u007f" && !into.has(ch)) into.set(ch, `${path} ${name}.${c.name}`);
        }
      }
    }
  }
  db.close();
}

const hex = (ch: string) => `U+${ch.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}`;
/** A mark or a format character, or a letter that joins: drawn in another font than its word's, it is cut from it. */
const inWord = (ch: string) => /[\p{M}\p{Cf}\u0620-\u064A\u066E-\u06D3\u06D5\u06EE\u06EF\u06FA-\u06FC\u06FF]/u.test(ch);
/** Arabic script, or its presentation forms and ligatures (the honorifics ﷺ ﵁ …). */
const arabic = (ch: string) => /[\u0600-\u06FF\u0750-\u077F\u0870-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/u.test(ch);

/** The one exception: KacstNaskh has no Persian letters (پ چ ک گ), which a few quotes and pages of a Persian word
 * have (32 in all, measured 2026-12-10), nor the alif wasla (ٱ) and the rarer marks of vocalized texts (dagger alif,
 * madda, hamza above and below), which the keyboard has; in it, those are drawn in Scheherazade New. */
const KACST_LACKS = new Set([0x067e, 0x0686, 0x06a9, 0x06af, 0x0671, 0x0670, 0x0653, 0x0654, 0x0655]);

/** What a font of the list lacks: in-word characters the chosen font must have, others some font of the list. */
function lacking(chars: Map<string, string>): string[] {
  const out: string[] = [];
  for (const font of FONTS) {
    for (const weight of [400, 700] as const) {
      const list = families.map((f) => (f === "var(--arabic)" ? font : f));
      for (const [ch, where] of chars) {
        const c = ch.codePointAt(0)!;
        if (font === "KacstNaskh" && KACST_LACKS.has(c) && list.some((f) => covers[f]?.[weight].has(c))) continue;
        if (inWord(ch) && !covers[font][weight].has(c)) out.push(`${font} ${weight} lacks ${hex(ch)} (${where})`);
        else if (arabic(ch) && !list.some((f) => covers[f]?.[weight].has(c))) {
          out.push(`${list.join(", ")} ${weight}: none has ${hex(ch)} (${where})`);
        }
      }
    }
  }
  return out;
}

test("the list styles.css draws Arabic in: the chosen font, then bundled fonts only", () => {
  expect(families[0]).toBe("var(--arabic)");
  for (const f of families.slice(1)) expect(FONTS, f).toContain(f);
});

test("every bundled font has the joiner drawn after a word-final mark", () => {
  expect(onLine("كَتَبَ")).toBe(`كَتَبَ${JOINER}`);
  for (const font of FONTS) for (const w of [400, 700] as const) expect(covers[font][w].has(JOINER.codePointAt(0)!), `${font} ${w}`).toBe(true);
});

test("the test dbs' text and the keyboard's keys: every character drawn by a bundled font", () => {
  const chars = new Map<string, string>([[JOINER, "src/lib/text.ts"]]);
  // the keys, the marks drawn on a tatweel
  for (const ch of [...LETTERS.flat(), ...MARKS.map(([, m]) => m), "ـ"]) chars.set(ch, "src/lib/keys.ts");
  for (const db of ["testdata/lexicon.db", "testdata/books.db"]) characters(db, chars);
  expect(lacking(chars)).toEqual([]);
});

describe.skipIf(!existsSync("data/lexicon.db") || !existsSync("data/books.db"))("the full dbs", () => {
  test("every character of data/'s text drawn by a bundled font", { timeout: 600_000 }, () => {
    const chars = new Map<string, string>();
    for (const db of ["data/lexicon.db", "data/books.db"]) characters(db, chars);
    expect(lacking(chars)).toEqual([]);
  });
});
