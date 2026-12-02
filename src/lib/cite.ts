// A copied text with its citation: the text, then each of its sources on a line of its own,
// its book, volume and page as the reference buttons show them.
import type { BookRef } from "./api";
import type { Strings } from "./i18n/ar";

/** Where a text is: a reference's quote, or a book page. */
export interface Source {
  book: BookRef;
  volume?: string | null;
  page?: string | null;
}

/** The text and its sources, in the interface's language `s`. */
export const cite = (s: Strings, text: string, sources: Source[]): string =>
  [text, ...sources.map((r) => `— ${s.citation(r.book.title, s.page(r.volume, r.page))}`)].join("\n");
