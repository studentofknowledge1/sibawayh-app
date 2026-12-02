// A root's notes: badges beside its name, each showing its proof on a click. The lookup's data as it
// comes, in its order; the screen draws it (src/components/ItemCard.svelte).
import type { BookRef, Exception, QuotePlace, Variant } from "./api";
import { bare } from "./text";

/** An item a written word is listed under, with the proofs that list it there. */
export interface Root {
  id: string;
  name: string;
  /** each reference once: two on one page that read alike (book, page and the quote shown) show once */
  proofs: Exception[];
}

/** A written word the books list under two items or more: its letters as the search counts them, harakat aside
 * (`bare`; hamza seats, ى/ي and ة/ه count), and the items its vowellings are listed under, all of them. */
export interface Flag {
  word: string;
  roots: Root[];
}

/** A proof's quote where it says more than the word, harakat and tatweel aside («إنَّ فِيمَا قُلْتَ آمَهْ» for
 * آمَهْ); none where it is the word alone (راح's «رَاحَ»), or where the proof has none. */
export const says = (e: Pick<Exception, "form" | "quote">): string | null =>
  e.quote !== null && bare(e.quote).trim() !== bare(e.form).trim() ? e.quote : null;

/** One flag per written word, for each word of an item's proofs (`own`), in their order: every item the lookup's
 * proofs (`all`: a vowelling the item does not list is in the proofs of the items that do) list one of its vowellings
 * under, each once, by its UUID (two items can share a name: متى the root and the particle), in the order the lookup
 * first names it, with its proofs in the lookup's order, their quotes only where they say more than the word (`says`).
 * Vowellings give their roots together (آلُ under أهل، أول and آلٍ under ألي، أول: آل under the three); other letters
 * are another word, never one union (ابن: أبن and ابن). */
export function flagsOf(own: Exception[], all: Exception[] = own): Flag[] {
  const words = new Map<string, Root[]>(own.map((e) => [bare(e.form), []]));
  for (const e of all) {
    const roots = words.get(bare(e.form));
    if (!roots) continue;
    let root = roots.find((r) => r.id === e.root_id);
    if (!root) roots.push((root = { id: e.root_id, name: e.root, proofs: [] }));
    const shown = { ...e, quote: says(e) };
    const alike = (p: Exception) => p.book.name === e.book.name && p.page_id === e.page_id && p.quote === shown.quote;
    if (!root.proofs.some(alike)) root.proofs.push(shown);
  }
  return [...words].map(([word, roots]) => ({ word, roots }));
}

/** Where a proof's reference opens its page highlighted: its quote's place, none where the page lacks it. */
export const placeOf = (e: Exception): QuotePlace | undefined =>
  e.start_b !== null && e.end_b !== null && e.end_page !== null
    ? { quote_page: e.page_id, start_b: e.start_b, end_page: e.end_page, end_b: e.end_b }
    : undefined;

/** A variant's books where the db gives no entry of the item under its spelling: named, with no page. */
export const unpaged = (v: Variant): BookRef[] =>
  v.sources.filter((b) => !v.entries.some((e) => e.book.name === b.name));
