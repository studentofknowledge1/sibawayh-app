// The tree, drawn as a fan: an orb (the root or a word), its words on an arc, a word's
// meanings and links as cards, a card's references on an arc. The nodes are the API's data as it comes, in its order;
// the screen draws and moves them (src/components/Tree.svelte), this module only says what and where.
import type {
  Attestation,
  Branch,
  Item,
  Link,
  LinkReference,
  MatchedWord,
  Quote,
  QuotePlace,
  Reference,
  Word,
  WordRow,
} from "./api";
import { place as quotePlace } from "./text";

/** A word's or an item's card: a meaning, a link (synonym, relation), or, for a word with no meaning, the pages where
 * the db finds it. */
export type Card =
  | { type: "meaning"; key: string; branch: Branch }
  | { type: "link"; key: string; link: Link }
  | { type: "found"; key: string; found: Attestation[] };
/** A reference on a card's arc: a quote, a quote it cites, or an attestation; `at` is its place to highlight (none:
 * the page without a highlight). */
export interface Ref {
  key: string;
  quote: Quote;
  text: string;
  cite: boolean;
  at?: QuotePlace;
}

/** A word with no meaning is greyed. */
export const greyed = (w: Word): boolean => w.meanings === 0;
/** Whether a word opens: to its meanings, or, with none, to the pages where the db finds it and its synonyms and
 * relations, if it has any. */
export const openable = (w: Word): boolean => w.meanings > 0 || w.links > 0 || w.attestations > 0;

/** The words of a root that the search matched: the lookup's `matched_words`, each a row by its
 * UUID and its `row` (rows sharing a UUID, even a form, are apart: النُّور). */
export function searched(item: Pick<Item, "matched_words">): (w: Word) => boolean {
  const hits = new Set(item.matched_words.map((m) => `${m.id} ${m.row}`));
  return (w) => hits.has(`${w.id} ${w.row}`);
}

/** The word the search opens the item at: the first matched word, as the lookup orders them; none
 * when the query is the item's name typed bare (كتب, نور: the item at its centre). */
export const opening = (item: Pick<Item, "named" | "matched_words">): MatchedWord | undefined =>
  item.named ? undefined : item.matched_words[0];

/** A noun's or particle's meanings that the search found it through (وَإِذَا): the meanings of the row it opens
 * at (`opening`), by their texts, each the text of one branch of its tree; none when the query is its name. */
export const marked = (item: Pick<Item, "named" | "matched_words">): Set<string> =>
  new Set(opening(item)?.meanings.map((b) => b.head));

/** A root's words as the arc shows them: the searched words first, then the others; each group with the most
 * meanings first, down to none; equal counts in the API's (the db's) order (a stable sort). */
export const ordered = (words: Word[], hit: (w: Word) => boolean = () => false): Word[] =>
  [...words].sort((a, b) => Number(hit(b)) - Number(hit(a)) || b.meanings - a.meanings);

/** A word's key: rows sharing a UUID apart by the API's `row`, their place in `GET /v1/words/{id}` (never by
 * order). */
export const wordKey = (w: Word): string => `w:${w.id}:${w.row}`;

/** A word's row, or a noun's or particle's item: its meanings, then its synonyms and relations, then, for a row
 * with no meaning, the pages where the db finds it: the order a searched word opens to them. */
export function cards(row: Pick<WordRow, "meanings" | "links"> & { attestations?: Attestation[] }): Card[] {
  const found = row.meanings.length === 0 && row.attestations?.length ? row.attestations : undefined;
  return [
    ...row.meanings.map((branch, i): Card => ({ type: "meaning", key: `m:${i}`, branch })),
    ...row.links.map((link, i): Card => ({ type: "link", key: `l:${i}`, link })),
    ...(found ? [{ type: "found", key: "found", found } as const] : []),
  ];
}

/** A meaning's references: each quote, then the quotes it cites. */
export const refs = (rs: Reference[]): Ref[] =>
  rs.flatMap((r, i) => [
    { key: `r:${i}`, quote: r.quote, text: r.quote.text, cite: false, at: quotePlace(r.quote) },
    ...r.cites.map((q, j) => ({ key: `r:${i}:${j}`, quote: q, text: q.text, cite: true, at: quotePlace(q) })),
  ]);

/** A synonym's or relation's references. */
export const linkRefs = (rs: LinkReference[]): Ref[] =>
  rs.map((r, i) => ({ key: `r:${i}`, quote: r.quote, text: r.text, cite: false, at: quotePlace(r.quote) }));

/** A word's attestations as references: the form as the page writes it, highlighted at the db's place if it records
 * one. */
export const foundRefs = (as: Attestation[]): Ref[] =>
  as.map((a, i) => ({
    key: `r:${i}`,
    quote: {
      book: a.book,
      page_id: a.page_id,
      end_page: a.page_id,
      volume: a.volume,
      page: a.page,
      text: a.form,
      start_b: a.span?.start_b ?? 0,
      end_b: a.span?.end_b ?? 0,
      misprint: false,
    },
    text: a.form,
    cite: false,
    at: a.span ? { quote_page: a.page_id, start_b: a.span.start_b, end_page: a.page_id, end_b: a.span.end_b } : undefined,
  }));

/** A card's references. */
export function cardRefs(c: Card): Ref[] {
  if (c.type === "meaning") return refs(c.branch.references);
  if (c.type === "link") return linkRefs(c.link.references);
  return foundRefs(c.found);
}

/** The thinnest and thickest line, in pixels. */
export const EDGE = { min: 1.5, max: 9 } as const;

/** A line's thickness: a meaning's grows with its weight, bounded; every other line is the thinnest. */
export function edgeWidth(c: Card): number {
  if (c.type !== "meaning") return EDGE.min;
  return Math.min(EDGE.max, EDGE.min + (Math.max(c.branch.weight, 1) - 1) * 1.5);
}

/** The arc's half-opening, in radians; the last `FADE` of it fades out. */
export const SPAN = 1.15;
export const FADE = 0.3;

/** An arc: a circle's centre and radius, its items `step` pixels apart in height, the one at `at` (fractional, the
 * scroll) in the middle. */
export interface Arc {
  cx: number;
  cy: number;
  r: number;
  step: number;
  at: number;
}

/** How many items the arc shows on each side of its middle. */
export const half = (a: Arc): number => Math.floor((Math.sin(SPAN) * a.r) / a.step);

/** Item `i`'s place on the arc and its opacity (0 out of it, fading at its ends); an item past the ends is put far
 * beyond the stage (drawn only when it holds the focus). */
export function place(a: Arc, i: number): { x: number; y: number; opacity: number } {
  // evenly apart in height, so that no two overlap where the arc bends
  const dy = (i - a.at) * a.step;
  const angle = Math.abs(dy) >= a.r ? Math.sign(dy) * 2 * SPAN : Math.asin(dy / a.r);
  const out = Math.abs(angle) - SPAN;
  if (out > 0) return { x: a.cx + a.r * Math.cos(SPAN), y: a.cy + Math.sign(angle) * a.r * 10, opacity: 0 };
  return {
    x: a.cx + a.r * Math.cos(angle),
    y: a.cy + a.r * Math.sin(angle),
    opacity: Math.min(1, -out / FADE),
  };
}

/** The items drawn (a root's thousand words are not all drawn): those on the arc, and `kept` (the
 * focused one) wherever it is, in order. */
export function drawn(a: Arc, n: number, kept = -1): number[] {
  const h = half(a);
  const from = Math.max(0, Math.ceil(a.at) - h);
  const to = Math.min(n - 1, Math.floor(a.at) + h);
  const ids: number[] = [];
  for (let i = from; i <= to; i++) ids.push(i);
  if (kept >= 0 && kept < n && (kept < from || kept > to)) {
    if (kept < from) ids.unshift(kept);
    else ids.push(kept);
  }
  return ids;
}

/** The fan's places across, in pixels from the start side of a fan `w` wide at the font size `f`: the
 * item's orb a fifth in, the open word's orb beside it, the cards (`card` wide) after the orb that has them, and the
 * middle of the references' arc after the cards. A fan narrower than 60 font sizes has its cards narrower and its
 * references nearer them. */
export interface Layout {
  narrow: boolean;
  orb: number;
  word: number;
  cardX: number;
  card: number;
  refs: number;
}
export function layout(w: number, f: number, word: boolean, reading: boolean): Layout {
  const narrow = w < f * 60;
  const orb = Math.max(f * 6.5, w * 0.15);
  // the orbs' radii: the item's 1.9 font sizes, the word's half of it
  const at = orb + f * 9;
  const cardX = word ? at + f * 1.9 + Math.max(f * 2.5, w * 0.05) : orb + f * 3.8 + Math.max(f * 3, w * 0.07);
  const card = narrow ? f * 10.5 : f * 13;
  const gap = narrow ? f * 2 : reading ? f * 2.5 : Math.max(f * 4, w * 0.08);
  return { narrow, orb, word: at, cardX, card, refs: cardX + card + gap };
}

/** The item's orb's radius at font size `f`: 1.9 font sizes (the word's, half of it). */
export const orbRadius = (f: number): number => f * 1.9;

/** The stage: its height and the orb's centre in it, in a window `vh` high at font size `f`. Open (a
 * fan, cards or a word shown): 72 % of the window within 24 and 44 font sizes, the orb in its middle, the arc's room.
 * Shut: only the orb's, its faint disc (3.3 radii) just under the item's heading, and under its centre `below`, the
 * room its name, counts and buttons take, with a margin. */
export function stageBox(vh: number, f: number, open: boolean, below = 0): { h: number; y: number } {
  if (open) {
    const h = Math.round(Math.min(Math.max(vh * 0.72, f * 24), f * 44));
    return { h, y: h / 2 };
  }
  const disc = orbRadius(f) * 3.3 + f * 0.4;
  return { h: Math.round(disc + Math.max(disc, below + f * 0.6)), y: disc };
}

/** Where an item's text starts on the arc, after its point (FanArc). */
export const ROW_INSET = 10;

/** The width of a reference's page card beside the fan in a stage `w` wide: 30 % of the stage, at
 * most 26 font sizes, leaving the fan (an open word's) room for its references, 8 font sizes each from the arc; with
 * a font size's margin on each side of the card. Undefined when that leaves the card under 14 font sizes: it goes
 * under the fan. */
export function pageCardWidth(w: number, f: number): number | undefined {
  const least = layout(0, f, true, true).refs + ROW_INSET + f * 8;
  const width = Math.min(f * 26, w * 0.3, w - f * 2 - least);
  return width >= f * 14 ? width : undefined;
}

/** A line from (x1, y1) to (x2, y2), leaving and arriving level: a curve as in the fan. */
export const curve = (x1: number, y1: number, x2: number, y2: number): string => {
  const mx = (x1 + x2) / 2;
  return `M ${x1} ${y1} C ${mx} ${y1} ${mx} ${y2} ${x2} ${y2}`;
};
