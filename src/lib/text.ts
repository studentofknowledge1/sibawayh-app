// Page text as the API gives it: the highlight cut at the API's byte offsets, never found by searching the text,
// and the line breaks of the page (`\r`, `\r\n`, `\n`) shown as breaks.
import type { Quote, QuotePlace, Span } from "./api";

export interface Parts {
  before: string;
  mark: string;
  after: string;
}

/** The text cut at a span of UTF-8 byte offsets; no span, or one out of the text, highlights nothing. */
export function cut(text: string, span?: Span | null): Parts {
  if (!span) return { before: text, mark: "", after: "" };
  const bytes = new TextEncoder().encode(text);
  const { start_b: s, end_b: e } = span;
  if (s < 0 || e <= s || e > bytes.length) return { before: text, mark: "", after: "" };
  const dec = new TextDecoder();
  return {
    before: dec.decode(bytes.slice(0, s)),
    mark: dec.decode(bytes.slice(s, e)),
    after: dec.decode(bytes.slice(e)),
  };
}

/** A page's line breaks as `\n`, which `white-space: pre-wrap` shows as breaks (a lone `\r` it would not). */
export const lines = (text: string): string => text.replace(/\r\n?/g, "\n");

/** A page's first words as it gives them, on one line: to tell apart two pages printed with the same place. */
export const firstWords = (text: string, n = 4): string => text.trim().split(/\s+/).slice(0, n).join(" ");

/** Names told apart: one already given before it takes its ordinal, the second « (2)», the third « (3)», in the
 * interface's digits (`num`). */
export function numbered(names: string[], num: (n: number) => string): string[] {
  const seen = new Map<string, number>();
  return names.map((name) => {
    const nth = (seen.get(name) ?? 0) + 1;
    seen.set(name, nth);
    return nth === 1 ? name : `${name} (${num(nth)})`;
  });
}

/** Where a reference's quote is, for its page and the next (a quote over two pages). */
export const place = (q: Quote): QuotePlace => ({
  quote_page: q.page_id,
  start_b: q.start_b,
  end_page: q.end_page,
  end_b: q.end_b,
});

/** An interface count cut after its number, in the interface's digits, to set the number large ("٣ مؤلفين" → "٣",
 * " مؤلفين"; "3 authors" → "3"); a count said in words ("مؤلفان") has none. The text unchanged. */
export function lead(text: string): [string, string] {
  const n = /^\p{Nd}+/u.exec(text)?.[0] ?? "";
  return [n, text.slice(n.length)];
}

/** Arabic text with its harakat (tanwin, shadda and sukun too, U+064B to U+0652, and the dagger alif) and tatweel
 * aside: a word compared as it reads (a quote that says more than the word). */
export const bare = (text: string): string => text.replace(/[\u064B-\u0652\u0670\u0640]/g, "");

// Arabic db text is drawn with U+200C (the zero-width non-joiner, invisible, never in the dbs) after each word-final
// mark, and copied without it: WebKit draws a run moved by the vertical offset of its first drawn glyph, which in
// right-to-left is the word's last character. Every bundled font has it, and it ends a word that ends there anyway.
// Not U+034F, used up to 1.0.2: no bundled font has that one, so where a system font has the word's last letter, its
// mark and U+034F (DejaVu Sans), WebKit drew those three in it, cut from the word.
export const JOINER = "\u200C";

/** Db text as drawn: a joiner after each mark that ends a word or the text; the text otherwise unchanged. */
export const onLine = (text: string): string => text.replace(/\p{M}(?![\p{L}\p{M}])/gu, `$&${JOINER}`);

/** Drawn text as the db has it: what `onLine` added, taken out (a copy gives the db text). */
export const plain = (text: string): string => text.replaceAll(JOINER, "");

/** A control's accessible name, from the db's text as it is (the joiner is drawn on screen only: never read
 * out nor named), its parts as the control shows them; the empty ones left out. */
export const named = (...parts: (string | null | undefined | false)[]): string =>
  parts.filter(Boolean).map((p) => plain(p as string)).join(" ");

/** A copy of selected text by the webview's own copy (the keys, its menu) gives the db text too. */
export function copyPlain(e: ClipboardEvent): void {
  const s = getSelection()?.toString();
  if (!s?.includes(JOINER) || !e.clipboardData) return;
  e.clipboardData.setData("text/plain", plain(s));
  e.preventDefault();
}
